//! GPU resources and the per-frame command stream:
//! fluid solve -> particles -> scene (smoke, rift, sigil, shards) -> bloom
//! -> composite to the swapchain.

use std::collections::HashMap;

use ash::vk;
use bytemuck::{Pod, Zeroable};

use crate::assets::Assets;
use crate::gpu::{vk_err, Bind, Buffer, Gpu, Image, Pipe, Res};

pub const POOL_SIZE: u32 = 512;
pub const MAX_IMPULSES: usize = 8;
pub const MAX_RECTS: usize = 128;
/// Flame sprite instances: the trail and head use the first slots, the
/// Ignition Burst the last one.
pub const MAX_FIRE_SPRITES: usize = 64;
const BURST_SLOT: usize = MAX_FIRE_SPRITES - 1;
const JACOBI_ITERATIONS: u32 = 16;
const QUERY_FRAMES: u32 = 8;
const SCENE_FORMAT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;
const GENERAL: vk::ImageLayout = vk::ImageLayout::GENERAL;
const READ: vk::ImageLayout = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;

#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
pub struct Impulse {
    pub pos_radius: [f32; 4],
    pub force_density: [f32; 4],
    pub extra: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct AdvectPush {
    hero: [f32; 2],
    dt: f32,
    vel_keep: f32,
    dye_keep: f32,
    heat_keep: f32,
    buoyancy: f32,
    impulses: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MaskPush {
    hero: [f32; 2],
    count: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ParticlePush {
    hero: [f32; 2],
    origin: [f32; 2],
    radii: [f32; 2],
    dt: f32,
    drag: f32,
    gravity: f32,
    speed: f32,
    spawn_start: u32,
    spawn_count: u32,
    seed: u32,
    pool_size: u32,
    life_scale: f32,
    size_scale: f32,
    radial: f32,
    cone: f32,
    dir: [f32; 2],
    bounce: f32,
    scatter: f32,
}

/// One flame sprite instance (fire_sprites.vert).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct FireSprite {
    pub pos: [f32; 2],
    pub half: [f32; 2],
    pub rotation: f32,
    pub frame: f32,
    pub opacity: f32,
    /// Scale of the atlas temperature: 1 as baked, lower is cooler.
    pub temp: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct RimPush {
    hero: [f32; 2],
    count: i32,
    band: f32,
    light: [[f32; 4]; 2],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FlipbookPush {
    rect: [f32; 4],
    hero: [f32; 2],
    rotation: f32,
    frame: f32,
    atlas: [f32; 4],
    params: [f32; 4],
    light_color: [f32; 4],
    light_pos: [f32; 4],
    albedo: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SigilPush {
    rect: [f32; 4],
    hero: [f32; 2],
    rotation: f32,
    frame: f32,
    erosion: [f32; 4],
    light_color: [f32; 4],
    light_pos: [f32; 4],
    burn_color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SmokePush {
    hero: [f32; 2],
    density_scale: f32,
    heat_gain: f32,
    light_color: [f32; 4],
    light_pos: [f32; 4],
    albedo: [f32; 4],
    heat_color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CompositePush {
    bloom_strength: f32,
    peak: f32,
    dither_lsb: f32,
    sdr: i32,
    hero: [f32; 2],
    haze_px: f32,
    haze_scroll: f32,
    haze_dir: [f32; 2],
    pad: [f32; 2],
    water: [f32; 4],
}

/// Rift core point light shared by every lit pass.
#[derive(Clone, Copy, Default)]
pub struct Light {
    pub pos: [f32; 2],
    pub height: f32,
    pub range: f32,
    pub color: [f32; 3],
    pub ambient: f32,
}

#[derive(Clone, Copy)]
pub struct SigilDraw {
    pub centre: [f32; 2],
    pub half: [f32; 2],
    pub rotation: f32,
    pub threshold: f32,
    pub burn_gain: f32,
    pub opacity: f32,
}

#[derive(Clone, Copy)]
pub struct RiftDraw {
    pub centre: [f32; 2],
    pub half: [f32; 2],
    pub frame: f32,
    pub opacity: f32,
}

#[derive(Clone, Copy, Default)]
pub struct Spawn {
    pub start: u32,
    pub count: u32,
    pub origin: [f32; 2],
    pub radii: [f32; 2],
    pub speed: f32,
    pub seed: u32,
    pub life_scale: f32,
    pub size_scale: f32,
    /// 0: tangential ring ejection (rift shards), 1: radial blast (cinders).
    pub radial: f32,
    /// > 0: thrown along `dir` within this full angle, radians (wind debris).
    pub cone: f32,
    pub dir: [f32; 2],
}

/// 03_water_refraction's share of a frame (see `hydro`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WaterDraw {
    /// Largest refraction displacement, px.
    pub refract_px: f32,
    /// Scroll of the ripple and caustic maps, in tiles.
    pub scroll: f32,
    /// Gain of the caustic glints inside the liquid.
    pub caustic_gain: f32,
    /// Opacity of the liquid body (the glints are not scaled by it).
    pub body: f32,
    /// The splash is faded out below this y over this depth, px (0: no clip).
    pub clip: [f32; 2],
    /// Ripple reflection along a window's top border: x0, x1 and y of the
    /// border, the strike's x; then spread (px) and intensity.
    pub rim: Option<([f32; 4], f32, f32)>,
}

/// What 01_fire draws this frame.
pub struct FireDraw<'a> {
    /// Trail ribbon and head flame instances (`fire_plume`).
    pub sprites: &'a [FireSprite],
    /// The Ignition Burst (`fire_burst`).
    pub burst: Option<FireSprite>,
    /// Rim light sources on window borders: xy hero px, intensity, range px
    /// (the flame cursor and the burst core).
    pub lights: [[f32; 4]; 2],
    /// Largest heat-haze displacement in px, and its scroll in tiles.
    pub haze_px: f32,
    pub haze_scroll: f32,
    /// Unit direction the haze field scrolls along ((0, 1): it rises).
    pub haze_dir: [f32; 2],
    /// 02_wind_smoke instead of 01_fire: `sprites` are `smoke_ribbon`
    /// instances, `burst` is the `wind_slash` arc, the pool holds
    /// `wind_debris`, the dye is mist and the haze is slipstream lensing.
    pub wind: bool,
    /// 03_water_refraction instead: `sprites` are `water_stream`
    /// instances, `burst` is the `water_splash` crown, the pool holds
    /// `water_droplets`.
    pub water: Option<WaterDraw>,
}

/// Everything one frame needs. All positions are hero px; `dt` is seconds.
pub struct FrameDesc<'a> {
    pub dt: f32,
    /// Run the fluid solver and draw its smoke this frame.
    pub fluid: bool,
    pub impulses: &'a [Impulse],
    /// Half-lives in seconds for velocity, density and heat.
    pub half_life: [f32; 3],
    /// New collider list, when it changed since the last frame.
    pub rects: Option<&'a [[i32; 4]]>,
    /// Update and draw the shard pool this frame.
    pub particles: bool,
    pub spawn: Spawn,
    pub shard_opacity: f32,
    pub light: Light,
    pub sigil: Option<SigilDraw>,
    pub rift: Option<RiftDraw>,
    pub clear_fluid: bool,
    /// 01_fire: the pool holds cinders, the smoke is soot, plus the flame passes.
    pub fire: Option<FireDraw<'a>>,
    /// Pool dynamics: coupling to the fluid (1/s) and gravity (px/s^2, down).
    pub particle_drag: f32,
    pub particle_gravity: f32,
    /// Fluid: vorticity confinement strength and buoyancy (px/s^2 per unit heat).
    pub vorticity: f32,
    pub buoyancy: f32,
    /// Pool: > 0 makes bounces those of water droplets (restitution 0.35
    /// to 0.45); and the sideways scatter on a top edge, px/s.
    pub particle_bounce: [f32; 2],
}

pub struct Swap {
    pub surface: vk::SurfaceKHR,
    pub swapchain: vk::SwapchainKHR,
    pub images: Vec<vk::Image>,
    pub views: Vec<vk::ImageView>,
    pub format: vk::Format,
    pub extent: vk::Extent2D,
    pub hdr: bool,
}

/// Results read back from the frame before.
#[derive(Clone, Copy, Default)]
pub struct Feedback {
    pub gpu_ms: Option<f32>,
    /// Mean kinetic and dye energy of the fluid grid.
    pub energy: [f32; 2],
}

pub struct Renderer {
    pub gpu: Gpu,
    pub assets: Assets,
    pub w: u32,
    pub h: u32,
    fw: u32,
    fh: u32,
    vel: [Image; 2],
    dye: [Image; 2],
    prs: [Image; 2],
    div: Image,
    mask: Image,
    scene: Image,
    /// 03_water_refraction: summed screen-space normal and thickness of the
    /// liquid, half resolution.
    wet: Image,
    /// A grab of the desktop behind the overlay, if one was handed over.
    backdrop: Option<Image>,
    /// What the composite does with the water this frame (its push `water`).
    water_push: [f32; 4],
    p_water: Pipe,
    p_water_n: Pipe,
    p_drops: Pipe,
    p_drops_n: Pipe,
    p_water_rim: Pipe,
    bloom: [Image; 3],
    impulses: Buffer,
    rects: Buffer,
    energy: Buffer,
    pool: Buffer,
    sprites: Buffer,
    rect_count: usize,
    haze: [f32; 2],
    haze_dir: [f32; 2],
    /// The haze normal map is the wind's shear map this frame.
    haze_wind: bool,
    p_wind: Pipe,
    /// The frame holds blackbody emitters: hue-preserving highlight roll-off.
    thermal: bool,
    p_fire: Pipe,
    p_cinders: Pipe,
    p_fire_smoke: Pipe,
    p_rim: Pipe,
    p_advect: Pipe,
    p_vort: Pipe,
    p_div: Pipe,
    p_prs: Pipe,
    p_proj: Pipe,
    p_mask: Pipe,
    p_energy: Pipe,
    p_particles: Pipe,
    p_smoke: Pipe,
    p_rift: Pipe,
    p_shards: Pipe,
    p_sigil: Pipe,
    p_down: Pipe,
    p_up: Pipe,
    composite: HashMap<vk::Format, Pipe>,
    cmd: vk::CommandBuffer,
    fence: vk::Fence,
    sem_acquire: vk::Semaphore,
    sem_render: vk::Semaphore,
    queries: vk::QueryPool,
    cur: usize,
    frame_no: u32,
    submitted: bool,
    offscreen: Option<(Image, Buffer)>,
    pub hdr_peak: f32,
}

/// Descriptor set of the water passes: the flipbook's four atlases, the
/// instance list (sprites or the droplet pool) and the normal flipbook.
fn water_binds<'a>(b: &'a crate::assets::Flipbook, normal: &'a Image, list: &'a Buffer, lin: vk::Sampler) -> [(u32, Bind<'a>); 6] {
    let t = &b.tex;
    [(0, Bind::Tex(&t[0], lin, READ)), (1, Bind::Tex(&t[1], lin, READ)), (2, Bind::Tex(&t[2], lin, READ)), (3, Bind::Tex(&t[3], lin, READ)), (4, Bind::Ssbo(list)), (5, Bind::Tex(normal, lin, READ))]
}

fn dye_bind(img: &Image, sampler: vk::Sampler) -> Bind<'_> {
    Bind::Tex(img, sampler, GENERAL)
}

use vk::DescriptorType as D;
const TEX: D = D::COMBINED_IMAGE_SAMPLER;
const IMG: D = D::STORAGE_IMAGE;
const COMPOSITE_BINDINGS: [(u32, D); 9] = [(0, TEX), (1, TEX), (2, TEX), (3, TEX), (4, TEX), (5, TEX), (6, TEX), (7, TEX), (8, TEX)];

impl Renderer {
    pub fn new(gpu: Gpu, assets: Assets, w: u32, h: u32) -> Res<Renderer> {
        let (fw, fh) = (w / 2, h / 2);
        let sim = vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::TRANSFER_DST;
        let rg = |g: &Gpu| g.image(fw, fh, vk::Format::R16G16_SFLOAT, sim, 1);
        let r = |g: &Gpu| g.image(fw, fh, vk::Format::R16_SFLOAT, sim, 1);
        let vel = [rg(&gpu)?, rg(&gpu)?];
        let dye = [rg(&gpu)?, rg(&gpu)?];
        let prs = [r(&gpu)?, r(&gpu)?];
        let div = r(&gpu)?;
        let mask = gpu.image(fw, fh, vk::Format::R8_UNORM, sim, 1)?;
        let scene = gpu.image(w, h, SCENE_FORMAT, vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_DST, 1)?;
        let wet = gpu.image(fw, fh, SCENE_FORMAT, vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_DST, 1)?;
        let bl = |g: &Gpu, s: u32| g.image((w >> s).max(1), (h >> s).max(1), SCENE_FORMAT, sim, 1);
        let bloom = [bl(&gpu, 1)?, bl(&gpu, 2)?, bl(&gpu, 3)?];

        let impulses = gpu.buffer((MAX_IMPULSES * 48) as u64, vk::BufferUsageFlags::UNIFORM_BUFFER, true)?;
        let rects = gpu.buffer((MAX_RECTS * 16) as u64, vk::BufferUsageFlags::UNIFORM_BUFFER, true)?;
        let energy = gpu.buffer(8, vk::BufferUsageFlags::STORAGE_BUFFER, true)?;
        let pool = gpu.buffer(POOL_SIZE as u64 * 32, vk::BufferUsageFlags::STORAGE_BUFFER, true)?;

        let sprites = gpu.buffer((MAX_FIRE_SPRITES * 32) as u64, vk::BufferUsageFlags::STORAGE_BUFFER, true)?;
        sprites.write(0, &[FireSprite::default(); MAX_FIRE_SPRITES]);
        let fire_book = [(0, TEX), (1, TEX), (2, TEX), (3, TEX), (4, D::STORAGE_BUFFER), (5, TEX), (6, TEX), (7, TEX)];
        let p_fire = gpu.graphics_pipe("fire_sprites.vert", "fire_flipbook.frag", &fire_book, 112, SCENE_FORMAT, true)?;
        let p_cinders = gpu.graphics_pipe("particles.vert", "fire_flipbook.frag", &fire_book, 112, SCENE_FORMAT, true)?;
        let p_fire_smoke = gpu.graphics_pipe("fullscreen.vert", "fire_smoke.frag", &[(0, TEX), (1, TEX)], 80, SCENE_FORMAT, true)?;
        let p_rim = gpu.graphics_pipe("fire_rim.vert", "fire_rim.frag", &[(0, D::UNIFORM_BUFFER)], 64, SCENE_FORMAT, true)?;

        // Smoke ribbons and the Wind Slash: the plain 6-way flipbook, instanced from the sprite list.
        let p_wind = gpu.graphics_pipe("fire_sprites.vert", "wind_flipbook.frag", &[(0, TEX), (1, TEX), (2, TEX), (3, TEX), (4, D::STORAGE_BUFFER), (5, TEX)], 112, SCENE_FORMAT, true)?;
        // Water: body and optics passes over the sprite list and over the droplet pool.
        let water_book = [(0, TEX), (1, TEX), (2, TEX), (3, TEX), (4, D::STORAGE_BUFFER), (5, TEX)];
        let p_water = gpu.graphics_pipe("water_sprites.vert", "water_flipbook.frag", &water_book, 112, SCENE_FORMAT, true)?;
        let p_water_n = gpu.graphics_pipe("water_sprites.vert", "water_normal.frag", &water_book, 112, SCENE_FORMAT, true)?;
        let p_drops = gpu.graphics_pipe("water_droplets.vert", "water_flipbook.frag", &water_book, 112, SCENE_FORMAT, true)?;
        let p_drops_n = gpu.graphics_pipe("water_droplets.vert", "water_normal.frag", &water_book, 112, SCENE_FORMAT, true)?;
        let p_water_rim = gpu.graphics_pipe("sprite.vert", "water_rim.frag", &[(0, TEX), (1, TEX)], 112, SCENE_FORMAT, true)?;
        let p_advect = gpu.compute_pipe("fluid_advect.comp", &[(0, TEX), (1, TEX), (2, TEX), (3, IMG), (4, IMG), (5, D::UNIFORM_BUFFER)], 32)?;
        let p_vort = gpu.compute_pipe("fluid_vorticity.comp", &[(0, TEX), (1, TEX), (2, IMG)], 8)?;
        let p_div = gpu.compute_pipe("fluid_divergence.comp", &[(0, TEX), (1, TEX), (2, IMG)], 0)?;
        let p_prs = gpu.compute_pipe("fluid_pressure.comp", &[(0, TEX), (1, TEX), (2, TEX), (3, IMG)], 0)?;
        let p_proj = gpu.compute_pipe("fluid_project.comp", &[(0, TEX), (1, TEX), (2, TEX), (3, IMG)], 0)?;
        let p_mask = gpu.compute_pipe("fluid_mask.comp", &[(0, IMG), (1, D::UNIFORM_BUFFER)], 12)?;
        let p_energy = gpu.compute_pipe("fluid_energy.comp", &[(0, TEX), (1, TEX), (2, D::STORAGE_BUFFER)], 4)?;
        let p_particles = gpu.compute_pipe("particles.comp", &[(0, D::STORAGE_BUFFER), (1, TEX), (2, TEX)], 88)?;
        let p_smoke = gpu.graphics_pipe("fullscreen.vert", "smoke.frag", &[(0, TEX)], 80, SCENE_FORMAT, true)?;
        let book = [(0, TEX), (1, TEX), (2, TEX), (3, TEX)];
        let p_rift = gpu.graphics_pipe("sprite.vert", "flipbook_6way.frag", &book, 112, SCENE_FORMAT, true)?;
        let p_shards = gpu.graphics_pipe("particles.vert", "flipbook_6way.frag", &[(0, TEX), (1, TEX), (2, TEX), (3, TEX), (4, D::STORAGE_BUFFER)], 112, SCENE_FORMAT, true)?;
        let p_sigil = gpu.graphics_pipe("sprite.vert", "sigil_pbr.frag", &[(0, TEX), (1, TEX), (2, TEX), (3, TEX), (4, TEX)], 96, SCENE_FORMAT, true)?;
        let p_down = gpu.compute_pipe("bloom_downsample.comp", &[(0, TEX), (1, IMG)], 8)?;
        let p_up = gpu.compute_pipe("bloom_upsample.comp", &[(0, TEX), (1, IMG)], 8)?;

        let (cmd, fence, sem_acquire, sem_render, queries) = unsafe {
            let d = &gpu.device;
            (
                d.allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(gpu.cmd_pool).command_buffer_count(1)).map_err(vk_err("command buffer"))?[0],
                d.create_fence(&vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED), None).map_err(vk_err("fence"))?,
                d.create_semaphore(&vk::SemaphoreCreateInfo::default(), None).map_err(vk_err("semaphore"))?,
                d.create_semaphore(&vk::SemaphoreCreateInfo::default(), None).map_err(vk_err("semaphore"))?,
                d.create_query_pool(&vk::QueryPoolCreateInfo::default().query_type(vk::QueryType::TIMESTAMP).query_count(QUERY_FRAMES * 2), None).map_err(vk_err("query pool"))?,
            )
        };
        let r = Renderer {
            gpu,
            assets,
            w,
            h,
            fw,
            fh,
            vel,
            dye,
            prs,
            div,
            mask,
            scene,
            wet,
            backdrop: None,
            water_push: [0.0; 4],
            p_water,
            p_water_n,
            p_drops,
            p_drops_n,
            p_water_rim,
            bloom,
            impulses,
            rects,
            energy,
            pool,
            sprites,
            rect_count: 0,
            haze: [0.0; 2],
            haze_dir: [0.0, -1.0],
            haze_wind: false,
            p_wind,
            thermal: false,
            p_fire,
            p_cinders,
            p_fire_smoke,
            p_rim,
            p_advect,
            p_vort,
            p_div,
            p_prs,
            p_proj,
            p_mask,
            p_energy,
            p_particles,
            p_smoke,
            p_rift,
            p_shards,
            p_sigil,
            p_down,
            p_up,
            composite: HashMap::new(),
            cmd,
            fence,
            sem_acquire,
            sem_render,
            queries,
            cur: 0,
            frame_no: 0,
            submitted: false,
            offscreen: None,
            hdr_peak: 4.9,
        };
        // Everything the passes write lives in GENERAL for its whole life.
        r.gpu.one_shot(|cmd| unsafe {
            let range = [vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(1).layer_count(1)];
            for i in r.sim_images().into_iter().chain([&r.scene, &r.wet]).chain(&r.bloom) {
                r.gpu.transition(cmd, i.image, 1, vk::ImageLayout::UNDEFINED, GENERAL);
                r.gpu.device.cmd_clear_color_image(cmd, i.image, GENERAL, &vk::ClearColorValue::default(), &range);
            }
            r.gpu.device.cmd_reset_query_pool(cmd, r.queries, 0, QUERY_FRAMES * 2);
        })?;
        Ok(r)
    }

    fn sim_images(&self) -> Vec<&Image> {
        vec![&self.vel[0], &self.vel[1], &self.dye[0], &self.dye[1], &self.prs[0], &self.prs[1], &self.div, &self.mask]
    }

    /// Hand over (or take away) a picture of the desktop behind the
    /// overlay: `w` x `h` sRGB RGBA bytes, the size of the hero output. The
    /// water refracts it; without one only the spell's own layers are bent.
    pub fn set_backdrop(&mut self, grab: Option<(&[u8], u32, u32)>) -> Res<()> {
        self.wait_idle();
        if let Some(old) = self.backdrop.take() {
            self.gpu.destroy_image(&old);
        }
        let Some((rgba, w, h)) = grab else { return Ok(()) };
        if w == 0 || h == 0 || rgba.len() != w as usize * h as usize * 4 {
            return Err(format!("backdrop: {} bytes for {w}x{h}", rgba.len()));
        }
        let g = &self.gpu;
        let image = g.image(w, h, vk::Format::R8G8B8A8_SRGB, vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST, 1)?;
        let staging = g.buffer(rgba.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC, true)?;
        staging.write(0, rgba);
        let region = [vk::BufferImageCopy::default()
            .image_subresource(vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1))
            .image_extent(vk::Extent3D { width: w, height: h, depth: 1 })];
        g.one_shot(|cmd| unsafe {
            g.transition(cmd, image.image, 1, vk::ImageLayout::UNDEFINED, vk::ImageLayout::TRANSFER_DST_OPTIMAL);
            g.device.cmd_copy_buffer_to_image(cmd, staging.buffer, image.image, vk::ImageLayout::TRANSFER_DST_OPTIMAL, &region);
            g.transition(cmd, image.image, 1, vk::ImageLayout::TRANSFER_DST_OPTIMAL, READ);
        })?;
        g.destroy_buffer(&staging);
        self.backdrop = Some(image);
        Ok(())
    }

    pub fn has_backdrop(&self) -> bool {
        self.backdrop.is_some()
    }

    /// Swap in a freshly loaded asset set (preview <-> hero).
    pub fn replace_assets(&mut self, assets: Assets) {
        self.wait_idle();
        let old = std::mem::replace(&mut self.assets, assets);
        old.destroy(&self.gpu);
    }

    pub fn wait_idle(&self) {
        unsafe {
            let _ = self.gpu.device.device_wait_idle();
        }
    }

    pub fn create_swap(&mut self, surface: vk::SurfaceKHR, want_hdr: bool) -> Res<Swap> {
        let g = &self.gpu;
        unsafe {
            if !g.surface_fn.get_physical_device_surface_support(g.pdev, g.qfi, surface).unwrap_or(false) {
                return Err("the GPU cannot present to this Wayland surface".into());
            }
            let caps = g.surface_fn.get_physical_device_surface_capabilities(g.pdev, surface).map_err(vk_err("surface caps"))?;
            let formats = g.surface_fn.get_physical_device_surface_formats(g.pdev, surface).map_err(vk_err("surface formats"))?;
            // scRGB (linear extended sRGB in FP16) when the compositor offers
            // it: Mesa drives wp_color_management_v1 for that colour space.
            let scrgb = formats.iter().find(|f| f.format == vk::Format::R16G16B16A16_SFLOAT && f.color_space == vk::ColorSpaceKHR::EXTENDED_SRGB_LINEAR_EXT);
            let sdr = formats
                .iter()
                .find(|f| f.format == vk::Format::B8G8R8A8_UNORM && f.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR)
                .or_else(|| formats.iter().find(|f| f.format == vk::Format::R8G8B8A8_UNORM && f.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR));
            let (chosen, hdr) = match (want_hdr, scrgb, sdr) {
                (true, Some(f), _) => (*f, true),
                (_, _, Some(f)) => (*f, false),
                _ => return Err("the compositor offers neither scRGB FP16 nor 8-bit sRGB".into()),
            };
            if !caps.supported_composite_alpha.contains(vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED) {
                return Err("the compositor does not support premultiplied alpha swapchains".into());
            }
            let extent = if caps.current_extent.width != u32::MAX { caps.current_extent } else { vk::Extent2D { width: self.w, height: self.h } };
            let mut count = caps.min_image_count.max(3);
            if caps.max_image_count > 0 {
                count = count.min(caps.max_image_count);
            }
            let ci = vk::SwapchainCreateInfoKHR::default()
                .surface(surface)
                .min_image_count(count)
                .image_format(chosen.format)
                .image_color_space(chosen.color_space)
                .image_extent(extent)
                .image_array_layers(1)
                .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
                .pre_transform(vk::SurfaceTransformFlagsKHR::IDENTITY)
                .composite_alpha(vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED)
                .present_mode(vk::PresentModeKHR::FIFO)
                .clipped(true);
            let swapchain = g.swapchain_fn.create_swapchain(&ci, None).map_err(vk_err("create swapchain"))?;
            let images = g.swapchain_fn.get_swapchain_images(swapchain).map_err(vk_err("swapchain images"))?;
            let range = vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(1).layer_count(1);
            let views = images
                .iter()
                .map(|&i| g.device.create_image_view(&vk::ImageViewCreateInfo::default().image(i).view_type(vk::ImageViewType::TYPE_2D).format(chosen.format).subresource_range(range), None))
                .collect::<Result<Vec<_>, _>>()
                .map_err(vk_err("swapchain view"))?;
            if !self.composite.contains_key(&chosen.format) {
                let p = g.graphics_pipe("fullscreen.vert", "composite.frag", &COMPOSITE_BINDINGS, 64, chosen.format, false)?;
                self.composite.insert(chosen.format, p);
            }
            Ok(Swap { surface, swapchain, images, views, format: chosen.format, extent, hdr })
        }
    }

    pub fn destroy_swap(&mut self, s: Swap) {
        self.wait_idle();
        unsafe {
            for v in s.views {
                self.gpu.device.destroy_image_view(v, None);
            }
            self.gpu.swapchain_fn.destroy_swapchain(s.swapchain, None);
            self.gpu.surface_fn.destroy_surface(s.surface, None);
        }
    }

    /// Block until the previous frame's GPU work is done and collect what it
    /// measured.
    pub fn feedback(&mut self) -> Feedback {
        let mut fb = Feedback::default();
        if !self.submitted {
            return fb;
        }
        unsafe {
            let _ = self.gpu.device.wait_for_fences(&[self.fence], true, 1_000_000_000);
            let slot = (self.frame_no.wrapping_sub(1)) % QUERY_FRAMES;
            let mut t = [0u64; 2];
            if self.gpu.device.get_query_pool_results(self.queries, slot * 2, &mut t, vk::QueryResultFlags::TYPE_64).is_ok() && t[1] >= t[0] {
                fb.gpu_ms = Some((t[1] - t[0]) as f32 * self.gpu.timestamp_period_ns * 1e-6);
            }
        }
        fb.energy = self.energy.read::<[f32; 2]>();
        fb
    }

    fn sprite_light(&self, l: &Light) -> ([f32; 4], [f32; 4]) {
        ([l.color[0], l.color[1], l.color[2], l.ambient], [l.pos[0], l.pos[1], l.height, l.range])
    }

    /// Wait for the previous frame, then open this frame's command buffer.
    fn begin(&mut self) -> Res<vk::CommandBuffer> {
        let d = &self.gpu.device;
        unsafe {
            d.wait_for_fences(&[self.fence], true, 1_000_000_000).map_err(vk_err("fence"))?;
            d.reset_fences(&[self.fence]).map_err(vk_err("reset fence"))?;
            d.begin_command_buffer(self.cmd, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT)).map_err(vk_err("begin"))?;
            let slot = self.frame_no % QUERY_FRAMES;
            d.cmd_reset_query_pool(self.cmd, self.queries, slot * 2, 2);
            d.cmd_write_timestamp(self.cmd, vk::PipelineStageFlags::TOP_OF_PIPE, self.queries, slot * 2);
        }
        Ok(self.cmd)
    }

    /// Simulation, scene and bloom: everything up to the final composite.
    fn record(&mut self, cmd: vk::CommandBuffer, f: &FrameDesc) {
        let g = &self.gpu;
        let d = &g.device;
        let hero = [self.w as f32, self.h as f32];
        unsafe {
            if f.clear_fluid {
                let range = [vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(1).layer_count(1)];
                for i in [&self.vel[0], &self.vel[1], &self.dye[0], &self.dye[1], &self.prs[0], &self.prs[1]] {
                    d.cmd_clear_color_image(cmd, i.image, GENERAL, &vk::ClearColorValue::default(), &range);
                }
                g.barrier(cmd);
            }

            if let Some(rects) = f.rects {
                let n = rects.len().min(MAX_RECTS);
                self.rects.write(0, &rects[..n]);
                self.rect_count = n;
                g.dispatch(cmd, &self.p_mask, &[(0, Bind::Storage(&self.mask)), (1, Bind::Ubo(&self.rects))], &MaskPush { hero, count: n as i32 }, self.fw, self.fh);
                g.barrier(cmd);
            }

            let lin = g.linear;
            let border = g.linear_border;
            if f.fluid {
                let n = f.impulses.len().min(MAX_IMPULSES);
                self.impulses.write(0, &f.impulses[..n]);
                let keep = |half: f32| if half > 0.0 { 0.5f32.powf(f.dt / half) } else { 1.0 };
                let (a, b) = (self.cur, 1 - self.cur);
                let push = AdvectPush { hero, dt: f.dt, vel_keep: keep(f.half_life[0]), dye_keep: keep(f.half_life[1]), heat_keep: keep(f.half_life[2]), buoyancy: f.buoyancy, impulses: n as i32 };
                g.dispatch(
                    cmd,
                    &self.p_advect,
                    &[
                        (0, Bind::Tex(&self.vel[a], border, GENERAL)),
                        (1, Bind::Tex(&self.dye[a], border, GENERAL)),
                        (2, Bind::Tex(&self.mask, lin, GENERAL)),
                        (3, Bind::Storage(&self.vel[b])),
                        (4, Bind::Storage(&self.dye[b])),
                        (5, Bind::Ubo(&self.impulses)),
                    ],
                    &push,
                    self.fw,
                    self.fh,
                );
                g.barrier(cmd);
                g.dispatch(cmd, &self.p_vort, &[(0, Bind::Tex(&self.vel[b], lin, GENERAL)), (1, Bind::Tex(&self.mask, lin, GENERAL)), (2, Bind::Storage(&self.vel[a]))], &[f.dt, f.vorticity], self.fw, self.fh);
                g.barrier(cmd);
                g.dispatch(cmd, &self.p_div, &[(0, Bind::Tex(&self.vel[a], lin, GENERAL)), (1, Bind::Tex(&self.mask, lin, GENERAL)), (2, Bind::Storage(&self.div))], &[0u8; 0], self.fw, self.fh);
                g.barrier(cmd);
                // Even iteration count: the result ends in prs[0], which is
                // also next frame's warm start.
                for i in 0..JACOBI_ITERATIONS as usize {
                    let (s, t) = (i % 2, 1 - i % 2);
                    g.dispatch(
                        cmd,
                        &self.p_prs,
                        &[(0, Bind::Tex(&self.prs[s], lin, GENERAL)), (1, Bind::Tex(&self.div, lin, GENERAL)), (2, Bind::Tex(&self.mask, lin, GENERAL)), (3, Bind::Storage(&self.prs[t]))],
                        &[0u8; 0],
                        self.fw,
                        self.fh,
                    );
                    g.barrier(cmd);
                }
                g.dispatch(
                    cmd,
                    &self.p_proj,
                    &[(0, Bind::Tex(&self.vel[a], lin, GENERAL)), (1, Bind::Tex(&self.prs[0], lin, GENERAL)), (2, Bind::Tex(&self.mask, lin, GENERAL)), (3, Bind::Storage(&self.vel[b]))],
                    &[0u8; 0],
                    self.fw,
                    self.fh,
                );
                g.barrier(cmd);
                self.cur = b;
                g.bind(cmd, &self.p_energy, &[(0, Bind::Tex(&self.vel[b], lin, GENERAL)), (1, Bind::Tex(&self.dye[b], lin, GENERAL)), (2, Bind::Ssbo(&self.energy))], &1000.0f32);
                d.cmd_dispatch(cmd, 1, 1, 1);
            }

            if f.particles {
                let s = &f.spawn;
                let push = ParticlePush {
                    hero,
                    origin: s.origin,
                    radii: s.radii,
                    dt: f.dt,
                    drag: f.particle_drag,
                    gravity: f.particle_gravity,
                    speed: s.speed,
                    spawn_start: s.start,
                    spawn_count: s.count,
                    seed: s.seed,
                    pool_size: POOL_SIZE,
                    life_scale: s.life_scale,
                    size_scale: s.size_scale,
                    radial: s.radial,
                    cone: s.cone,
                    dir: s.dir,
                    bounce: f.particle_bounce[0],
                    scatter: f.particle_bounce[1],
                };
                g.bind(cmd, &self.p_particles, &[(0, Bind::Ssbo(&self.pool)), (1, Bind::Tex(&self.vel[self.cur], border, GENERAL)), (2, Bind::Tex(&self.mask, lin, GENERAL))], &push);
                d.cmd_dispatch(cmd, POOL_SIZE.div_ceil(64), 1, 1);
            }
            g.barrier(cmd);

            // 03_water_refraction, optics first: the liquid's normals and
            // thickness into the half-resolution wet target.
            let water = f.fire.as_ref().and_then(|d| d.water.map(|w| (d, w))).zip(self.assets.water.as_ref());
            self.water_push = [0.0; 4];
            let water_book = |b: &crate::assets::Flipbook, opacity: f32, gain: f32, w: &WaterDraw, clip: bool, light: ([f32; 4], [f32; 4])| FlipbookPush {
                rect: if clip { [w.clip[0], w.clip[1], 0.0, 0.0] } else { [0.0; 4] },
                hero,
                rotation: 0.0,
                frame: 0.0,
                atlas: [b.cols, b.rows, b.tile_px, b.gutter_px],
                params: [b.frame_count, b.mv_max_px, opacity, gain],
                light_color: light.0,
                light_pos: light.1,
                albedo: [0.0, 0.0, 0.0, w.body],
            };
            if let Some(((wd, w), wa)) = water {
                let n = wd.sprites.len().min(BURST_SLOT);
                let mut list = [FireSprite::default(); MAX_FIRE_SPRITES];
                list[..n].copy_from_slice(&wd.sprites[..n]);
                if let Some(b) = wd.burst {
                    list[BURST_SLOT] = b;
                }
                self.sprites.write(0, &list);
                self.water_push = [w.refract_px, w.scroll, self.backdrop.is_some() as i32 as f32, w.caustic_gain];
                let half = vk::Rect2D { offset: vk::Offset2D::default(), extent: vk::Extent2D { width: self.fw, height: self.fh } };
                let att = [vk::RenderingAttachmentInfo::default().image_view(self.wet.view).image_layout(GENERAL).load_op(vk::AttachmentLoadOp::CLEAR).store_op(vk::AttachmentStoreOp::STORE)];
                d.cmd_begin_rendering(cmd, &vk::RenderingInfo::default().render_area(half).layer_count(1).color_attachments(&att));
                d.cmd_set_viewport(cmd, 0, &[vk::Viewport { x: 0.0, y: 0.0, width: self.fw as f32, height: self.fh as f32, min_depth: 0.0, max_depth: 1.0 }]);
                d.cmd_set_scissor(cmd, 0, &[half]);
                let dark = ([0.0; 4], [0.0, 0.0, 1.0, 1.0]);
                let binds = |b, normal, list| water_binds(b, normal, list, lin);
                if n > 0 {
                    g.bind(cmd, &self.p_water_n, &binds(&wa.stream, &wa.stream_normal, &self.sprites), &water_book(&wa.stream, 1.0, 1.0, &w, false, dark));
                    d.cmd_draw(cmd, 6, n as u32, 0, 0);
                }
                if wd.burst.is_some() {
                    g.bind(cmd, &self.p_water_n, &binds(&wa.splash, &wa.splash_normal, &self.sprites), &water_book(&wa.splash, 1.0, 1.0, &w, true, dark));
                    d.cmd_draw(cmd, 6, 1, 0, BURST_SLOT as u32);
                }
                if f.particles {
                    g.bind(cmd, &self.p_drops_n, &binds(&wa.droplets, &wa.droplets_normal, &self.pool), &water_book(&wa.droplets, f.shard_opacity, 1.0, &w, false, dark));
                    d.cmd_draw(cmd, 6, POOL_SIZE, 0, 0);
                }
                d.cmd_end_rendering(cmd);
                g.barrier(cmd);
            }

            // Scene, premultiplied, into the linear FP16 working target.
            let full = vk::Rect2D { offset: vk::Offset2D::default(), extent: vk::Extent2D { width: self.w, height: self.h } };
            let att = [vk::RenderingAttachmentInfo::default().image_view(self.scene.view).image_layout(GENERAL).load_op(vk::AttachmentLoadOp::CLEAR).store_op(vk::AttachmentStoreOp::STORE)];
            d.cmd_begin_rendering(cmd, &vk::RenderingInfo::default().render_area(full).layer_count(1).color_attachments(&att));
            d.cmd_set_viewport(cmd, 0, &[vk::Viewport { x: 0.0, y: 0.0, width: self.w as f32, height: self.h as f32, min_depth: 0.0, max_depth: 1.0 }]);
            d.cmd_set_scissor(cmd, 0, &[full]);
            let (light_color, light_pos) = self.sprite_light(&f.light);
            // SPEC section 1 palette, scene-referred linear Rec.709.
            let smoke_albedo = [0.05, 0.04, 0.09, 0.0];
            let fire = f.fire.as_ref().filter(|d| !d.wind && d.water.is_none()).zip(self.assets.fire.as_ref());
            let wind = f.fire.as_ref().filter(|d| d.wind).zip(self.assets.wind.as_ref());
            // SPEC 01 palette: carbon-charcoal soot.
            let soot = [0.035, 0.030, 0.028, 0.0];
            self.haze = [0.0; 2];
            self.haze_dir = [0.0, -1.0];
            self.haze_wind = false;
            self.thermal = fire.is_some();
            // SPEC 02 palette: cool alabaster-silver mist.
            let mist = [0.76, 0.81, 0.86, 0.0];
            if let (Some((fd, fa)), true) = (fire, f.fluid) {
                // Heat field through the blackbody LUT: up to about 2400 K.
                let push = SmokePush { hero, density_scale: 1.3, heat_gain: 0.22, light_color, light_pos, albedo: soot, heat_color: [0.30, 0.55, 0.0, 0.0] };
                g.bind(cmd, &self.p_fire_smoke, &[(0, Bind::Tex(&self.dye[self.cur], lin, GENERAL)), (1, Bind::Tex(&fa.lut, lin, READ))], &push);
                d.cmd_draw(cmd, 3, 1, 0, 0);
                self.haze = [fd.haze_px, fd.haze_scroll];
            } else if let (Some((wd, _)), true) = (wind, f.fluid) {
                // The solver's mist; what the slash left in the heat channel
                // glows faintly in the condensation arc's jade.
                let push = SmokePush { hero, density_scale: 1.25, heat_gain: 0.05, light_color, light_pos, albedo: mist, heat_color: [1.4, 4.8, 5.6, 0.0] };
                g.bind(cmd, &self.p_smoke, &[(0, Bind::Tex(&self.dye[self.cur], lin, GENERAL))], &push);
                d.cmd_draw(cmd, 3, 1, 0, 0);
                self.haze = [wd.haze_px, wd.haze_scroll];
                self.haze_dir = wd.haze_dir;
                self.haze_wind = true;
            } else if f.fluid {
                let push = SmokePush { hero, density_scale: 1.6, heat_gain: 1.0, light_color, light_pos, albedo: smoke_albedo, heat_color: [0.9, 3.8, 9.5, 0.0] };
                g.bind(cmd, &self.p_smoke, &[(0, Bind::Tex(&self.dye[self.cur], lin, GENERAL))], &push);
                d.cmd_draw(cmd, 3, 1, 0, 0);
            }
            if let Some((fd, fa)) = fire {
                // Warm 2400 K bounce on the borders of nearby windows.
                if self.rect_count > 0 && (fd.lights[0][2] > 0.0 || fd.lights[1][2] > 0.0) {
                    let push = RimPush { hero, count: self.rect_count as i32, band: 10.0 * hero[1] / 2160.0, light: fd.lights, color: [2.4, 0.95, 0.20, 0.2] };
                    g.bind(cmd, &self.p_rim, &[(0, Bind::Ubo(&self.rects))], &push);
                    d.cmd_draw(cmd, 6, self.rect_count as u32, 0, 0);
                }
                let n = fd.sprites.len().min(BURST_SLOT);
                let mut list = [FireSprite::default(); MAX_FIRE_SPRITES];
                list[..n].copy_from_slice(&fd.sprites[..n]);
                if let Some(b) = fd.burst {
                    list[BURST_SLOT] = b;
                }
                self.sprites.write(0, &list);
                let book = |b: &crate::assets::Flipbook, tune: [f32; 4], opacity: f32, gain: f32| FlipbookPush {
                    rect: tune,
                    hero,
                    rotation: 0.0,
                    frame: 0.0,
                    atlas: [b.cols, b.rows, b.tile_px, b.gutter_px],
                    params: [b.frame_count, b.mv_max_px, opacity, gain],
                    light_color,
                    light_pos,
                    albedo: soot,
                };
                if n > 0 {
                    let (b, t) = (&fa.plume, &fa.plume.tex);
                    // The trail keeps little of the plume's soot shell: the fluid carries the smoke.
                    g.bind(
                        cmd,
                        &self.p_fire,
                        &[(0, Bind::Tex(&t[0], lin, READ)), (1, Bind::Tex(&t[1], lin, READ)), (2, Bind::Tex(&t[2], lin, READ)), (3, Bind::Tex(&t[3], lin, READ)), (4, Bind::Ssbo(&self.sprites)), (5, Bind::Tex(&fa.lut, lin, READ)), (6, dye_bind(&self.dye[self.cur], lin)), (7, Bind::Tex(&self.mask, lin, GENERAL))],
                        // Many puffs overlap along the ribbon and their emission adds
                        // up: each one carries a share, so the body of the trail
                        // stays amber and only the head and the burst reach white.
                        &book(b, [0.6, 0.34, 0.5, 0.0], 1.0, 0.42),
                    );
                    d.cmd_draw(cmd, 6, n as u32, 0, 0);
                }
                if fd.burst.is_some() {
                    let (b, t) = (&fa.burst, &fa.burst.tex);
                    g.bind(
                        cmd,
                        &self.p_fire,
                        &[(0, Bind::Tex(&t[0], lin, READ)), (1, Bind::Tex(&t[1], lin, READ)), (2, Bind::Tex(&t[2], lin, READ)), (3, Bind::Tex(&t[3], lin, READ)), (4, Bind::Ssbo(&self.sprites)), (5, Bind::Tex(&fa.lut, lin, READ)), (6, dye_bind(&self.dye[self.cur], lin)), (7, Bind::Tex(&self.mask, lin, GENERAL))],
                        &book(b, [0.6, 0.6, 1.0, 0.0], 1.0, 1.0),
                    );
                    d.cmd_draw(cmd, 6, 1, 0, BURST_SLOT as u32);
                }
                if f.particles {
                    let (b, t) = (&fa.embers, &fa.embers.tex);
                    g.bind(
                        cmd,
                        &self.p_cinders,
                        &[(0, Bind::Tex(&t[0], lin, READ)), (1, Bind::Tex(&t[1], lin, READ)), (2, Bind::Tex(&t[2], lin, READ)), (3, Bind::Tex(&t[3], lin, READ)), (4, Bind::Ssbo(&self.pool)), (5, Bind::Tex(&fa.lut, lin, READ)), (6, dye_bind(&self.dye[self.cur], lin)), (7, Bind::Tex(&self.mask, lin, GENERAL))],
                        &book(b, [0.0, 0.0, 1.0, 0.0], f.shard_opacity, 1.0),
                    );
                    d.cmd_draw(cmd, 6, POOL_SIZE, 0, 0);
                }
            }
            if let Some((wd, wa)) = wind {
                let n = wd.sprites.len().min(BURST_SLOT);
                let mut list = [FireSprite::default(); MAX_FIRE_SPRITES];
                list[..n].copy_from_slice(&wd.sprites[..n]);
                if let Some(b) = wd.burst {
                    list[BURST_SLOT] = b;
                }
                self.sprites.write(0, &list);
                let book = |b: &crate::assets::Flipbook, opacity: f32, gain: f32, albedo: [f32; 4]| FlipbookPush {
                    rect: [0.0; 4],
                    hero,
                    rotation: 0.0,
                    frame: 0.0,
                    atlas: [b.cols, b.rows, b.tile_px, b.gutter_px],
                    params: [b.frame_count, b.mv_max_px, opacity, gain],
                    light_color,
                    light_pos,
                    albedo,
                };
                // Ribbons and the arc are cut at the window colliders (binding 5).
                let draw = |b: &crate::assets::Flipbook, push: &FlipbookPush| {
                    let t = &b.tex;
                    g.bind(
                        cmd,
                        &self.p_wind,
                        &[(0, Bind::Tex(&t[0], lin, READ)), (1, Bind::Tex(&t[1], lin, READ)), (2, Bind::Tex(&t[2], lin, READ)), (3, Bind::Tex(&t[3], lin, READ)), (4, Bind::Ssbo(&self.sprites)), (5, Bind::Tex(&self.mask, lin, GENERAL))],
                        push,
                    );
                };
                if n > 0 {
                    draw(&wa.ribbon, &book(&wa.ribbon, 1.0, 0.55, mist));
                    d.cmd_draw(cmd, 6, n as u32, 0, 0);
                }
                if wd.burst.is_some() {
                    draw(&wa.slash, &book(&wa.slash, 1.0, 1.0, mist));
                    d.cmd_draw(cmd, 6, 1, 0, BURST_SLOT as u32);
                }
                if f.particles {
                    // Silver-green leaf slivers.
                    let t = &wa.debris.tex;
                    g.bind(
                        cmd,
                        &self.p_shards,
                        &[(0, Bind::Tex(&t[0], lin, READ)), (1, Bind::Tex(&t[1], lin, READ)), (2, Bind::Tex(&t[2], lin, READ)), (3, Bind::Tex(&t[3], lin, READ)), (4, Bind::Ssbo(&self.pool))],
                        &book(&wa.debris, f.shard_opacity, 1.0, [0.50, 0.62, 0.46, 0.0]),
                    );
                    d.cmd_draw(cmd, 6, POOL_SIZE, 0, 0);
                }
            }
            if let Some(((wd, w), wa)) = water {
                // The liquid body and its glints over whatever else is in the scene.
                let light = (light_color, light_pos);
                let n = wd.sprites.len().min(BURST_SLOT);
                let binds = |b, normal, list| water_binds(b, normal, list, lin);
                if let Some((edge, spread, intensity)) = w.rim {
                    // Specular ripple reflection along the struck window's top border.
                    let band = 18.0 * hero[1] / 2160.0;
                    let push = FlipbookPush {
                        rect: [(edge[0] + edge[1]) * 0.5, edge[2] + band, (edge[1] - edge[0]) * 0.5, band * 2.5],
                        hero,
                        rotation: 0.0,
                        frame: 0.0,
                        atlas: edge,
                        params: [spread, w.scroll, intensity, band],
                        // SPEC 03 palette: ice-aqua specular.
                        light_color: [3.5, 6.8, 9.0, 0.0],
                        light_pos: [0.0; 4],
                        albedo: [0.0; 4],
                    };
                    g.bind(cmd, &self.p_water_rim, &[(0, Bind::Tex(&wa.ripple, g.linear_repeat, READ)), (1, Bind::Tex(&wa.caustics, g.linear_repeat, READ))], &push);
                    d.cmd_draw(cmd, 6, 1, 0, 0);
                }
                if n > 0 {
                    g.bind(cmd, &self.p_water, &binds(&wa.stream, &wa.stream_normal, &self.sprites), &water_book(&wa.stream, 1.0, 0.35, &w, false, light));
                    d.cmd_draw(cmd, 6, n as u32, 0, 0);
                }
                if wd.burst.is_some() {
                    g.bind(cmd, &self.p_water, &binds(&wa.splash, &wa.splash_normal, &self.sprites), &water_book(&wa.splash, 1.0, 0.6, &w, true, light));
                    d.cmd_draw(cmd, 6, 1, 0, BURST_SLOT as u32);
                }
                if f.particles {
                    g.bind(cmd, &self.p_drops, &binds(&wa.droplets, &wa.droplets_normal, &self.pool), &water_book(&wa.droplets, f.shard_opacity, 1.0, &w, false, light));
                    d.cmd_draw(cmd, 6, POOL_SIZE, 0, 0);
                }
            }
            if let Some(r) = &f.rift {
                let b = &self.assets.rift;
                let push = FlipbookPush {
                    rect: [r.centre[0], r.centre[1], r.half[0], r.half[1]],
                    hero,
                    rotation: 0.0,
                    frame: r.frame,
                    atlas: [b.cols, b.rows, b.tile_px, b.gutter_px],
                    params: [b.frame_count, b.mv_max_px, r.opacity, 1.0],
                    light_color,
                    light_pos,
                    albedo: smoke_albedo,
                };
                let t = &b.tex;
                g.bind(cmd, &self.p_rift, &[(0, Bind::Tex(&t[0], lin, READ)), (1, Bind::Tex(&t[1], lin, READ)), (2, Bind::Tex(&t[2], lin, READ)), (3, Bind::Tex(&t[3], lin, READ))], &push);
                d.cmd_draw(cmd, 6, 1, 0, 0);
            }
            if let Some(s) = &f.sigil {
                let push = SigilPush {
                    rect: [s.centre[0], s.centre[1], s.half[0], s.half[1]],
                    hero,
                    rotation: s.rotation,
                    frame: 0.0,
                    erosion: [s.threshold, 0.07, s.burn_gain, s.opacity],
                    light_color,
                    light_pos,
                    // Burn front: +8.0 linear cyan-white (SPEC section 3).
                    burn_color: [1.03, 4.29, 8.0, 1.0],
                };
                let t = &self.assets.sigil.tex;
                g.bind(
                    cmd,
                    &self.p_sigil,
                    &[(0, Bind::Tex(&t[0], lin, READ)), (1, Bind::Tex(&t[1], lin, READ)), (2, Bind::Tex(&t[2], lin, READ)), (3, Bind::Tex(&t[3], lin, READ)), (4, Bind::Tex(&t[4], lin, READ))],
                    &push,
                );
                d.cmd_draw(cmd, 6, 1, 0, 0);
            }
            if f.particles && fire.is_none() && wind.is_none() && water.is_none() {
                let b = &self.assets.embers;
                let push = FlipbookPush {
                    rect: [0.0; 4],
                    hero,
                    rotation: 0.0,
                    frame: 0.0,
                    atlas: [b.cols, b.rows, b.tile_px, b.gutter_px],
                    params: [b.frame_count, b.mv_max_px, f.shard_opacity, 1.0],
                    light_color,
                    light_pos,
                    // Crystalline shards: far brighter than smoke under the same light.
                    albedo: [0.55, 0.6, 0.75, 0.0],
                };
                let t = &b.tex;
                g.bind(
                    cmd,
                    &self.p_shards,
                    &[(0, Bind::Tex(&t[0], lin, READ)), (1, Bind::Tex(&t[1], lin, READ)), (2, Bind::Tex(&t[2], lin, READ)), (3, Bind::Tex(&t[3], lin, READ)), (4, Bind::Ssbo(&self.pool))],
                    &push,
                );
                d.cmd_draw(cmd, 6, POOL_SIZE, 0, 0);
            }
            d.cmd_end_rendering(cmd);
            g.barrier(cmd);

            // Three-level bloom of everything above reference white.
            g.dispatch(cmd, &self.p_down, &[(0, Bind::Tex(&self.scene, lin, GENERAL)), (1, Bind::Storage(&self.bloom[0]))], &[1.0f32, 0.5], self.bloom[0].w, self.bloom[0].h);
            g.barrier(cmd);
            for i in 1..3 {
                g.dispatch(cmd, &self.p_down, &[(0, Bind::Tex(&self.bloom[i - 1], lin, GENERAL)), (1, Bind::Storage(&self.bloom[i]))], &[0.0f32, 0.0], self.bloom[i].w, self.bloom[i].h);
                g.barrier(cmd);
            }
            for i in (0..2).rev() {
                g.dispatch(cmd, &self.p_up, &[(0, Bind::Tex(&self.bloom[i + 1], lin, GENERAL)), (1, Bind::Storage(&self.bloom[i]))], &[0.85f32, 1.0], self.bloom[i].w, self.bloom[i].h);
                g.barrier(cmd);
            }

        }
    }

    /// Final pass into `view`, which is in COLOR_ATTACHMENT_OPTIMAL.
    fn composite(&self, cmd: vk::CommandBuffer, view: vk::ImageView, extent: vk::Extent2D, format: vk::Format, hdr: bool) {
        let g = &self.gpu;
        let d = &g.device;
        unsafe {
            let area = vk::Rect2D { offset: vk::Offset2D::default(), extent };
            let att = [vk::RenderingAttachmentInfo::default()
                .image_view(view)
                .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::STORE)];
            d.cmd_begin_rendering(cmd, &vk::RenderingInfo::default().render_area(area).layer_count(1).color_attachments(&att));
            d.cmd_set_viewport(cmd, 0, &[vk::Viewport { x: 0.0, y: 0.0, width: extent.width as f32, height: extent.height as f32, min_depth: 0.0, max_depth: 1.0 }]);
            d.cmd_set_scissor(cmd, 0, &[area]);
            let push = CompositePush {
                bloom_strength: 0.6,
                peak: self.hdr_peak,
                dither_lsb: if hdr { 1.0 / 1023.0 } else { 1.0 / 255.0 },
                sdr: (!hdr) as i32 | (self.thermal as i32) << 1 | ((self.water_push[0] > 0.0 || self.water_push[3] > 0.0) as i32) << 2,
                hero: [self.w as f32, self.h as f32],
                haze_px: self.haze[0],
                haze_scroll: self.haze[1],
                haze_dir: self.haze_dir,
                pad: [0.0; 2],
                water: self.water_push,
            };
            // Water bindings: stand-ins unless the water draws this frame.
            let noise = &self.assets.blue_noise;
            let (ripple, caustics) = match &self.assets.water {
                Some(w) => (&w.ripple, &w.caustics),
                None => (noise, noise),
            };
            let grab = self.backdrop.as_ref().unwrap_or(noise);
            // The haze is only on while its spell draws; otherwise the binding is a stand-in.
            let haze = match (self.haze_wind, &self.assets.wind, &self.assets.fire) {
                (true, Some(w), _) => &w.shear,
                (false, _, Some(f)) => &f.haze,
                _ => &self.assets.blue_noise,
            };
            g.bind(
                cmd,
                &self.composite[&format],
                &[
                    (0, Bind::Tex(&self.scene, g.linear, GENERAL)),
                    (1, Bind::Tex(&self.bloom[0], g.linear, GENERAL)),
                    (2, Bind::Tex(&self.assets.blue_noise, g.nearest, READ)),
                    (3, Bind::Tex(haze, g.linear_repeat, READ)),
                    (4, Bind::Tex(&self.dye[self.cur], g.linear, GENERAL)),
                    (5, Bind::Tex(&self.wet, g.linear, GENERAL)),
                    (6, Bind::Tex(grab, g.linear, READ)),
                    (7, Bind::Tex(ripple, g.linear_repeat, READ)),
                    (8, Bind::Tex(caustics, g.linear_repeat, READ)),
                ],
                &push,
            );
            d.cmd_draw(cmd, 3, 1, 0, 0);
            d.cmd_end_rendering(cmd);
        }
    }

    fn end(&mut self, cmd: vk::CommandBuffer, wait: Option<vk::Semaphore>, signal: Option<vk::Semaphore>) -> Res<()> {
        let d = &self.gpu.device;
        unsafe {
            let slot = self.frame_no % QUERY_FRAMES;
            d.cmd_write_timestamp(cmd, vk::PipelineStageFlags::BOTTOM_OF_PIPE, self.queries, slot * 2 + 1);
            d.end_command_buffer(cmd).map_err(vk_err("end"))?;
            let cmds = [cmd];
            let waits: Vec<_> = wait.into_iter().collect();
            let signals: Vec<_> = signal.into_iter().collect();
            let stages = vec![vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT; waits.len()];
            let submit = [vk::SubmitInfo::default().command_buffers(&cmds).wait_semaphores(&waits).wait_dst_stage_mask(&stages).signal_semaphores(&signals)];
            d.queue_submit(self.gpu.queue, &submit, self.fence).map_err(vk_err("submit"))?;
        }
        self.submitted = true;
        self.frame_no = self.frame_no.wrapping_add(1);
        Ok(())
    }

    /// Record, submit and present one frame. `Ok(false)` means the swapchain
    /// is out of date and must be recreated.
    pub fn frame(&mut self, swap: &Swap, f: &FrameDesc) -> Res<bool> {
        unsafe {
            self.gpu.device.wait_for_fences(&[self.fence], true, 1_000_000_000).map_err(vk_err("fence"))?;
            let index = match self.gpu.swapchain_fn.acquire_next_image(swap.swapchain, 1_000_000_000, self.sem_acquire, vk::Fence::null()) {
                Ok((i, _)) => i as usize,
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => return Ok(false),
                Err(e) => return Err(format!("acquire: {e}")),
            };
            let cmd = self.begin()?;
            self.record(cmd, f);
            self.gpu.transition(cmd, swap.images[index], 1, vk::ImageLayout::UNDEFINED, vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL);
            self.composite(cmd, swap.views[index], swap.extent, swap.format, swap.hdr);
            self.gpu.transition(cmd, swap.images[index], 1, vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL, vk::ImageLayout::PRESENT_SRC_KHR);
            self.end(cmd, Some(self.sem_acquire), Some(self.sem_render))?;
            let (signals, chains, indices) = ([self.sem_render], [swap.swapchain], [index as u32]);
            match self.gpu.swapchain_fn.queue_present(self.gpu.queue, &vk::PresentInfoKHR::default().wait_semaphores(&signals).swapchains(&chains).image_indices(&indices)) {
                Ok(_) => Ok(true),
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => Ok(false),
                Err(e) => Err(format!("present: {e}")),
            }
        }
    }

    /// Render one frame with no window system: same passes, composited
    /// through the SDR path into an RGBA8 image. With `readback` the
    /// premultiplied sRGB-encoded pixels are returned.
    pub fn frame_offscreen(&mut self, f: &FrameDesc, readback: bool) -> Res<Option<Vec<u8>>> {
        const FORMAT: vk::Format = vk::Format::R8G8B8A8_UNORM;
        if self.offscreen.is_none() {
            let image = self.gpu.image(self.w, self.h, FORMAT, vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC, 1)?;
            let buffer = self.gpu.buffer(self.w as u64 * self.h as u64 * 4, vk::BufferUsageFlags::TRANSFER_DST, true)?;
            if !self.composite.contains_key(&FORMAT) {
                let p = self.gpu.graphics_pipe("fullscreen.vert", "composite.frag", &COMPOSITE_BINDINGS, 64, FORMAT, false)?;
                self.composite.insert(FORMAT, p);
            }
            self.offscreen = Some((image, buffer));
        }
        let cmd = self.begin()?;
        self.record(cmd, f);
        let (image, buffer) = self.offscreen.as_ref().unwrap();
        let extent = vk::Extent2D { width: self.w, height: self.h };
        self.gpu.transition(cmd, image.image, 1, vk::ImageLayout::UNDEFINED, vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL);
        self.composite(cmd, image.view, extent, FORMAT, false);
        if readback {
            self.gpu.transition(cmd, image.image, 1, vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL, vk::ImageLayout::TRANSFER_SRC_OPTIMAL);
            let region = [vk::BufferImageCopy::default()
                .image_subresource(vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1))
                .image_extent(vk::Extent3D { width: self.w, height: self.h, depth: 1 })];
            unsafe { self.gpu.device.cmd_copy_image_to_buffer(cmd, image.image, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, buffer.buffer, &region) };
        }
        self.end(cmd, None, None)?;
        if !readback {
            return Ok(None);
        }
        unsafe { self.gpu.device.wait_for_fences(&[self.fence], true, 5_000_000_000).map_err(vk_err("fence"))? };
        let (_, buffer) = self.offscreen.as_ref().unwrap();
        let mut out = vec![0u8; buffer.size as usize];
        unsafe { std::ptr::copy_nonoverlapping(buffer.ptr, out.as_mut_ptr(), out.len()) };
        Ok(Some(out))
    }

    /// Zero the shard pool (every slot dead).
    pub fn clear_pool(&self) {
        self.pool.write(0, &vec![0u8; (POOL_SIZE * 32) as usize]);
    }
}
