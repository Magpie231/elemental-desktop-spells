//! Present the assembly renderer's linear scRGB buffer on capable compositors.
//! The mapped upload is reused only after the previous blit has completed.
use crate::gpu::{Buffer, Gpu, Image};
use ash::vk;
use std::ffi::c_void;
pub struct Hdr<'a> {
    g: &'a Gpu,
    surface: vk::SurfaceKHR,
    chain: vk::SwapchainKHR,
    extent: vk::Extent2D,
    images: Vec<vk::Image>,
    upload: Option<Buffer>,
    source: Option<Image>,
    fence: vk::Fence,
}
const FORMAT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;
fn err(e: vk::Result) -> String {
    format!("scRGB: {e}")
}
impl<'a> Hdr<'a> {
    pub fn open(g: &'a Gpu, display: *mut c_void, window: *mut c_void, w: u32, h: u32) -> Result<Self, String> {
        let mut view = Self {
            g,
            surface: g.wl_surface(display, window)?,
            chain: vk::SwapchainKHR::null(),
            extent: vk::Extent2D { width: w, height: h },
            images: vec![],
            upload: None,
            source: None,
            fence: vk::Fence::null(),
        };
        unsafe {
            let formats = g.surface_fn.get_physical_device_surface_formats(g.pdev, view.surface).map_err(err)?;
            let caps = g.surface_fn.get_physical_device_surface_capabilities(g.pdev, view.surface).map_err(err)?;
            let space = vk::ColorSpaceKHR::EXTENDED_SRGB_LINEAR_EXT;
            let usage = vk::ImageUsageFlags::TRANSFER_DST;
            let alpha = vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED;
            let features = g.instance.get_physical_device_format_properties(g.pdev, FORMAT).optimal_tiling_features;
            if !formats.iter().any(|f| f.format == FORMAT && f.color_space == space)
                || !caps.supported_usage_flags.contains(usage)
                || !caps.supported_composite_alpha.contains(alpha)
                || !features.contains(vk::FormatFeatureFlags::BLIT_SRC | vk::FormatFeatureFlags::BLIT_DST | vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR)
                || !g.surface_fn.get_physical_device_surface_support(g.pdev, g.qfi, view.surface).map_err(err)?
            {
                return Err("premultiplied scRGB blit unavailable".into());
            }
            if caps.current_extent.width != u32::MAX {
                view.extent = caps.current_extent;
            }
            let mut count = caps.min_image_count.max(3);
            if caps.max_image_count != 0 {
                count = count.min(caps.max_image_count);
            }
            let ci = vk::SwapchainCreateInfoKHR::default()
                .surface(view.surface)
                .min_image_count(count)
                .image_format(FORMAT)
                .image_color_space(space)
                .image_extent(view.extent)
                .image_array_layers(1)
                .image_usage(usage)
                .pre_transform(caps.current_transform)
                .composite_alpha(alpha)
                .present_mode(vk::PresentModeKHR::FIFO)
                .clipped(true);
            view.chain = g.swapchain_fn.create_swapchain(&ci, None).map_err(err)?;
            view.images = g.swapchain_fn.get_swapchain_images(view.chain).map_err(err)?;
            view.upload = Some(g.buffer(1280 * 720 * 8, vk::BufferUsageFlags::TRANSFER_SRC, true)?);
            view.source = Some(g.image(1280, 720, FORMAT, usage | vk::ImageUsageFlags::TRANSFER_SRC | vk::ImageUsageFlags::SAMPLED, 1)?);
            view.fence = g.device.create_fence(&vk::FenceCreateInfo::default(), None).map_err(err)?;
        }
        Ok(view)
    }
    pub fn present(&self, draw: impl FnOnce(*mut u16) -> bool) -> Result<(), String> {
        let g = self.g;
        let upload = self.upload.as_ref().unwrap();
        let src = self.source.as_ref().unwrap().image;
        if !draw(upload.ptr.cast()) {
            return Err("FP16 conversion failed".into());
        }
        unsafe {
            let (i, _) = g
                .swapchain_fn
                .acquire_next_image(self.chain, 1_000_000_000, vk::Semaphore::null(), self.fence)
                .map_err(err)?;
            g.device.wait_for_fences(&[self.fence], true, 1_000_000_000).map_err(err)?;
            g.device.reset_fences(&[self.fence]).map_err(err)?;
            let dst = self.images[i as usize];
            let layer = vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1);
            let transfer = vk::ImageLayout::TRANSFER_DST_OPTIMAL;
            let read = vk::ImageLayout::TRANSFER_SRC_OPTIMAL;
            g.one_shot(|cmd| {
                g.transition(cmd, src, 1, vk::ImageLayout::UNDEFINED, transfer);
                let copy = vk::BufferImageCopy::default().image_subresource(layer).image_extent(vk::Extent3D {
                    width: 1280,
                    height: 720,
                    depth: 1,
                });
                g.device.cmd_copy_buffer_to_image(cmd, upload.buffer, src, transfer, &[copy]);
                g.transition(cmd, src, 1, transfer, read);
                g.transition(cmd, dst, 1, vk::ImageLayout::UNDEFINED, transfer);
                let offsets = |x, y| [vk::Offset3D::default(), vk::Offset3D { x, y, z: 1 }];
                let blit = vk::ImageBlit::default()
                    .src_subresource(layer)
                    .dst_subresource(layer)
                    .src_offsets(offsets(1280, 720))
                    .dst_offsets(offsets(self.extent.width as i32, self.extent.height as i32));
                g.device.cmd_blit_image(cmd, src, read, dst, transfer, &[blit], vk::Filter::LINEAR);
                g.transition(cmd, dst, 1, transfer, vk::ImageLayout::PRESENT_SRC_KHR);
            })?;
            g.swapchain_fn
                .queue_present(g.queue, &vk::PresentInfoKHR::default().swapchains(&[self.chain]).image_indices(&[i]))
                .map_err(err)?;
        }
        Ok(())
    }
}
impl Drop for Hdr<'_> {
    fn drop(&mut self) {
        let g = self.g;
        unsafe {
            let _ = g.device.device_wait_idle();
            g.device.destroy_fence(self.fence, None);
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
