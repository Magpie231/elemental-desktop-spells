//! Wayland side: a `zwlr_layer_shell_v1` surface on the hero output, in the
//! overlay layer, covering the output, with an empty input region so every
//! click and key goes to whatever is underneath.

mod color;
mod timing;
pub use color::Luminance;
use smithay_client_toolkit::reexports::protocols::wp::viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter};
use smithay_client_toolkit::shm::{
    slot::{Buffer, SlotPool},
    Shm, ShmHandler,
};
use std::ffi::c_void;
use wayland_client::protocol::wl_shm::Format;
wayland_client::delegate_noop!(State: ignore WpViewporter);
wayland_client::delegate_noop!(State: ignore WpViewport);
smithay_client_toolkit::delegate_shm!(State);
impl ShmHandler for State {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}
use std::os::fd::{AsRawFd, RawFd};

use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState, Region};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::{delegate_compositor, delegate_layer, delegate_output, delegate_registry, registry_handlers};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_output, wl_surface};
use wayland_client::{Connection, EventQueue, Proxy, QueueHandle};

pub const NAMESPACE: &str = "spell-overlay";

struct State {
    registry: RegistryState,
    outputs: OutputState,
    configured: Option<(u32, u32)>,
    closed: bool,
    shm: Shm,
    timing: Option<timing::Timing>,
}

pub struct Wl {
    conn: Connection,
    queue: EventQueue<State>,
    qh: QueueHandle<State>,
    state: State,
    compositor: CompositorState,
    layer_shell: LayerShell,
    hero: String,
    color_manager: Option<color::WpColorManagerV1>,
    viewporter: Option<WpViewporter>,
    viewport: Option<WpViewport>,
    buffers: Vec<Buffer>,
    pool: Option<SlotPool>,
    layer: Option<LayerSurface>,
}

#[derive(Clone, Copy, Debug)]
pub struct HeroInfo {
    /// Physical pixels of the output's current mode.
    pub w: u32,
    pub h: u32,
    pub scale: i32,
    pub refresh_mhz: i32,
}

impl Wl {
    pub fn connect(hero: &str) -> Result<Wl, String> {
        let conn = Connection::connect_to_env().map_err(|e| format!("Wayland: {e}"))?;
        let (globals, mut queue) = registry_queue_init::<State>(&conn).map_err(|e| format!("Wayland registry: {e}"))?;
        let qh = queue.handle();
        let compositor = CompositorState::bind(&globals, &qh).map_err(|e| format!("wl_compositor: {e}"))?;
        let layer_shell = LayerShell::bind(&globals, &qh).map_err(|e| format!("zwlr_layer_shell_v1 is not offered by this compositor: {e}"))?;
        let viewporter = globals.bind(&qh, 1..=1, ()).ok();
        let color_manager = globals.bind(&qh, 1..=1, ()).ok();
        let shm = Shm::bind(&globals, &qh).map_err(|e| format!("wl_shm: {e}"))?;
        let stream = if let Some(path) = std::env::var_os("SPELL_PRESENT_TIMINGS") {
            use std::io::Write;
            let mut stream = std::fs::File::create(path).map_err(|e| e.to_string())?;
            writeln!(stream, "frame,spell,half,begin_ns,result,presented_ns,refresh_ns,clock_id,hz").map_err(|e| e.to_string())?;
            Some(stream)
        } else {
            None
        };
        let timing = match globals.bind(&qh, 1..=1, ()) {
            Ok(protocol) => Some(timing::Timing {
                protocol,
                stream,
                clock: None,
                last: None,
                lag: 0,
            }),
            Err(e) if stream.is_some() => return Err(format!("wp_presentation: {e}")),
            Err(_) => None,
        };
        let mut state = State {
            timing,
            shm,
            registry: RegistryState::new(&globals),
            outputs: OutputState::new(&globals, &qh),
            configured: None,
            closed: false,
        };
        // Two round trips: globals, then the outputs' own properties.
        for _ in 0..2 {
            queue.roundtrip(&mut state).map_err(|e| format!("Wayland: {e}"))?;
        }
        Ok(Wl {
            conn,
            queue,
            qh,
            state,
            compositor,
            layer_shell,
            hero: hero.to_string(),
            color_manager,
            layer: None,
            viewporter,
            viewport: None,
            buffers: Vec::new(),
            pool: None,
        })
    }

    fn hero_output(&self) -> Option<(wl_output::WlOutput, HeroInfo)> {
        let mut best: Option<(wl_output::WlOutput, HeroInfo, bool)> = None;
        for o in self.state.outputs.outputs() {
            let Some(info) = self.state.outputs.info(&o) else { continue };
            let Some(mode) = info.modes.iter().find(|m| m.current) else { continue };
            // wl_output mode dimensions are untransformed; a rotated output swaps them.
            let rotated = matches!(
                info.transform,
                wl_output::Transform::_90 | wl_output::Transform::_270 | wl_output::Transform::Flipped90 | wl_output::Transform::Flipped270
            );
            let (w, h) = if rotated { (mode.dimensions.1, mode.dimensions.0) } else { mode.dimensions };
            let hi = HeroInfo {
                w: w as u32,
                h: h as u32,
                scale: info.scale_factor,
                refresh_mhz: mode.refresh_rate,
            };
            let named = info.name.as_deref() == Some(self.hero.as_str());
            let better = match &best {
                None => true,
                Some((_, b, b_named)) => (named && !b_named) || (named == *b_named && hi.w * hi.h > b.w * b.h),
            };
            if better {
                best = Some((o, hi, named));
            }
        }
        best.map(|(o, i, _)| (o, i))
    }

    pub fn hero_info(&self) -> Option<HeroInfo> {
        self.hero_output().map(|(_, i)| i)
    }

    /// Create and map-ready the layer surface; returns once the compositor
    /// has configured it. The returned pointers are `wl_display*`, `wl_surface*`.
    pub fn show(&mut self) -> Result<(*mut c_void, *mut c_void, HeroInfo), String> {
        let (output, info) = self.hero_output().ok_or("no outputs")?;
        let surface = self.compositor.create_surface(&self.qh);
        let layer = self
            .layer_shell
            .create_layer_surface(&self.qh, surface, Layer::Overlay, Some(NAMESPACE), Some(&output));
        layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_size(0, 0);
        // Empty input region: the surface never receives pointer or touch input.
        let region = Region::new(&self.compositor).map_err(|e| format!("wl_region: {e}"))?;
        layer.wl_surface().set_input_region(Some(region.wl_region()));
        layer.wl_surface().set_buffer_scale(info.scale.max(1));
        layer.commit();
        self.state.configured = None;
        self.state.closed = false;
        while self.state.configured.is_none() && !self.state.closed {
            self.queue.blocking_dispatch(&mut self.state).map_err(|e| format!("Wayland: {e}"))?;
        }
        if self.state.closed {
            return Err("the compositor closed the layer surface".into());
        }
        let display = self.conn.backend().display_ptr() as *mut c_void;
        let surf = layer.wl_surface().id().as_ptr() as *mut c_void;
        self.layer = Some(layer);
        Ok((display, surf, info))
    }

    /// Destroy the layer surface: the overlay is unmapped and costs the
    /// compositor nothing.
    pub fn hide(&mut self) {
        if let Some(view) = self.viewport.take() {
            view.destroy();
        }
        self.layer = None;
        let _ = self.conn.flush();
    }

    pub fn closed(&self) -> bool {
        self.state.closed
    }

    pub fn fd(&self) -> RawFd {
        self.conn.backend().poll_fd().as_raw_fd()
    }

    /// Dispatch whatever has arrived without blocking.
    pub fn pump(&mut self) -> Result<(), String> {
        let e = |e: &dyn std::fmt::Display| format!("Wayland: {e}");
        self.queue.flush().map_err(|x| e(&x))?;
        if let Some(guard) = self.queue.prepare_read() {
            let mut pfd = libc::pollfd {
                fd: guard.connection_fd().as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            if unsafe { libc::poll(&mut pfd, 1, 0) } > 0 {
                // WouldBlock here only means another reader got there first.
                let _ = guard.read();
            }
        }
        self.queue.dispatch_pending(&mut self.state).map_err(|x| e(&x))?;
        Ok(())
    }
}

impl CompositorHandler for State {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for State {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl LayerShellHandler for State {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.closed = true;
    }
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface, configure: LayerSurfaceConfigure, _: u32) {
        self.configured = Some(configure.new_size);
    }
}

impl ProvidesRegistryState for State {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState];
}

delegate_compositor!(State);
delegate_output!(State);
delegate_layer!(State);
delegate_registry!(State);

impl Wl {
    pub fn show_assembly(&mut self) -> Result<HeroInfo, String> {
        let (_, _, info) = self.show()?;
        let layer = self.layer.as_ref().unwrap();
        let vp = self.viewporter.as_ref().ok_or("the compositor needs wp_viewporter")?;
        let view = vp.get_viewport(layer.wl_surface(), &self.qh, ());
        layer.wl_surface().set_buffer_scale(1);
        self.viewport = Some(view);
        if self.pool.is_none() {
            let mut pool = SlotPool::new(3 * 1280 * 720 * 4, &self.state.shm).map_err(|e| e.to_string())?;
            for _ in 0..3 {
                let (buffer, _) = pool.create_buffer(1280, 720, 1280 * 4, Format::Argb8888).map_err(|e| e.to_string())?;
                self.buffers.push(buffer);
            }
            self.pool = Some(pool);
        }
        Ok(info)
    }

    pub fn present(&mut self, number: u64, spell: i32, begin: u64, draw: impl FnOnce(&mut [u8]) -> bool) -> Result<bool, String> {
        let layer = self.layer.as_ref().ok_or("layer hidden")?;
        let pool = self.pool.as_mut().ok_or("no buffer pool")?;
        let (w, h) = self.state.configured.unwrap();
        if w == 0 || h == 0 {
            return Err("missing layer size".into());
        }
        self.viewport.as_ref().unwrap().set_destination(w as i32, h as i32);
        // Never overwrite a buffer still held by the compositor.
        for buf in &self.buffers {
            if let Some(canvas) = buf.canvas(pool) {
                if !draw(canvas) {
                    return Err("assembly render failed".into());
                }
                layer.wl_surface().damage_buffer(0, 0, 1280, 720);
                buf.attach_to(layer.wl_surface()).map_err(|e| e.to_string())?;
                self.feedback(number, spell, false, begin, 60);
                layer.commit();
                self.conn.flush().map_err(|e| e.to_string())?;
                return Ok(true);
            }
        }
        Ok(false)
    }
}
