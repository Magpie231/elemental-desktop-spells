//! Vulkan device and the small set of helpers the renderer is built from.
//! Descriptors are pushed (VK_KHR_push_descriptor), so there are no
//! descriptor pools or sets to manage.

use std::ffi::{c_void, CStr};

use ash::{khr, vk};

include!(concat!(env!("OUT_DIR"), "/shaders.rs"));

pub type Res<T> = Result<T, String>;

pub fn vk_err(what: &str) -> impl Fn(vk::Result) -> String + '_ {
    move |e| format!("{what}: {e}")
}

pub struct Image {
    pub image: vk::Image,
    pub view: vk::ImageView,
    pub mem: vk::DeviceMemory,
    pub format: vk::Format,
    pub w: u32,
    pub h: u32,
    pub mips: u32,
}

pub struct Buffer {
    pub buffer: vk::Buffer,
    pub mem: vk::DeviceMemory,
    pub size: u64,
    /// Mapped pointer for host-visible buffers, null otherwise.
    pub ptr: *mut u8,
}

impl Buffer {
    pub fn write<T: bytemuck::Pod>(&self, offset: usize, data: &[T]) {
        let bytes: &[u8] = bytemuck::cast_slice(data);
        assert!(!self.ptr.is_null() && offset + bytes.len() <= self.size as usize);
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.ptr.add(offset), bytes.len()) };
    }

    pub fn read<T: bytemuck::Pod + Default + Copy>(&self) -> T {
        let mut v = T::default();
        unsafe { std::ptr::copy_nonoverlapping(self.ptr, bytemuck::bytes_of_mut(&mut v).as_mut_ptr(), std::mem::size_of::<T>()) };
        v
    }
}

pub struct Pipe {
    pub pipeline: vk::Pipeline,
    pub layout: vk::PipelineLayout,
    pub dsl: vk::DescriptorSetLayout,
    pub bind_point: vk::PipelineBindPoint,
    pub stages: vk::ShaderStageFlags,
}

/// One descriptor to push.
pub enum Bind<'a> {
    /// Combined image sampler; the image is in `layout`.
    Tex(&'a Image, vk::Sampler, vk::ImageLayout),
    Storage(&'a Image),
    Ubo(&'a Buffer),
    Ssbo(&'a Buffer),
}

pub struct Gpu {
    pub entry: ash::Entry,
    pub instance: ash::Instance,
    pub pdev: vk::PhysicalDevice,
    pub device: ash::Device,
    pub queue: vk::Queue,
    pub qfi: u32,
    pub surface_fn: khr::surface::Instance,
    pub wl_surface_fn: khr::wayland_surface::Instance,
    pub swapchain_fn: khr::swapchain::Device,
    pub push_fn: khr::push_descriptor::Device,
    pub mem: vk::PhysicalDeviceMemoryProperties,
    pub timestamp_period_ns: f32,
    pub cmd_pool: vk::CommandPool,
    pub colorspace_ext: bool,
    pub device_name: String,
    /// Linear, clamp to edge, trilinear.
    pub linear: vk::Sampler,
    /// Linear, clamp to transparent border: reads outside the grid are zero.
    pub linear_border: vk::Sampler,
    pub nearest: vk::Sampler,
    /// Linear filtering, repeating: tileable maps (heat-haze normal).
    pub linear_repeat: vk::Sampler,
}

impl Gpu {
    pub fn new() -> Res<Gpu> {
        let entry = unsafe { ash::Entry::load() }.map_err(|e| format!("Vulkan loader: {e}"))?;
        let available = unsafe { entry.enumerate_instance_extension_properties(None) }.map_err(vk_err("instance extensions"))?;
        let has = |name: &CStr| available.iter().any(|e| e.extension_name_as_c_str() == Ok(name));
        let mut exts = vec![khr::surface::NAME.as_ptr(), khr::wayland_surface::NAME.as_ptr()];
        let colorspace_ext = has(ash::ext::swapchain_colorspace::NAME);
        if colorspace_ext {
            exts.push(ash::ext::swapchain_colorspace::NAME.as_ptr());
        }
        let app = vk::ApplicationInfo::default().application_name(c"spell-overlay").api_version(vk::API_VERSION_1_3);
        let instance = unsafe { entry.create_instance(&vk::InstanceCreateInfo::default().application_info(&app).enabled_extension_names(&exts), None) }
            .map_err(vk_err("create instance"))?;
        let surface_fn = khr::surface::Instance::new(&entry, &instance);
        let wl_surface_fn = khr::wayland_surface::Instance::new(&entry, &instance);

        // Prefer the discrete GPU; any device with a graphics+compute queue will do.
        let pdevs = unsafe { instance.enumerate_physical_devices() }.map_err(vk_err("enumerate devices"))?;
        let mut best: Option<(vk::PhysicalDevice, u32, i32)> = None;
        for pd in pdevs {
            let props = unsafe { instance.get_physical_device_properties(pd) };
            if props.api_version < vk::API_VERSION_1_3 {
                continue;
            }
            let queues = unsafe { instance.get_physical_device_queue_family_properties(pd) };
            let Some(qfi) = queues.iter().position(|q| q.queue_flags.contains(vk::QueueFlags::GRAPHICS | vk::QueueFlags::COMPUTE)) else { continue };
            let score = match props.device_type {
                vk::PhysicalDeviceType::DISCRETE_GPU => 3,
                vk::PhysicalDeviceType::INTEGRATED_GPU => 2,
                vk::PhysicalDeviceType::CPU => 0,
                _ => 1,
            };
            if best.is_none_or(|b| score > b.2) {
                best = Some((pd, qfi as u32, score));
            }
        }
        let (pdev, qfi, _) = best.ok_or("no Vulkan 1.3 device with a graphics+compute queue")?;
        let props = unsafe { instance.get_physical_device_properties(pdev) };
        let device_name = props.device_name_as_c_str().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();

        let feats = unsafe { instance.get_physical_device_features(pdev) };
        if feats.texture_compression_bc == 0 {
            return Err(format!("{device_name}: no BC texture compression; the KTX2 assets cannot be used"));
        }
        let dev_exts = [khr::swapchain::NAME.as_ptr(), khr::push_descriptor::NAME.as_ptr()];
        let mut v13 = vk::PhysicalDeviceVulkan13Features::default().dynamic_rendering(true).synchronization2(true);
        let enabled = vk::PhysicalDeviceFeatures::default().texture_compression_bc(true);
        let qci = [vk::DeviceQueueCreateInfo::default().queue_family_index(qfi).queue_priorities(&[1.0])];
        let dci = vk::DeviceCreateInfo::default().queue_create_infos(&qci).enabled_extension_names(&dev_exts).enabled_features(&enabled).push_next(&mut v13);
        let device = unsafe { instance.create_device(pdev, &dci, None) }.map_err(vk_err("create device"))?;
        let queue = unsafe { device.get_device_queue(qfi, 0) };
        let swapchain_fn = khr::swapchain::Device::new(&instance, &device);
        let push_fn = khr::push_descriptor::Device::new(&instance, &device);
        let mem = unsafe { instance.get_physical_device_memory_properties(pdev) };
        let cmd_pool = unsafe {
            device.create_command_pool(
                &vk::CommandPoolCreateInfo::default().queue_family_index(qfi).flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                None,
            )
        }
        .map_err(vk_err("command pool"))?;

        let sampler = |filter: vk::Filter, mode: vk::SamplerAddressMode| -> Res<vk::Sampler> {
            let ci = vk::SamplerCreateInfo::default()
                .mag_filter(filter)
                .min_filter(filter)
                .mipmap_mode(if filter == vk::Filter::LINEAR { vk::SamplerMipmapMode::LINEAR } else { vk::SamplerMipmapMode::NEAREST })
                .address_mode_u(mode)
                .address_mode_v(mode)
                .address_mode_w(mode)
                .border_color(vk::BorderColor::FLOAT_TRANSPARENT_BLACK)
                .max_lod(vk::LOD_CLAMP_NONE);
            unsafe { device.create_sampler(&ci, None) }.map_err(vk_err("sampler"))
        };
        Ok(Gpu {
            linear: sampler(vk::Filter::LINEAR, vk::SamplerAddressMode::CLAMP_TO_EDGE)?,
            linear_border: sampler(vk::Filter::LINEAR, vk::SamplerAddressMode::CLAMP_TO_BORDER)?,
            nearest: sampler(vk::Filter::NEAREST, vk::SamplerAddressMode::REPEAT)?,
            linear_repeat: sampler(vk::Filter::LINEAR, vk::SamplerAddressMode::REPEAT)?,
            entry,
            instance,
            pdev,
            device,
            queue,
            qfi,
            surface_fn,
            wl_surface_fn,
            swapchain_fn,
            push_fn,
            mem,
            timestamp_period_ns: props.limits.timestamp_period,
            cmd_pool,
            colorspace_ext,
            device_name,
        })
    }

    fn memory_type(&self, bits: u32, flags: vk::MemoryPropertyFlags) -> Res<u32> {
        (0..self.mem.memory_type_count)
            .find(|&i| bits & (1 << i) != 0 && self.mem.memory_types[i as usize].property_flags.contains(flags))
            .ok_or_else(|| "no suitable memory type".to_string())
    }

    pub fn image(&self, w: u32, h: u32, format: vk::Format, usage: vk::ImageUsageFlags, mips: u32) -> Res<Image> {
        let ci = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(format)
            .extent(vk::Extent3D { width: w, height: h, depth: 1 })
            .mip_levels(mips)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .usage(usage);
        unsafe {
            let image = self.device.create_image(&ci, None).map_err(vk_err("create image"))?;
            let req = self.device.get_image_memory_requirements(image);
            let ty = self.memory_type(req.memory_type_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
            let mem = self
                .device
                .allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(req.size).memory_type_index(ty), None)
                .map_err(vk_err("allocate image memory"))?;
            self.device.bind_image_memory(image, mem, 0).map_err(vk_err("bind image memory"))?;
            let range = vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(mips).layer_count(1);
            let view = self
                .device
                .create_image_view(&vk::ImageViewCreateInfo::default().image(image).view_type(vk::ImageViewType::TYPE_2D).format(format).subresource_range(range), None)
                .map_err(vk_err("image view"))?;
            Ok(Image { image, view, mem, format, w, h, mips })
        }
    }

    pub fn destroy_image(&self, i: &Image) {
        unsafe {
            self.device.destroy_image_view(i.view, None);
            self.device.destroy_image(i.image, None);
            self.device.free_memory(i.mem, None);
        }
    }

    pub fn buffer(&self, size: u64, usage: vk::BufferUsageFlags, host: bool) -> Res<Buffer> {
        unsafe {
            let buffer = self.device.create_buffer(&vk::BufferCreateInfo::default().size(size).usage(usage), None).map_err(vk_err("create buffer"))?;
            let req = self.device.get_buffer_memory_requirements(buffer);
            let flags = if host { vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT } else { vk::MemoryPropertyFlags::DEVICE_LOCAL };
            let ty = self.memory_type(req.memory_type_bits, flags)?;
            let mem = self
                .device
                .allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(req.size).memory_type_index(ty), None)
                .map_err(vk_err("allocate buffer memory"))?;
            self.device.bind_buffer_memory(buffer, mem, 0).map_err(vk_err("bind buffer memory"))?;
            let ptr = if host { self.device.map_memory(mem, 0, size, vk::MemoryMapFlags::empty()).map_err(vk_err("map"))? as *mut u8 } else { std::ptr::null_mut() };
            if host {
                std::ptr::write_bytes(ptr, 0, size as usize);
            }
            Ok(Buffer { buffer, mem, size, ptr })
        }
    }

    pub fn destroy_buffer(&self, b: &Buffer) {
        unsafe {
            self.device.destroy_buffer(b.buffer, None);
            self.device.free_memory(b.mem, None);
        }
    }

    /// Record, submit and wait for a short command buffer (uploads, clears).
    pub fn one_shot(&self, f: impl FnOnce(vk::CommandBuffer)) -> Res<()> {
        unsafe {
            let cmd = self
                .device
                .allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(self.cmd_pool).command_buffer_count(1))
                .map_err(vk_err("allocate command buffer"))?[0];
            self.device
                .begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT))
                .map_err(vk_err("begin"))?;
            f(cmd);
            self.device.end_command_buffer(cmd).map_err(vk_err("end"))?;
            let cmds = [cmd];
            self.device.queue_submit(self.queue, &[vk::SubmitInfo::default().command_buffers(&cmds)], vk::Fence::null()).map_err(vk_err("submit"))?;
            self.device.queue_wait_idle(self.queue).map_err(vk_err("wait idle"))?;
            self.device.free_command_buffers(self.cmd_pool, &cmds);
        }
        Ok(())
    }

    /// Whole-image layout transition.
    pub fn transition(&self, cmd: vk::CommandBuffer, image: vk::Image, mips: u32, from: vk::ImageLayout, to: vk::ImageLayout) {
        let range = vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(mips).layer_count(1);
        let b = [vk::ImageMemoryBarrier2::default()
            .src_stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)
            .src_access_mask(vk::AccessFlags2::MEMORY_READ | vk::AccessFlags2::MEMORY_WRITE)
            .dst_stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)
            .dst_access_mask(vk::AccessFlags2::MEMORY_READ | vk::AccessFlags2::MEMORY_WRITE)
            .old_layout(from)
            .new_layout(to)
            .image(image)
            .subresource_range(range)];
        unsafe { self.device.cmd_pipeline_barrier2(cmd, &vk::DependencyInfo::default().image_memory_barriers(&b)) };
    }

    /// Make everything written so far visible to what follows.
    pub fn barrier(&self, cmd: vk::CommandBuffer) {
        let b = [vk::MemoryBarrier2::default()
            .src_stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)
            .src_access_mask(vk::AccessFlags2::MEMORY_WRITE)
            .dst_stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)
            .dst_access_mask(vk::AccessFlags2::MEMORY_READ | vk::AccessFlags2::MEMORY_WRITE)];
        unsafe { self.device.cmd_pipeline_barrier2(cmd, &vk::DependencyInfo::default().memory_barriers(&b)) };
    }

    fn shader(&self, name: &str) -> Res<vk::ShaderModule> {
        let bytes = SHADERS.iter().find(|(n, _)| *n == name).map(|(_, b)| *b).ok_or_else(|| format!("shader {name} is not built in"))?;
        let words: Vec<u32> = bytes.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        unsafe { self.device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&words), None) }.map_err(vk_err(name))
    }

    fn layout(&self, bindings: &[(u32, vk::DescriptorType)], stages: vk::ShaderStageFlags, push_size: u32) -> Res<(vk::DescriptorSetLayout, vk::PipelineLayout)> {
        let b: Vec<_> = bindings
            .iter()
            .map(|&(binding, ty)| vk::DescriptorSetLayoutBinding::default().binding(binding).descriptor_type(ty).descriptor_count(1).stage_flags(stages))
            .collect();
        unsafe {
            let dsl = self
                .device
                .create_descriptor_set_layout(&vk::DescriptorSetLayoutCreateInfo::default().flags(vk::DescriptorSetLayoutCreateFlags::PUSH_DESCRIPTOR_KHR).bindings(&b), None)
                .map_err(vk_err("descriptor set layout"))?;
            let dsls = [dsl];
            let ranges = [vk::PushConstantRange::default().stage_flags(stages).size(push_size)];
            let mut ci = vk::PipelineLayoutCreateInfo::default().set_layouts(&dsls);
            if push_size > 0 {
                ci = ci.push_constant_ranges(&ranges);
            }
            let layout = self.device.create_pipeline_layout(&ci, None).map_err(vk_err("pipeline layout"))?;
            Ok((dsl, layout))
        }
    }

    pub fn compute_pipe(&self, shader: &str, bindings: &[(u32, vk::DescriptorType)], push_size: u32) -> Res<Pipe> {
        let stages = vk::ShaderStageFlags::COMPUTE;
        let (dsl, layout) = self.layout(bindings, stages, push_size)?;
        let module = self.shader(shader)?;
        let stage = vk::PipelineShaderStageCreateInfo::default().stage(stages).module(module).name(c"main");
        let ci = [vk::ComputePipelineCreateInfo::default().stage(stage).layout(layout)];
        let pipeline = unsafe { self.device.create_compute_pipelines(vk::PipelineCache::null(), &ci, None) }.map_err(|(_, e)| format!("{shader}: {e}"))?[0];
        unsafe { self.device.destroy_shader_module(module, None) };
        Ok(Pipe { pipeline, layout, dsl, bind_point: vk::PipelineBindPoint::COMPUTE, stages })
    }

    /// A graphics pipeline with no vertex input (geometry comes from
    /// `gl_VertexIndex`), one colour target and optional premultiplied blending.
    pub fn graphics_pipe(&self, vs: &str, fs: &str, bindings: &[(u32, vk::DescriptorType)], push_size: u32, format: vk::Format, blend: bool) -> Res<Pipe> {
        let stages = vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT;
        let (dsl, layout) = self.layout(bindings, stages, push_size)?;
        let (vm, fm) = (self.shader(vs)?, self.shader(fs)?);
        let st = [
            vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::VERTEX).module(vm).name(c"main"),
            vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::FRAGMENT).module(fm).name(c"main"),
        ];
        let vi = vk::PipelineVertexInputStateCreateInfo::default();
        let ia = vk::PipelineInputAssemblyStateCreateInfo::default().topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let vp = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
        let rs = vk::PipelineRasterizationStateCreateInfo::default().polygon_mode(vk::PolygonMode::FILL).cull_mode(vk::CullModeFlags::NONE).line_width(1.0);
        let ms = vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let att = [vk::PipelineColorBlendAttachmentState::default()
            .blend_enable(blend)
            .src_color_blend_factor(vk::BlendFactor::ONE)
            .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .color_blend_op(vk::BlendOp::ADD)
            .src_alpha_blend_factor(vk::BlendFactor::ONE)
            .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .alpha_blend_op(vk::BlendOp::ADD)
            .color_write_mask(vk::ColorComponentFlags::RGBA)];
        let cb = vk::PipelineColorBlendStateCreateInfo::default().attachments(&att);
        let dynamic = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let ds = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic);
        let formats = [format];
        let mut rendering = vk::PipelineRenderingCreateInfo::default().color_attachment_formats(&formats);
        let ci = [vk::GraphicsPipelineCreateInfo::default()
            .stages(&st)
            .vertex_input_state(&vi)
            .input_assembly_state(&ia)
            .viewport_state(&vp)
            .rasterization_state(&rs)
            .multisample_state(&ms)
            .color_blend_state(&cb)
            .dynamic_state(&ds)
            .layout(layout)
            .push_next(&mut rendering)];
        let pipeline = unsafe { self.device.create_graphics_pipelines(vk::PipelineCache::null(), &ci, None) }.map_err(|(_, e)| format!("{vs}+{fs}: {e}"))?[0];
        unsafe {
            self.device.destroy_shader_module(vm, None);
            self.device.destroy_shader_module(fm, None);
        }
        Ok(Pipe { pipeline, layout, dsl, bind_point: vk::PipelineBindPoint::GRAPHICS, stages })
    }

    pub fn destroy_pipe(&self, p: &Pipe) {
        unsafe {
            self.device.destroy_pipeline(p.pipeline, None);
            self.device.destroy_pipeline_layout(p.layout, None);
            self.device.destroy_descriptor_set_layout(p.dsl, None);
        }
    }

    /// Bind a pipeline, push its descriptors and its push constants.
    pub fn bind<T: bytemuck::Pod>(&self, cmd: vk::CommandBuffer, pipe: &Pipe, binds: &[(u32, Bind)], push: &T) {
        let mut images = Vec::with_capacity(binds.len());
        let mut buffers = Vec::with_capacity(binds.len());
        for (_, b) in binds {
            match b {
                Bind::Tex(i, sampler, layout) => images.push(vk::DescriptorImageInfo::default().image_view(i.view).sampler(*sampler).image_layout(*layout)),
                Bind::Storage(i) => images.push(vk::DescriptorImageInfo::default().image_view(i.view).image_layout(vk::ImageLayout::GENERAL)),
                Bind::Ubo(b) | Bind::Ssbo(b) => buffers.push(vk::DescriptorBufferInfo::default().buffer(b.buffer).range(vk::WHOLE_SIZE)),
            }
        }
        let (mut ii, mut bi) = (0, 0);
        let writes: Vec<vk::WriteDescriptorSet> = binds
            .iter()
            .map(|(binding, b)| {
                let w = vk::WriteDescriptorSet::default().dst_binding(*binding);
                match b {
                    Bind::Tex(..) => {
                        ii += 1;
                        w.descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER).image_info(std::slice::from_ref(&images[ii - 1]))
                    }
                    Bind::Storage(_) => {
                        ii += 1;
                        w.descriptor_type(vk::DescriptorType::STORAGE_IMAGE).image_info(std::slice::from_ref(&images[ii - 1]))
                    }
                    Bind::Ubo(_) => {
                        bi += 1;
                        w.descriptor_type(vk::DescriptorType::UNIFORM_BUFFER).buffer_info(std::slice::from_ref(&buffers[bi - 1]))
                    }
                    Bind::Ssbo(_) => {
                        bi += 1;
                        w.descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(std::slice::from_ref(&buffers[bi - 1]))
                    }
                }
            })
            .collect();
        unsafe {
            self.device.cmd_bind_pipeline(cmd, pipe.bind_point, pipe.pipeline);
            if !writes.is_empty() {
                self.push_fn.cmd_push_descriptor_set(cmd, pipe.bind_point, pipe.layout, 0, &writes);
            }
            let bytes = bytemuck::bytes_of(push);
            if !bytes.is_empty() {
                self.device.cmd_push_constants(cmd, pipe.layout, pipe.stages, 0, bytes);
            }
        }
    }

    /// Dispatch a compute pass over a `w` x `h` grid with 16x16 groups.
    pub fn dispatch<T: bytemuck::Pod>(&self, cmd: vk::CommandBuffer, pipe: &Pipe, binds: &[(u32, Bind)], push: &T, w: u32, h: u32) {
        self.bind(cmd, pipe, binds, push);
        unsafe { self.device.cmd_dispatch(cmd, w.div_ceil(16), h.div_ceil(16), 1) };
    }

    pub fn wl_surface(&self, display: *mut c_void, surface: *mut c_void) -> Res<vk::SurfaceKHR> {
        let ci = vk::WaylandSurfaceCreateInfoKHR::default().display(display as *mut _).surface(surface as *mut _);
        unsafe { self.wl_surface_fn.create_wayland_surface(&ci, None) }.map_err(vk_err("create wayland surface"))
    }
}
