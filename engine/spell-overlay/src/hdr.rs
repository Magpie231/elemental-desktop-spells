//! Live Vulkan presentation. Solar resolves directly to writable, full-size
//! scRGB swapchains. Scaled and SDR outputs blit from a device-local image.
//! Only the menu and CPU fallback use the 720p upload.
use crate::gpu::{Buffer, Gpu, Image};
use ash::vk;
use spell_ipc::now_ns;
use std::ffi::c_void;

/// Monotonic timestamps bracketing acquire, queue submission and present.
/// All three record host API latency. GPU execution has separate timestamps.
#[derive(Default)]
pub struct FrameTimes {
    pub requested: u64,
    pub acquired: u64,
    pub submitted: u64,
}

pub struct Presenter<'a> {
    g: &'a Gpu,
    surface: vk::SurfaceKHR,
    chain: vk::SwapchainKHR,
    extent: vk::Extent2D,
    images: Vec<vk::Image>,
    storage: Vec<vk::ImageView>,
    commands: Vec<vk::CommandBuffer>,
    ready: Vec<vk::Semaphore>,
    upload: Option<Buffer>,
    source: Option<Image>,
    acquired: vk::Fence,
    pub hdr: bool,
    pub mailbox: bool,
}

const FLOAT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;
const SDR: vk::Format = vk::Format::B8G8R8A8_UNORM;
pub enum ColorMode {
    PreferScRgb,
    PreferSdr,
    SdrOnly,
}

fn err(e: vk::Result) -> String {
    format!("Vulkan presentation failed ({e})")
}

impl<'a> Presenter<'a> {
    pub fn open(g: &'a Gpu, display: *mut c_void, window: *mut c_void, w: u32, h: u32, solar: bool, mode: ColorMode) -> Result<Self, String> {
        let mut view = Self {
            g,
            surface: g.wl_surface(display, window)?,
            chain: vk::SwapchainKHR::null(),
            extent: vk::Extent2D { width: w, height: h },
            images: vec![],
            storage: vec![],
            commands: vec![],
            ready: vec![],
            upload: None,
            source: None,
            acquired: vk::Fence::null(),
            hdr: false,
            mailbox: false,
        };
        unsafe {
            let formats = g.surface_fn.get_physical_device_surface_formats(g.pdev, view.surface).map_err(err)?;
            let caps = g.surface_fn.get_physical_device_surface_capabilities(g.pdev, view.surface).map_err(err)?;
            let float_space = vk::ColorSpaceKHR::EXTENDED_SRGB_LINEAR_EXT;
            let want_hdr = match mode {
                ColorMode::PreferScRgb => true,
                ColorMode::PreferSdr => !formats.iter().any(|f| f.format == SDR && f.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR),
                ColorMode::SdrOnly => false,
            };
            view.hdr = want_hdr && g.colorspace_ext && formats.iter().any(|f| f.format == FLOAT && f.color_space == float_space);
            let (format, space) = if view.hdr {
                (FLOAT, float_space)
            } else {
                (SDR, vk::ColorSpaceKHR::SRGB_NONLINEAR)
            };
            let usage = vk::ImageUsageFlags::TRANSFER_DST;
            let alpha = vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED;
            let features = g.instance.get_physical_device_format_properties(g.pdev, format).optimal_tiling_features;
            if (!view.hdr && !solar)
                || !formats.iter().any(|f| f.format == format && f.color_space == space)
                || !caps.supported_usage_flags.contains(usage)
                || !caps.supported_composite_alpha.contains(alpha)
                || !features.contains(vk::FormatFeatureFlags::BLIT_SRC | vk::FormatFeatureFlags::BLIT_DST | vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR)
                || !g.surface_fn.get_physical_device_surface_support(g.pdev, g.qfi, view.surface).map_err(err)?
            {
                return Err("premultiplied Vulkan blit unavailable".into());
            }
            if caps.current_extent.width != u32::MAX {
                view.extent = caps.current_extent;
            }
            let mut count = caps.min_image_count.max(3);
            if caps.max_image_count != 0 {
                count = count.min(caps.max_image_count);
            }
            let modes = g.surface_fn.get_physical_device_surface_present_modes(g.pdev, view.surface).map_err(err)?;
            view.mailbox = solar && modes.contains(&vk::PresentModeKHR::MAILBOX) && std::env::var("SPELL_PRESENT_MODE").as_deref() != Ok("fifo");
            let writable = solar
                && view.hdr
                && caps.supported_usage_flags.contains(vk::ImageUsageFlags::STORAGE)
                && features.contains(vk::FormatFeatureFlags::STORAGE_IMAGE)
                && std::env::var("SPELL_NATIVE").as_deref() != Ok("0");
            let ci = vk::SwapchainCreateInfoKHR::default()
                .surface(view.surface)
                .min_image_count(count)
                .image_format(format)
                .image_color_space(space)
                .image_extent(view.extent)
                .image_array_layers(1)
                .image_usage(usage)
                .pre_transform(caps.current_transform)
                .composite_alpha(alpha)
                .present_mode(if view.mailbox {
                    vk::PresentModeKHR::MAILBOX
                } else {
                    vk::PresentModeKHR::FIFO
                })
                .clipped(true);
            let native = if writable {
                g.swapchain_fn
                    .create_swapchain(&ci.image_usage(usage | vk::ImageUsageFlags::STORAGE), None)
                    .ok()
            } else {
                None
            };
            view.chain = match native {
                Some(chain) => chain,
                None => g.swapchain_fn.create_swapchain(&ci, None).map_err(err)?,
            };
            view.images = g.swapchain_fn.get_swapchain_images(view.chain).map_err(err)?;
            if native.is_some() {
                let subresource = vk::ImageSubresourceRange::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .layer_count(1)
                    .level_count(1);
                for &image in &view.images {
                    let info = vk::ImageViewCreateInfo::default()
                        .image(image)
                        .format(format)
                        .view_type(vk::ImageViewType::TYPE_2D)
                        .subresource_range(subresource);
                    view.storage.push(g.device.create_image_view(&info, None).map_err(err)?);
                }
            }
            view.upload = Some(g.buffer(1280 * 720 * 8, vk::BufferUsageFlags::TRANSFER_SRC, true)?);
            view.source = Some(g.image(1280, 720, format, usage | vk::ImageUsageFlags::TRANSFER_SRC | vk::ImageUsageFlags::SAMPLED, 1)?);
            view.acquired = g.device.create_fence(&vk::FenceCreateInfo::default(), None).map_err(err)?;
            // The presentation engine is done waiting on a semaphore when
            // that exact swapchain image is acquired again.
            view.commands = g
                .device
                .allocate_command_buffers(
                    &vk::CommandBufferAllocateInfo::default()
                        .command_pool(g.cmd_pool)
                        .command_buffer_count(view.images.len() as u32),
                )
                .map_err(err)?;
            for _ in &view.images {
                view.ready
                    .push(g.device.create_semaphore(&vk::SemaphoreCreateInfo::default(), None).map_err(err)?);
            }
        }
        Ok(view)
    }

    fn acquire(&self, times: &mut FrameTimes) -> Result<u32, String> {
        let g = self.g;
        unsafe {
            times.requested = now_ns();
            let (i, _) = g
                .swapchain_fn
                .acquire_next_image(self.chain, 1_000_000_000, vk::Semaphore::null(), self.acquired)
                .map_err(err)?;
            g.device.wait_for_fences(&[self.acquired], true, 1_000_000_000).map_err(err)?;
            g.device.reset_fences(&[self.acquired]).map_err(err)?;
            times.acquired = now_ns();
            Ok(i)
        }
    }

    fn submit(&self, i: u32, times: &mut FrameTimes) -> Result<(), String> {
        let g = self.g;
        times.submitted = now_ns();
        let ready = self.ready[i as usize];
        unsafe {
            g.swapchain_fn
                .queue_present(
                    g.queue,
                    &vk::PresentInfoKHR::default()
                        .wait_semaphores(&[ready])
                        .swapchains(&[self.chain])
                        .image_indices(&[i]),
                )
                .map_err(err)?;
        }
        Ok(())
    }
    pub fn native(&self, width: u32) -> bool {
        !self.storage.is_empty() && width == self.extent.width && width * 9 / 16 == self.extent.height
    }
    pub fn resolve(&self, times: &mut FrameTimes, record: impl FnOnce(vk::Image, vk::ImageView, vk::Semaphore) -> bool) -> Result<(), String> {
        let i = self.acquire(times)? as usize;
        if !record(self.images[i], self.storage[i], self.ready[i]) {
            return Err("native resolve failed".into());
        }
        self.submit(i as u32, times)
    }

    pub fn present(&self, times: &mut FrameTimes, direct: Option<(vk::Image, u32)>, draw: impl FnOnce(*mut u16) -> bool) -> Result<(), String> {
        let g = self.g;
        let upload = self.upload.as_ref().unwrap();
        let (src, width) = match direct {
            Some((image, _)) if image == vk::Image::null() => return Err("Solar draw failed".into()),
            Some(image) => image,
            None => {
                if !draw(upload.ptr.cast()) {
                    return Err("assembly conversion failed".into());
                }
                (self.source.as_ref().unwrap().image, 1280)
            }
        };
        unsafe {
            let i = self.acquire(times)?;
            let dst = self.images[i as usize];
            let cmd = self.commands[i as usize];
            let ready = self.ready[i as usize];
            g.device.reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty()).map_err(err)?;
            g.device
                .begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT))
                .map_err(err)?;
            let layer = vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1);
            let transfer = vk::ImageLayout::TRANSFER_DST_OPTIMAL;
            let read = vk::ImageLayout::TRANSFER_SRC_OPTIMAL;
            if direct.is_none() {
                g.transition(cmd, src, 1, vk::ImageLayout::UNDEFINED, transfer);
                let copy = vk::BufferImageCopy::default().image_subresource(layer).image_extent(vk::Extent3D {
                    width: 1280,
                    height: 720,
                    depth: 1,
                });
                g.device.cmd_copy_buffer_to_image(cmd, upload.buffer, src, transfer, &[copy]);
                g.transition(cmd, src, 1, transfer, read);
            } else {
                g.transition(cmd, src, 1, vk::ImageLayout::GENERAL, read);
            }
            g.transition(cmd, dst, 1, vk::ImageLayout::UNDEFINED, transfer);
            let offsets = |x, y| [vk::Offset3D::default(), vk::Offset3D { x, y, z: 1 }];
            let blit = vk::ImageBlit::default()
                .src_subresource(layer)
                .dst_subresource(layer)
                .src_offsets(offsets(width as i32, (width * 9 / 16) as i32))
                .dst_offsets(offsets(self.extent.width as i32, self.extent.height as i32));
            g.device.cmd_blit_image(cmd, src, read, dst, transfer, &[blit], vk::Filter::LINEAR);
            if direct.is_some() {
                g.transition(cmd, src, 1, read, vk::ImageLayout::GENERAL);
            }
            g.transition(cmd, dst, 1, transfer, vk::ImageLayout::PRESENT_SRC_KHR);
            g.device.end_command_buffer(cmd).map_err(err)?;
            let cmds = [cmd];
            let signal = [ready];
            let submit = vk::SubmitInfo::default().command_buffers(&cmds).signal_semaphores(&signal);
            // Reuse of the single CPU upload must wait for its transfer. Direct
            // draws stay entirely queue-ordered and never wait the device idle.
            let fence = if direct.is_none() { self.acquired } else { vk::Fence::null() };
            g.device.queue_submit(g.queue, &[submit], fence).map_err(err)?;
            if direct.is_none() {
                g.device.wait_for_fences(&[self.acquired], true, 1_000_000_000).map_err(err)?;
                g.device.reset_fences(&[self.acquired]).map_err(err)?;
            }
            self.submit(i, times)?;
        }
        Ok(())
    }
}

impl Drop for Presenter<'_> {
    fn drop(&mut self) {
        let g = self.g;
        unsafe {
            let _ = g.device.device_wait_idle();
            for &view in &self.storage {
                g.device.destroy_image_view(view, None);
            }
            for sem in &self.ready {
                g.device.destroy_semaphore(*sem, None);
            }
            if !self.commands.is_empty() {
                g.device.free_command_buffers(g.cmd_pool, &self.commands);
            }
            g.device.destroy_fence(self.acquired, None);
            if let Some(ref b) = self.upload {
                g.destroy_buffer(b);
            }
            if let Some(ref image) = self.source {
                g.destroy_image(image);
            }
            g.swapchain_fn.destroy_swapchain(self.chain, None);
            g.surface_fn.destroy_surface(self.surface, None);
        }
    }
}
