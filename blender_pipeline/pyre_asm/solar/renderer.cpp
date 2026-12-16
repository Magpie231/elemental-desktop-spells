// GPU fine flow, volumetric lighting and particles for the shared assembly renderer.
// No background worker owns the device. The Rust Wayland host can lend its queue.
#include "solar.hpp"
#include "bins.hpp"
#include "../pyre.hpp"
#include <algorithm>
#include <bit>
#include <array>
#include <cmath>
#include <cstring>
#include <cstdio>
#include <cstdlib>
#include <dlfcn.h>
#include <stdexcept>
#include <string>
#include <type_traits>
#include <omp.h>
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan_core.h>
#include "solar_spv.hpp"

namespace {
constexpr unsigned levels = 6, particleCount = 131072, waveSide = 512, volumeSize = 128;
constexpr unsigned sourceCapacity = 8u << 20;
constexpr unsigned initialUpload = 128u << 10;
constexpr VkFormat format = VK_FORMAT_R16G16B16A16_SFLOAT;
constexpr auto sampleType = VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER;
constexpr auto storeType = VK_DESCRIPTOR_TYPE_STORAGE_IMAGE;
constexpr auto ssboType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER;
constexpr VkShaderStageFlags stages =
    VK_SHADER_STAGE_COMPUTE_BIT | VK_SHADER_STAGE_VERTEX_BIT | VK_SHADER_STAGE_FRAGMENT_BIT;
constexpr VkImageSubresourceRange range{VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1};
struct Texture {
    VkImage image{};
    VkImageView view{};
    VkDeviceMemory mem{};
    unsigned x{}, y{}, z{};
};
struct Buffer {
    VkBuffer buffer{};
    VkDeviceMemory mem{};
    void* mapped{};
    VkDeviceSize capacity{}, allocation{};
};
struct Batch {
    VkCommandBuffer cmd{};
    VkFence done{};
    VkQueryPool queries{};
    VkDescriptorSet native{};
    unsigned marks = 0;
    bool rendering = false;
    unsigned mode = 0, tick = 0;
};
void check(VkResult r, const char* op) {
    if (r != VK_SUCCESS)
        throw std::runtime_error(std::string(op) + " (Vulkan " + std::to_string(int(r)) + ")");
}
unsigned groups(unsigned n, unsigned local) {
    return (n + local - 1) / local;
}
bool enabled(const char* env) {
    auto p = std::getenv(env);
    return p && !std::strcmp(p, "1");
}
} // namespace

struct Solar::Impl {
    void* loader{};
#define VK(f) PFN_##f f{};
#include "vk.inc"
#undef VK
    VkInstance instance{};
    VkPhysicalDevice physical{};
    VkDevice device{};
    VkQueue queue{};
    uint32_t family{};
    VkPhysicalDeviceProperties properties{};
    VkPhysicalDeviceMemoryProperties memory{};
    VkCommandPool pool{};
    VkDescriptorPool descriptors{};
    VkDescriptorSetLayout setLayout{};
    VkPipelineLayout layout{};
    enum class Pass { Scene, Gas, Shore };
    VkDescriptorSet passes[2]{}, blurSets[levels]{}, stageSets[2]{}, gasSets[2]{};
    VkPipeline noise{}, flow{}, motes{}, extrude{}, scatter{}, shade[5]{}, sprites{}, blur{}, resolve{},
        stage{}, terrain{}, wake{}, ripples{}, ink{}, nebula{}, opal{};
    VkSampler linear{}, repeat{};
    Texture grid, dye[2], volume, scene, glow[levels], output;
    Texture medium[2], lighting, spirits, lake[2];
    // Velocity lives on a coarser, isotropic grid than the optical samples.
    Texture air, drift, gasPressure[2];
    VkPipeline gasAdvance{}, gasDiverge{}, gasRelax{}, gasProject{};
    void projectGas(VkCommandBuffer cmd);
    // Additional compute stages for the optional device-resident coarse grid.
    bool resident = false;
    Texture velocity, curlMap, pressure[2], divergence;
    VkPipeline advect{}, diverge{}, relax{}, inject{};
    Buffer sources;
    Bins bins;
    void solve(VkCommandBuffer c);
    void pack(const Cell* cells, Buffer& buffer, unsigned w, unsigned h);
    bool apparitions = true;
    unsigned rays = 0;
    bool volumeFresh = true;
    Buffer upload[3], particles, host, ridges;
    VkDeviceSize localBytes{}, mappedBytes{};
    size_t maxUpload = 0;
    Batch ticks[3], frames[2];
    unsigned width{}, height{}, gridW{}, gridH{}, tickIndex{}, frameIndex{}, ping{};
    bool fresh = true, wide = __builtin_cpu_supports("avx512f") && !enabled("SPELL_AVX2");
    Cue cue{}, previous{};
    FILE* times{};
    ~Impl();
    void open(unsigned g, unsigned w, SolarDevice shared, const Cell* curl);
    void openDevice(SolarDevice shared);
    void initPipelines();
    void initBindings();
    void makeSet(VkDescriptorSet& set, unsigned side, int level, Pass pass = Pass::Scene);
    void image(Texture& tex, unsigned x, unsigned y, unsigned z = 1, VkFormat fmt = format);
    void buffer(Buffer& b, VkDeviceSize n, VkBufferUsageFlags usage, bool cpu);
    void bindBuffer(VkDescriptorSet set, unsigned index, Buffer& b);
    void reserveReadback(VkDeviceSize n);
    void destroy(Texture& tex);
    void destroy(Buffer& b);
    VkDeviceMemory allocate(VkMemoryRequirements r, bool cpu, bool bar = false);
    VkShaderModule module(const uint32_t* words, size_t bytes);
    template <size_t n>
    void compute(VkPipeline& pipeline, const uint32_t (&words)[n]);
    VkPipeline drops{};
    template <size_t n>
    void graphics(VkPipeline& pipe, const uint32_t (&fragment)[n], bool wet);
    void setup(Batch& b);
    void start(Batch& b, bool rendering);
    void submit(Batch& b, bool wait, VkSemaphore signal = {});
    void wait(Batch& b);
    void mark(Batch& b);
    void report(Batch& b);
    void destroy(Batch& b);
    void sync(VkCommandBuffer cmd, VkPipelineStageFlags src, VkAccessFlags writes, VkPipelineStageFlags dst,
              VkAccessFlags reads);
    void transition(VkCommandBuffer cmd, Texture& t, VkImageLayout from, VkImageLayout to);
    void dispatch(VkCommandBuffer cmd, VkPipeline pipe, VkDescriptorSet set, unsigned x, unsigned y,
                  unsigned z = 1);
    void simulate(const Cell* cells, const Cue& data);
    void draw(int kind, float peak, float white, float subframe = 0, Scanout target = {},
              bool opaque = false);
};
void Solar::Impl::openDevice(SolarDevice shared) {
    loader = dlopen("libvulkan.so.1", RTLD_LOCAL | RTLD_NOW);
    if (!loader)
        throw std::runtime_error("Vulkan loader unavailable");
#define VK(f)                                                                                                \
    f = reinterpret_cast<PFN_##f>(dlsym(loader, #f));                                                        \
    if (!f)                                                                                                  \
        throw std::runtime_error(#f " unavailable");
#include "vk.inc"
#undef VK
    if (shared.logical) {
        physical = static_cast<VkPhysicalDevice>(shared.physical);
        device = static_cast<VkDevice>(shared.logical);
        family = shared.family;
    } else {
        VkApplicationInfo app{VK_STRUCTURE_TYPE_APPLICATION_INFO};
        app.pApplicationName = "Elemental Desktop Spells";
        app.apiVersion = VK_API_VERSION_1_3;
        VkInstanceCreateInfo ci{VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO};
        ci.pApplicationInfo = &app;
        ci.enabledExtensionCount = shared.extensionCount;
        ci.ppEnabledExtensionNames = shared.extensions;
        check(vkCreateInstance(&ci, nullptr, &instance), "create instance");
        uint32_t count = 0;
        check(vkEnumeratePhysicalDevices(instance, &count, nullptr), "find devices");
        std::vector<VkPhysicalDevice> devices(count);
        check(vkEnumeratePhysicalDevices(instance, &count, devices.data()), "enumerate devices");
        for (auto candidate : devices) {
            VkPhysicalDeviceProperties props;
            vkGetPhysicalDeviceProperties(candidate, &props);
            if (props.apiVersion < VK_API_VERSION_1_3 ||
                props.deviceType != VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU)
                continue;
            VkPhysicalDeviceVulkan13Features features{VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES};
            VkPhysicalDeviceFeatures2 root{VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2};
            root.pNext = &features;
            vkGetPhysicalDeviceFeatures2(candidate, &root);
            if (!features.dynamicRendering)
                continue;
            uint32_t size = 0;
            vkGetPhysicalDeviceQueueFamilyProperties(candidate, &size, nullptr);
            std::vector<VkQueueFamilyProperties> families(size);
            vkGetPhysicalDeviceQueueFamilyProperties(candidate, &size, families.data());
            constexpr auto flags = VK_QUEUE_GRAPHICS_BIT | VK_QUEUE_COMPUTE_BIT;
            for (uint32_t i = 0; i < size; i++) {
                if ((families[i].queueFlags & flags) == flags) {
                    physical = candidate;
                    family = i;
                    break;
                }
            }
            if (physical)
                break;
        }
        if (!physical)
            throw std::runtime_error("need a discrete Vulkan 1.3 device with dynamic rendering");
        float priority = 1.f;
        VkDeviceQueueCreateInfo q{VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO};
        q.queueFamilyIndex = family;
        q.queueCount = 1;
        q.pQueuePriorities = &priority;
        VkPhysicalDeviceVulkan13Features features{VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES};
        features.dynamicRendering = VK_TRUE;
        VkDeviceCreateInfo dc{VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO};
        dc.pNext = &features;
        dc.queueCreateInfoCount = 1;
        dc.pQueueCreateInfos = &q;
        const char* swapchain = VK_KHR_SWAPCHAIN_EXTENSION_NAME;
        if (shared.extensionCount) {
            dc.enabledExtensionCount = 1;
            dc.ppEnabledExtensionNames = &swapchain;
        }
        check(vkCreateDevice(physical, &dc, nullptr, &device), "create GPU");
    }
    vkGetPhysicalDeviceProperties(physical, &properties);
    if (properties.deviceType != VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU)
        throw std::runtime_error("automatic mode needs a discrete GPU");
    VkFormatProperties props;
    vkGetPhysicalDeviceFormatProperties(physical, format, &props);
    const auto mask = VK_FORMAT_FEATURE_COLOR_ATTACHMENT_BLEND_BIT | VK_FORMAT_FEATURE_STORAGE_IMAGE_BIT |
                      VK_FORMAT_FEATURE_SAMPLED_IMAGE_FILTER_LINEAR_BIT | VK_FORMAT_FEATURE_BLIT_SRC_BIT;
    if ((props.optimalTilingFeatures & mask) != mask)
        throw std::runtime_error("FP16 storage and blending unavailable");
    vkGetPhysicalDeviceMemoryProperties(physical, &memory);
    vkGetDeviceQueue(device, family, 0, &queue);
    if (const char* path = getenv("SPELL_GPU_TIMINGS"); path && *path) {
        uint32_t n = 0;
        vkGetPhysicalDeviceQueueFamilyProperties(physical, &n, nullptr);
        std::vector<VkQueueFamilyProperties> families(n);
        vkGetPhysicalDeviceQueueFamilyProperties(physical, &n, families.data());
        if (families[family].timestampValidBits == 64)
            times = fopen(path, "w");
        if (times) {
            setvbuf(times, nullptr, _IOLBF, 0);
            fprintf(times, "stage,spell,tick,first_us,second_us,third_us,fourth_us,total_us\n");
        } else
            fprintf(stderr, "Solar: timestamp recording unavailable\n");
    }
}
VkDeviceMemory Solar::Impl::allocate(VkMemoryRequirements r, bool cpu, bool bar) {
    const auto required = cpu ? (VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT)
                              : VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT;
    int best = -1, score = -1;
    for (uint32_t i = 0; i < memory.memoryTypeCount; i++) {
        auto f = memory.memoryTypes[i].propertyFlags;
        if (!(r.memoryTypeBits & (1u << i)) || (f & required) != unsigned(required))
            continue;
        int rank = cpu && (f & VK_MEMORY_PROPERTY_HOST_CACHED_BIT) ? 1 : 0;
        if (bar && (f & VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT))
            rank = 2;
        if (rank > score) {
            best = int(i);
            score = rank;
        }
    }
    if (best < 0)
        throw std::runtime_error("no compatible Vulkan memory");
    VkMemoryAllocateInfo info{VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO};
    info.allocationSize = r.size;
    info.memoryTypeIndex = best;
    VkDeviceMemory mem{};
    check(vkAllocateMemory(device, &info, nullptr, &mem), "allocate memory");
    (cpu ? mappedBytes : localBytes) += r.size;
    return mem;
}
void Solar::Impl::image(Texture& tex, unsigned x, unsigned y, unsigned z, VkFormat fmt) {
    tex.x = x;
    tex.y = y;
    tex.z = z;
    VkImageCreateInfo ci{VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO};
    ci.imageType = z > 1 ? VK_IMAGE_TYPE_3D : VK_IMAGE_TYPE_2D;
    ci.format = fmt;
    ci.extent = {x, y, z};
    ci.arrayLayers = ci.mipLevels = 1;
    ci.samples = VK_SAMPLE_COUNT_1_BIT;
    ci.usage = VK_IMAGE_USAGE_STORAGE_BIT | VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT;
    if (&tex == &scene)
        ci.usage |= VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT;
    if (&tex == &output)
        ci.usage |= VK_IMAGE_USAGE_TRANSFER_SRC_BIT;
    check(vkCreateImage(device, &ci, nullptr, &tex.image), "create image");
    VkMemoryRequirements r;
    vkGetImageMemoryRequirements(device, tex.image, &r);
    tex.mem = allocate(r, false);
    check(vkBindImageMemory(device, tex.image, tex.mem, 0), "bind image");
    VkImageViewCreateInfo view{VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO};
    view.image = tex.image;
    view.format = fmt;
    view.subresourceRange = range;
    view.viewType = z > 1 ? VK_IMAGE_VIEW_TYPE_3D : VK_IMAGE_VIEW_TYPE_2D;
    check(vkCreateImageView(device, &view, nullptr, &tex.view), "image view");
}
void Solar::Impl::buffer(Buffer& b, VkDeviceSize n, VkBufferUsageFlags usage, bool cpu) {
    VkBufferCreateInfo ci{VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO};
    ci.size = n;
    ci.usage = usage;
    check(vkCreateBuffer(device, &ci, nullptr, &b.buffer), "create buffer");
    VkMemoryRequirements r;
    vkGetBufferMemoryRequirements(device, b.buffer, &r);
    b.mem = allocate(r, cpu, usage == VK_BUFFER_USAGE_TRANSFER_SRC_BIT && enabled("SPELL_BAR"));
    b.capacity = n;
    b.allocation = r.size;
    check(vkBindBufferMemory(device, b.buffer, b.mem, 0), "bind buffer");
    if (cpu)
        check(vkMapMemory(device, b.mem, 0, VK_WHOLE_SIZE, 0, &b.mapped), "map buffer");
}
void Solar::Impl::destroy(Texture& t) {
    vkDestroyImageView(device, t.view, nullptr);
    vkDestroyImage(device, t.image, nullptr);
    vkFreeMemory(device, t.mem, nullptr);
}
void Solar::Impl::destroy(Buffer& b) {
    if (b.mapped) {
        vkUnmapMemory(device, b.mem);
        mappedBytes -= b.allocation;
    }
    vkDestroyBuffer(device, b.buffer, nullptr);
    vkFreeMemory(device, b.mem, nullptr);
    b = {};
}
// All compute stages share this interface. Blur sets rebind only the source
// and destination of one downsample. No descriptor updates while in flight.
static constexpr VkDescriptorType types[] = {
    sampleType, sampleType, sampleType, storeType,  sampleType, storeType, ssboType,   storeType, sampleType,
    sampleType, storeType,  storeType,  ssboType,   sampleType, storeType, sampleType, storeType, sampleType,
    storeType,  sampleType, storeType,  sampleType, storeType,  storeType, storeType,  ssboType,  storeType};
void Solar::Impl::initBindings() {
    VkSamplerCreateInfo sampler{VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO};
    sampler.magFilter = sampler.minFilter = VK_FILTER_LINEAR;
    sampler.addressModeU = sampler.addressModeV = sampler.addressModeW =
        VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER;
    check(vkCreateSampler(device, &sampler, nullptr, &linear), "linear sampler");
    sampler.addressModeU = sampler.addressModeV = sampler.addressModeW = VK_SAMPLER_ADDRESS_MODE_REPEAT;
    check(vkCreateSampler(device, &sampler, nullptr, &repeat), "noise sampler");
    const unsigned active = resident ? std::size(types) : 20;
    VkDescriptorSetLayoutBinding bindings[std::size(types)]{};
    for (unsigned i = 0; i < active; i++)
        bindings[i] = {i, types[i], i == 9 ? levels : 1u,
                       i >= 20 ? VkShaderStageFlags(VK_SHADER_STAGE_COMPUTE_BIT) : stages, nullptr};
    VkDescriptorSetLayoutCreateInfo sl{VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO};
    sl.bindingCount = active;
    sl.pBindings = bindings;
    check(vkCreateDescriptorSetLayout(device, &sl, nullptr, &setLayout), "descriptor layout");
    constexpr unsigned count = levels + std::extent_v<decltype(passes)> + std::extent_v<decltype(frames)> +
                               std::extent_v<decltype(stageSets)> + std::extent_v<decltype(gasSets)>;
    const VkDescriptorPoolSize sizes[] = {
        {sampleType, count * (10 + levels)}, {storeType, count * 13}, {ssboType, count * 3}};
    VkDescriptorPoolCreateInfo poolInfo{VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO};
    poolInfo.maxSets = count;
    poolInfo.poolSizeCount = std::size(sizes);
    poolInfo.pPoolSizes = sizes;
    check(vkCreateDescriptorPool(device, &poolInfo, nullptr, &descriptors), "descriptor pool");
    for (unsigned i = 0; i < 2; i++) {
        makeSet(passes[i], i, -1);
        if (rays)
            makeSet(gasSets[i], i, -1, Pass::Gas);
    }
    for (unsigned i = 0; i < levels; i++)
        makeSet(blurSets[i], 0, i);
    for (auto& batch : frames)
        makeSet(batch.native, 0, -1);
    VkPushConstantRange push{stages, 0, sizeof(Cue)};
    VkPipelineLayoutCreateInfo ci{VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO};
    ci.setLayoutCount = 1;
    ci.pSetLayouts = &setLayout;
    ci.pushConstantRangeCount = 1;
    ci.pPushConstantRanges = &push;
    check(vkCreatePipelineLayout(device, &ci, nullptr, &layout), "pipeline layout");
}
void Solar::Impl::makeSet(VkDescriptorSet& set, unsigned side, int level, Pass pass) {
    VkDescriptorSetAllocateInfo alloc{VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO};
    alloc.descriptorPool = descriptors;
    alloc.descriptorSetCount = 1;
    alloc.pSetLayouts = &setLayout;
    check(vkAllocateDescriptorSets(device, &alloc, &set), "allocate descriptors");
    auto write = [&](unsigned index, Texture& t, unsigned element = 0) {
        VkDescriptorImageInfo info{index == 4 ? repeat : linear, t.view, VK_IMAGE_LAYOUT_GENERAL};
        VkWriteDescriptorSet w{VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET};
        w.dstSet = set;
        w.dstBinding = index;
        w.dstArrayElement = element;
        w.descriptorCount = 1;
        w.descriptorType = types[index];
        w.pImageInfo = &info;
        vkUpdateDescriptorSets(device, 1, &w, 0, nullptr);
    };
    write(0, grid);
    write(1, dye[1 - side]);
    write(2, dye[side]);
    write(3, dye[side]);
    write(4, volume);
    write(5, volume);
    bindBuffer(set, 6, particles);
    const bool gas = pass == Pass::Gas;
    write(7, gas ? gasPressure[side] : scene);
    write(8, level > 0 ? glow[level - 1] : scene);
    for (unsigned i = 0; i < levels; i++)
        write(9, glow[i], i);
    write(10, gas ? gasPressure[1 - side] : glow[std::max(0, level)]);
    write(11, output);
    bindBuffer(set, 12, host);
    // The volume kernels sample the previous medium. The material shaders
    // use the same binding for motion prediction from the current air.
    write(13, gas || !rays ? medium[1 - side] : air);
    write(14, medium[side]);
    write(15, medium[side]);
    write(16, gas ? air : lighting);
    if (gas) {
        write(17, air);
        write(18, drift);
        write(19, drift);
    } else {
        const bool landscape = pass == Pass::Shore;
        write(17, landscape ? lake[1 - side] : lighting);
        write(18, landscape ? lake[side] : spirits);
        write(19, landscape ? lake[side] : spirits);
    }
    if (resident) {
        write(20, velocity);
        write(21, curlMap);
        write(22, pressure[0]);
        write(23, pressure[1]);
        write(24, divergence);
        bindBuffer(set, 25, sources);
        write(26, grid);
    }
}
void Solar::Impl::bindBuffer(VkDescriptorSet set, unsigned index, Buffer& b) {
    VkDescriptorBufferInfo info{b.buffer, 0, VK_WHOLE_SIZE};
    VkWriteDescriptorSet w{VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET};
    w.dstSet = set;
    w.dstBinding = index;
    w.descriptorCount = 1;
    w.descriptorType = ssboType;
    w.pBufferInfo = &info;
    vkUpdateDescriptorSets(device, 1, &w, 0, nullptr);
}
void Solar::Impl::reserveReadback(VkDeviceSize n) {
    if (n <= host.capacity)
        return;
    // Only host export or wl_shm can reach this path. Retire commands before
    // rebinding their descriptors. Direct presentation keeps the tiny dummy.
    check(vkQueueWaitIdle(queue), "retire readback");
    destroy(host);
    buffer(host, n, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT, true);
    for (auto set : passes)
        bindBuffer(set, 12, host);
    for (auto set : gasSets)
        if (set)
            bindBuffer(set, 12, host);
    for (auto set : blurSets)
        bindBuffer(set, 12, host);
    for (auto& batch : frames)
        bindBuffer(batch.native, 12, host);
    for (auto set : stageSets)
        if (set)
            bindBuffer(set, 12, host);
}
VkShaderModule Solar::Impl::module(const uint32_t* words, size_t bytes) {
    VkShaderModuleCreateInfo ci{VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO};
    ci.codeSize = bytes;
    ci.pCode = words;
    VkShaderModule m{};
    check(vkCreateShaderModule(device, &ci, nullptr, &m), "create shader");
    return m;
}
template <size_t n>
void Solar::Impl::compute(VkPipeline& pipeline, const uint32_t (&words)[n]) {
    auto m = module(words, sizeof(words));
    VkComputePipelineCreateInfo ci{VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO};
    ci.layout = layout;
    ci.stage.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO;
    ci.stage.module = m;
    ci.stage.pName = "main";
    ci.stage.stage = VK_SHADER_STAGE_COMPUTE_BIT;
    auto result = vkCreateComputePipelines(device, VK_NULL_HANDLE, 1, &ci, nullptr, &pipeline);
    vkDestroyShaderModule(device, m, nullptr);
    check(result, "create compute pipeline");
}
template <size_t n>
void Solar::Impl::graphics(VkPipeline& pipe, const uint32_t (&fragment)[n], bool wet) {
    VkPipelineVertexInputStateCreateInfo vertex{VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO};
    VkPipelineInputAssemblyStateCreateInfo assembly{
        VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO};
    assembly.topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP;
    VkViewport vp{0, 0, float(width), float(height), 0, 1};
    VkRect2D scissor{{0, 0}, {width, height}};
    VkPipelineViewportStateCreateInfo view{VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO};
    view.scissorCount = view.viewportCount = 1;
    view.pViewports = &vp;
    view.pScissors = &scissor;
    VkPipelineRasterizationStateCreateInfo raster{VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO};
    raster.lineWidth = 1.f;
    VkPipelineMultisampleStateCreateInfo ms{VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO};
    ms.rasterizationSamples = VK_SAMPLE_COUNT_1_BIT;
    VkPipelineColorBlendAttachmentState add{};
    add.blendEnable = VK_TRUE;
    add.srcColorBlendFactor = add.dstColorBlendFactor = VK_BLEND_FACTOR_ONE;
    add.colorWriteMask = VK_COLOR_COMPONENT_R_BIT | VK_COLOR_COMPONENT_G_BIT | VK_COLOR_COMPONENT_B_BIT;
    if (wet) {
        add.dstColorBlendFactor = VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA;
        add.srcAlphaBlendFactor = VK_BLEND_FACTOR_ONE;
        add.dstAlphaBlendFactor = VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA;
        add.colorWriteMask |= VK_COLOR_COMPONENT_A_BIT;
    }
    VkPipelineColorBlendStateCreateInfo blend{VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO};
    blend.attachmentCount = 1;
    blend.pAttachments = &add;
    VkPipelineRenderingCreateInfo rendering{VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO};
    rendering.colorAttachmentCount = 1;
    rendering.pColorAttachmentFormats = &format;
    VkGraphicsPipelineCreateInfo ci{VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO};
    ci.pNext = &rendering;
    ci.layout = layout;
    ci.pVertexInputState = &vertex;
    ci.pInputAssemblyState = &assembly;
    ci.pViewportState = &view;
    ci.pRasterizationState = &raster;
    ci.pMultisampleState = &ms;
    ci.pColorBlendState = &blend;
    VkPipelineShaderStageCreateInfo shaders[2]{};
    for (auto& s : shaders) {
        s.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO;
        s.pName = "main";
    }
    shaders[0].stage = VK_SHADER_STAGE_VERTEX_BIT;
    shaders[1].stage = VK_SHADER_STAGE_FRAGMENT_BIT;
    shaders[0].module = module(spv::mote_vert, sizeof(spv::mote_vert));
    try {
        shaders[1].module = module(fragment, sizeof(fragment));
    } catch (...) {
        vkDestroyShaderModule(device, shaders[0].module, nullptr);
        throw;
    }
    ci.stageCount = 2;
    ci.pStages = shaders;
    auto result = vkCreateGraphicsPipelines(device, VK_NULL_HANDLE, 1, &ci, nullptr, &pipe);
    for (auto& s : shaders)
        vkDestroyShaderModule(device, s.module, nullptr);
    check(result, "particle pipeline");
}
void Solar::Impl::initPipelines() {
    compute(noise, spv::noise_comp);
    compute(flow, spv::flow_comp);
    compute(motes, spv::motes_comp);
    compute(extrude, spv::volume_comp);
    if (rays) {
        compute(gasAdvance, spv::gas_advance_comp);
        compute(gasDiverge, spv::gas_diverge_comp);
        compute(gasRelax, spv::gas_relax_comp);
        compute(gasProject, spv::gas_project_comp);
    }
    compute(scatter, spv::scatter_comp);
    compute(shade[0], spv::rift_comp);
    compute(shade[1], spv::fire_comp);
    compute(shade[2], spv::wind_comp);
    compute(shade[3], spv::water_comp);
    compute(shade[4], spv::confluence_comp);
    compute(blur, spv::bloom_comp);
    compute(resolve, spv::resolve_comp);
    compute(ripples, spv::ripples_comp);
    compute(ink, spv::ink_comp);
    compute(nebula, spv::nebula_comp);
    compute(opal, spv::opal_comp);
    if (resident) {
        compute(advect, spv::advect_comp);
        compute(diverge, spv::diverge_comp);
        compute(relax, spv::pressure_comp);
        compute(inject, spv::inject_comp);
    }
    graphics(sprites, spv::mote_frag, false);
    graphics(drops, spv::bead_frag, true);
}

void Solar::Impl::setup(Batch& b) {
    VkCommandBufferAllocateInfo ci{VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO};
    ci.commandPool = pool;
    ci.commandBufferCount = 1;
    check(vkAllocateCommandBuffers(device, &ci, &b.cmd), "allocate commands");
    VkFenceCreateInfo fence{VK_STRUCTURE_TYPE_FENCE_CREATE_INFO};
    fence.flags = VK_FENCE_CREATE_SIGNALED_BIT;
    check(vkCreateFence(device, &fence, nullptr, &b.done), "create fence");
    if (times) {
        VkQueryPoolCreateInfo q{VK_STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO};
        q.queryType = VK_QUERY_TYPE_TIMESTAMP;
        q.queryCount = 5;
        check(vkCreateQueryPool(device, &q, nullptr, &b.queries), "timestamp queries");
    }
}
void Solar::Impl::wait(Batch& b) {
    check(vkWaitForFences(device, 1, &b.done, VK_TRUE, 5000000000ull), "Vulkan frame timeout");
    report(b);
}
void Solar::Impl::start(Batch& b, bool rendering) {
    wait(b);
    check(vkResetCommandBuffer(b.cmd, 0), "reset commands");
    VkCommandBufferBeginInfo info{VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
    info.flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT;
    check(vkBeginCommandBuffer(b.cmd, &info), "begin commands");
    b.rendering = rendering;
    b.mode = unsigned(cue.mode);
    b.tick = unsigned(cue.tick);
    if (times) {
        vkCmdResetQueryPool(b.cmd, b.queries, 0, 5);
        vkCmdWriteTimestamp(b.cmd, VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, b.queries, b.marks++);
    }
}
void Solar::Impl::submit(Batch& b, bool blocking, VkSemaphore signal) {
    check(vkEndCommandBuffer(b.cmd), "end commands");
    VkSubmitInfo si{VK_STRUCTURE_TYPE_SUBMIT_INFO};
    si.commandBufferCount = 1;
    si.pCommandBuffers = &b.cmd;
    if (signal) {
        si.signalSemaphoreCount = 1;
        si.pSignalSemaphores = &signal;
    }
    check(vkResetFences(device, 1, &b.done), "reset fence");
    check(vkQueueSubmit(queue, 1, &si, b.done), "submit commands");
    if (blocking)
        wait(b);
}
void Solar::Impl::mark(Batch& b) {
    if (times)
        vkCmdWriteTimestamp(b.cmd, VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, b.queries, b.marks++);
}
void Solar::Impl::report(Batch& b) {
    if (b.marks > 1) {
        uint64_t v[5]{};
        if (vkGetQueryPoolResults(device, b.queries, 0, b.marks, sizeof(v), v, sizeof(uint64_t),
                                  VK_QUERY_RESULT_64_BIT) == VK_SUCCESS) {
            const double us = properties.limits.timestampPeriod * .001;
            fprintf(times, "%s,%u,%u", b.rendering ? "render" : "step", b.mode, b.tick);
            for (unsigned i = 1; i < 5; i++)
                fprintf(times, ",%.3f", i < b.marks ? (v[i] - v[i - 1]) * us : 0.0);
            fprintf(times, ",%.3f\n", (v[b.marks - 1] - v[0]) * us);
        }
    }
    b.marks = 0;
}
void Solar::Impl::destroy(Batch& b) {
    report(b);
    vkDestroyQueryPool(device, b.queries, nullptr);
    vkDestroyFence(device, b.done, nullptr);
}
void Solar::Impl::sync(VkCommandBuffer cmd, VkPipelineStageFlags src, VkAccessFlags writes,
                       VkPipelineStageFlags dst, VkAccessFlags reads) {
    VkMemoryBarrier m{VK_STRUCTURE_TYPE_MEMORY_BARRIER};
    m.srcAccessMask = writes;
    m.dstAccessMask = reads;
    vkCmdPipelineBarrier(cmd, src, dst, 0, 1, &m, 0, nullptr, 0, nullptr);
}
void Solar::Impl::transition(VkCommandBuffer cmd, Texture& t, VkImageLayout from, VkImageLayout to) {
    VkImageMemoryBarrier b{VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER};
    b.image = t.image;
    b.subresourceRange = range;
    b.oldLayout = from;
    b.newLayout = to;
    b.srcQueueFamilyIndex = b.dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED;
    b.srcAccessMask =
        from == VK_IMAGE_LAYOUT_UNDEFINED ? 0 : VK_ACCESS_MEMORY_WRITE_BIT | VK_ACCESS_MEMORY_READ_BIT;
    b.dstAccessMask = VK_ACCESS_MEMORY_WRITE_BIT | VK_ACCESS_MEMORY_READ_BIT;
    vkCmdPipelineBarrier(cmd, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, 0, 0,
                         nullptr, 0, nullptr, 1, &b);
}
void Solar::Impl::dispatch(VkCommandBuffer cmd, VkPipeline pipe, VkDescriptorSet set, unsigned x, unsigned y,
                           unsigned z) {
    vkCmdBindPipeline(cmd, VK_PIPELINE_BIND_POINT_COMPUTE, pipe);
    vkCmdBindDescriptorSets(cmd, VK_PIPELINE_BIND_POINT_COMPUTE, layout, 0, 1, &set, 0, nullptr);
    vkCmdDispatch(cmd, x, y, z);
}
static constexpr auto computeStage = VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT;
static constexpr auto transferStage = VK_PIPELINE_STAGE_TRANSFER_BIT;
static constexpr auto allStages = VK_PIPELINE_STAGE_ALL_COMMANDS_BIT;
static constexpr auto readWrite = VK_ACCESS_SHADER_READ_BIT | VK_ACCESS_SHADER_WRITE_BIT;
void Solar::Impl::open(unsigned g, unsigned w, SolarDevice shared, const Cell* curl) {
    openDevice(shared);
    auto& limits = properties.limits;
    if (limits.maxPerStageDescriptorStorageImages < 8 || limits.maxPerStageDescriptorSamplers < 15 ||
        limits.maxPerStageDescriptorSampledImages < 15 || limits.maxComputeWorkGroupInvocations < 256)
        throw std::runtime_error("insufficient shader resources for Solar");
    bool capable =
        limits.maxPerStageDescriptorStorageImages >= 13 && limits.maxPerStageDescriptorSamplers >= 16 &&
        limits.maxPerStageDescriptorSampledImages >= 16 && limits.maxPerStageDescriptorStorageBuffers >= 3;
    const char* solver = getenv("SPELL_SOLVER");
    if (!solver || !strcmp(solver, "auto"))
        resident = capable;
    else if (!strcmp(solver, "gpu")) {
        if (!capable)
            throw std::runtime_error("insufficient descriptors for GPU solver");
        resident = true;
    } else if (strcmp(solver, "host")) {
        throw std::invalid_argument("SPELL_SOLVER must be auto, host or gpu");
    }
    width = w;
    height = w * 9 / 16;
    gridW = g;
    gridH = g * 9 / 16;
    VkCommandPoolCreateInfo ci{VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO};
    ci.flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT;
    ci.queueFamilyIndex = family;
    check(vkCreateCommandPool(device, &ci, nullptr, &pool), "command pool");
    for (auto& batch : ticks)
        setup(batch);
    for (auto& batch : frames)
        setup(batch);
    image(grid, g, gridH);
    image(scene, w, height);
    image(output, w, height);
    unsigned fine = std::max(g, std::min(w, 1920u));
    for (auto& t : dye)
        image(t, fine, fine * 9 / 16);
    image(volume, volumeSize, volumeSize, volumeSize);
    const char* quality = getenv("SPELL_VOLUME");
    // Keep the first and last slice aligned with the 16 x 4 occupancy mask.
    // Auto uses a stable tier for the lifetime of the simulation.
    struct Volume {
        unsigned width, depth, steps;
    };
    constexpr Volume off{16, 4, 0}, low{352, 24, 16}, mediumTier{512, 40, 24}, high{640, 48, 32},
        ultra{960, 64, 48};
    Volume slab = mediumTier;
    if (!quality || !strcmp(quality, "auto")) {
        VkDeviceSize localBytes = 0;
        for (uint32_t i = 0; i < memory.memoryHeapCount; ++i) {
            const auto& heap = memory.memoryHeaps[i];
            if (heap.flags & VK_MEMORY_HEAP_DEVICE_LOCAL_BIT)
                localBytes += heap.size;
        }
        if (w >= 1920 && localBytes >= (8ull << 30))
            slab = high;
        else if (localBytes < (4ull << 30))
            slab = low;
    } else if (!strcmp(quality, "off"))
        slab = off;
    else if (!strcmp(quality, "low"))
        slab = low;
    else if (!strcmp(quality, "high"))
        slab = high;
    else if (!strcmp(quality, "ultra"))
        slab = ultra;
    else if (strcmp(quality, "medium") != 0)
        throw std::invalid_argument("SPELL_VOLUME must be auto, off, low, medium, high or ultra");
    const unsigned vw = slab.width, depth = slab.depth;
    rays = slab.steps;
    if (rays) {
        // Ten reference pixels per cell on all three axes, including depth.
        for (auto t : {&air, &drift, &gasPressure[0], &gasPressure[1]})
            image(*t, 128, 72, 24);
    }
    for (auto& m : medium)
        image(m, vw, vw * 9 / 16, depth);
    unsigned lightW = std::min(w, vw * 2);
    for (auto t : {&lighting, &spirits})
        image(*t, std::max(waveSide, lightW), std::max(waveSide, lightW * 9 / 16));
    if (auto value = std::getenv("SPELL_SPIRITS")) {
        if (strcmp(value, "on") && strcmp(value, "off"))
            throw std::invalid_argument("SPELL_SPIRITS must be on or off");
        apparitions = strcmp(value, "off") != 0;
    }
    unsigned x = w, y = height;
    for (auto& t : glow) {
        x = (x + 1) / 2;
        y = (y + 1) / 2;
        image(t, x, y);
    }
    if (resident) {
        bins.init(g, gridH, wide);
        image(velocity, g, gridH);
        image(curlMap, 1024, 1024);
        for (auto t : {&pressure[0], &pressure[1], &divergence})
            image(*t, g, gridH, 1, VK_FORMAT_R32_SFLOAT);
        buffer(sources, sourceCapacity, VK_BUFFER_USAGE_TRANSFER_DST_BIT | VK_BUFFER_USAGE_STORAGE_BUFFER_BIT,
               false);
    }
    for (auto& b : upload)
        buffer(b, resident ? (&b == upload ? sourceCapacity : initialUpload) : g * gridH * 8,
               VK_BUFFER_USAGE_TRANSFER_SRC_BIT, true);
    buffer(particles, particleCount * 48 + waveSide * waveSide * 4,
           VK_BUFFER_USAGE_STORAGE_BUFFER_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT, false);
    buffer(host, 16, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT, true);
    initBindings();
    initPipelines();
    auto& init = ticks[0];
    start(init, false);
    for (auto t :
         {&grid, &scene, &output, &volume, &dye[0], &dye[1], &medium[0], &medium[1], &lighting, &spirits})
        transition(init.cmd, *t, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_GENERAL);
    for (auto& t : glow)
        transition(init.cmd, t, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_GENERAL);
    if (rays)
        for (auto t : {&air, &drift, &gasPressure[0], &gasPressure[1]})
            transition(init.cmd, *t, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_GENERAL);
    if (resident) {
        for (auto t : {&velocity, &curlMap, &pressure[0], &pressure[1], &divergence})
            transition(init.cmd, *t, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_GENERAL);
        pack(curl, upload[0], 1024, 1024);
        VkBufferImageCopy region{};
        region.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1};
        region.imageExtent = {1024, 1024, 1};
        vkCmdCopyBufferToImage(init.cmd, upload[0].buffer, curlMap.image, VK_IMAGE_LAYOUT_GENERAL, 1,
                               &region);
        sync(init.cmd, transferStage, VK_ACCESS_TRANSFER_WRITE_BIT, computeStage, VK_ACCESS_SHADER_READ_BIT);
    }
    dispatch(init.cmd, noise, passes[0], volumeSize / 8, volumeSize / 8, volumeSize / 4);
    sync(init.cmd, computeStage, VK_ACCESS_SHADER_WRITE_BIT, allStages, VK_ACCESS_SHADER_READ_BIT);
    submit(init, true);
    if (resident) {
        // The immutable curl atlas was the only multi-megabyte upload.
        destroy(upload[0]);
        buffer(upload[0], initialUpload, VK_BUFFER_USAGE_TRANSFER_SRC_BIT, true);
    }
    if (enabled("SPELL_VERBOSE")) {
        fprintf(stderr,
                "Solar | %s | %s | %s %ux%u, fine %ux%u, shade %ux%u, %u particle slots, volume %ux%ux%u, %u "
                "steps\n",
                properties.deviceName, wide ? "AVX-512" : "AVX2",
                resident ? "GPU pressure" : "assembly pressure", gridW, gridH, fine, fine * 9 / 16, w, height,
                particleCount, vw, vw * 9 / 16, depth, rays);
    }
}
Solar::Impl::~Impl() {
    if (maxUpload && enabled("SPELL_VERBOSE"))
        std::fprintf(stderr,
                     "Solar | device %.2f MiB, host-visible %.2f MiB | largest tick upload %zu bytes\n",
                     localBytes / 1048576., mappedBytes / 1048576., maxUpload);
    if (device) {
        if (queue)
            vkQueueWaitIdle(queue);
        for (auto& b : ticks)
            destroy(b);
        for (auto& b : frames)
            destroy(b);
        for (auto p : {noise,   flow,    motes,   extrude, scatter,    sprites,    drops,    blur,
                       resolve, stage,   terrain, wake,    ripples,    ink,        nebula,   opal,
                       advect,  diverge, relax,   inject,  gasAdvance, gasDiverge, gasRelax, gasProject})
            vkDestroyPipeline(device, p, nullptr);
        for (auto p : shade)
            vkDestroyPipeline(device, p, nullptr);
        vkDestroyPipelineLayout(device, layout, nullptr);
        vkDestroyDescriptorPool(device, descriptors, nullptr);
        vkDestroyDescriptorSetLayout(device, setLayout, nullptr);
        vkDestroySampler(device, linear, nullptr);
        vkDestroySampler(device, repeat, nullptr);
        for (auto t :
             {&grid, &scene, &output, &volume, &dye[0], &dye[1], &medium[0], &medium[1], &lighting, &spirits})
            destroy(*t);
        for (auto& t : glow)
            destroy(t);
        for (auto& t : lake)
            destroy(t);
        for (auto t : {&air, &drift, &gasPressure[0], &gasPressure[1]})
            destroy(*t);
        for (auto& b : upload)
            destroy(b);
        destroy(host);
        destroy(particles);
        destroy(sources);
        destroy(ridges);
        for (auto t : {&velocity, &curlMap, &pressure[0], &pressure[1], &divergence})
            destroy(*t);
        vkDestroyCommandPool(device, pool, nullptr);
        if (instance)
            vkDestroyDevice(device, nullptr);
    }
    if (times)
        fclose(times);
    if (instance)
        vkDestroyInstance(instance, nullptr);
    if (loader)
        dlclose(loader);
}
void Solar::Impl::pack(const Cell* cells, Buffer& buffer, unsigned w, unsigned h) {
    auto* dst = static_cast<uint16_t*>(buffer.mapped);
    auto convert = wide ? solar_pack16 : solar_pack8;
#pragma omp parallel for schedule(static)
    for (unsigned y = 0; y < h; y++)
        convert(cells + w * y, dst + 4 * w * y, w);
}

void Solar::Impl::solve(VkCommandBuffer c) {
    auto pass = [&](VkPipeline pipeline, unsigned tileHeight = 8) {
        dispatch(c, pipeline, passes[ping], groups(gridW, 16), groups(gridH, tileHeight));
        sync(c, computeStage, VK_ACCESS_SHADER_WRITE_BIT, computeStage, readWrite);
    };
    vkCmdPushConstants(c, layout, stages, 0, sizeof(Cue), &cue);
    pass(advect);
    pass(diverge);
    Cue iteration = cue;
    // Two 16x16 dispatches of four sweeps leave the pressure in p0.
    for (unsigned i = 0; i < 2; i++) {
        iteration.body[0].phase = float(i & 1u);
        vkCmdPushConstants(c, layout, stages, 0, sizeof(Cue), &iteration);
        pass(relax, 16);
    }
    vkCmdPushConstants(c, layout, stages, 0, sizeof(Cue), &cue);
    pass(inject);
}

void Solar::Impl::projectGas(VkCommandBuffer c) {
    auto pass = [&](VkPipeline pipeline, unsigned side) {
        dispatch(c, pipeline, gasSets[side], groups(air.x, 8), groups(air.y, 4), groups(air.z, 4));
        sync(c, computeStage, VK_ACCESS_SHADER_WRITE_BIT, computeStage, readWrite);
    };
    pass(gasAdvance, ping);
    pass(gasDiverge, 0);
    // Each pair returns the updated pressure and its last increment to A.
    for (unsigned pair = 0; pair < 6; ++pair) {
        pass(gasRelax, 0);
        pass(gasRelax, 1);
    }
    pass(gasProject, 0);
}

void Solar::Impl::simulate(const Cell* cells, const Cue& data) {
    previous = fresh ? data : cue;
    cue = data;
    ping ^= 1;
    const bool orbital = cue.mode == 4;
    const bool clouds = rays && (cue.mode == 1 || cue.mode == 2 || orbital);
    cue.body[3].phase = clouds ? float(rays) : 0.f;
    if (!orbital) {
        cue.body[3].radius = clouds && apparitions ? 1.f : 0.f;
    }
    unsigned slot = tickIndex++ % std::size(ticks);
    auto& b = ticks[slot];
    start(b, false);
    size_t bytes = 0;
    if (resident)
        bytes = bins.pack([&](size_t n) {
            if (n > sourceCapacity)
                throw std::runtime_error("source tile list too large");
            auto& page = upload[slot];
            // start() has waited for this slot's fence. This transfer-only buffer
            // has no descriptors, so growth never stalls the other slots.
            if (n > page.capacity) {
                destroy(page);
                buffer(page, std::bit_ceil(n), VK_BUFFER_USAGE_TRANSFER_SRC_BIT, true);
            }
            return page.mapped;
        });
    else
        pack(cells, upload[slot], gridW, gridH);
    maxUpload = std::max(maxUpload, resident ? bytes : size_t(gridW) * gridH * 8);
    auto c = b.cmd;
    // The previous tick may still be sampled by a draw. A queue-local barrier
    // suffices. Upload pages have their own fences and no queue idle here.
    sync(c, allStages, VK_ACCESS_MEMORY_WRITE_BIT, transferStage | computeStage,
         VK_ACCESS_TRANSFER_WRITE_BIT | readWrite);
    const bool ocean = cue.mode == 3 && cue.age >= 0 && cue.age < 119;
    if ((ocean && cue.age == 0.f) || (fresh && cue.mode == 0)) {
        VkClearColorValue zero{};
        vkCmdClearColorImage(c, lighting.image, VK_IMAGE_LAYOUT_GENERAL, &zero, 1, &range);
    }
    if (ocean && !fresh)
        vkCmdFillBuffer(c, particles.buffer, particleCount * 48, VK_WHOLE_SIZE, 0);
    if (clouds && !fresh) {
        auto& m = medium[ping];
        vkCmdFillBuffer(c, particles.buffer, particleCount * 48, groups(m.x, 8) * groups(m.y, 8) * 4, 0);
    }
    if (fresh) {
        VkClearColorValue zero{};
        if (resident) {
            for (auto t : {&grid, &pressure[0], &pressure[1]})
                vkCmdClearColorImage(c, t->image, VK_IMAGE_LAYOUT_GENERAL, &zero, 1, &range);
        }
        for (auto& t : dye)
            vkCmdClearColorImage(c, t.image, VK_IMAGE_LAYOUT_GENERAL, &zero, 1, &range);
        vkCmdFillBuffer(c, particles.buffer, 0, VK_WHOLE_SIZE, 0);
        if (stage)
            vkCmdClearColorImage(c, lake[1 - ping].image, VK_IMAGE_LAYOUT_GENERAL, &zero, 1, &range);
        fresh = false;
    }
    if (clouds && volumeFresh) {
        VkClearColorValue zero{};
        for (auto& m : medium)
            vkCmdClearColorImage(c, m.image, VK_IMAGE_LAYOUT_GENERAL, &zero, 1, &range);
        vkCmdClearColorImage(c, air.image, VK_IMAGE_LAYOUT_GENERAL, &zero, 1, &range);
        volumeFresh = false;
    }
    if (resident) {
        VkBufferCopy region{0, 0, bytes};
        vkCmdCopyBuffer(c, upload[slot].buffer, sources.buffer, 1, &region);
    } else {
        VkBufferImageCopy region{};
        region.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1};
        region.imageExtent = {gridW, gridH, 1};
        vkCmdCopyBufferToImage(c, upload[slot].buffer, grid.image, VK_IMAGE_LAYOUT_GENERAL, 1, &region);
    }
    sync(c, transferStage, VK_ACCESS_TRANSFER_WRITE_BIT, computeStage, readWrite);
    mark(b);
    if (resident)
        solve(c);
    vkCmdPushConstants(c, layout, stages, 0, sizeof(Cue), &cue);
    dispatch(c, flow, passes[ping], groups(dye[ping].x, 8), groups(dye[ping].y, 8));
    sync(c, computeStage, VK_ACCESS_SHADER_WRITE_BIT, computeStage, VK_ACCESS_SHADER_READ_BIT);
    mark(b);
    dispatch(c, motes, passes[ping], particleCount / 128, 1);
    mark(b);
    if (cue.mode == 0 && cue.age <= 24)
        dispatch(c, ink, passes[ping], groups(lighting.x, 16), groups(lighting.y, 8));
    if (ocean) {
        Cue half = cue;
        for (int i = 0; i < 2; i++) {
            sync(c, computeStage, VK_ACCESS_SHADER_WRITE_BIT, computeStage, readWrite);
            half.body[3].radius = float(i);
            vkCmdPushConstants(c, layout, stages, 0, sizeof(Cue), &half);
            dispatch(c, ripples, passes[ping], waveSide / 16, waveSide / 8);
        }
    }
    if (clouds) {
        sync(c, computeStage, VK_ACCESS_SHADER_WRITE_BIT, computeStage, readWrite);
        auto& m = medium[ping];
        if (!orbital)
            projectGas(c);
        dispatch(c, orbital ? nebula : extrude, gasSets[ping], groups(m.x, 8), groups(m.y, 8),
                 groups(m.z, 4));
        sync(c, computeStage, VK_ACCESS_SHADER_WRITE_BIT, computeStage, VK_ACCESS_SHADER_READ_BIT);
        dispatch(c, orbital ? opal : scatter, passes[ping], groups(lighting.x, 8), groups(lighting.y, 8));
    }
    if (stage && (cue.mode == 3 || cue.mode == 2)) {
        // The fine flow is already visible to compute. This surface advances
        // once per input tick, independently of export and presentation rate.
        auto& sheet = lake[ping];
        vkCmdPushConstants(c, layout, stages, 0, sizeof(Cue), &cue);
        dispatch(c, wake, stageSets[ping], groups(sheet.x, 16), groups(sheet.y, 8));
    }
    mark(b);
    submit(b, false);
}

// kind: 0 opaque studio, 1 unassociated SDR, 2 premultiplied FP16 host,
// 3 scRGB image, 4 premultiplied BGRA8 for wl_shm, 5 SDR overlay,
// 6 opaque SDR window.
void Solar::Impl::draw(int kind, float peak, float white, float subframe, Scanout target, bool opaque) {
    const bool direct = kind == 3 || kind == 5 || kind == 6;
    if (!direct)
        reserveReadback(kind == 4 ? 1280 * 720 * 4 : width * height * (kind == 2 ? 8 : 4));
    auto& b = frames[frameIndex++ % std::size(frames)];
    start(b, true);
    auto c = b.cmd;
    if (fresh) {
        // Render-before-first-step must never read uninitialised history.
        sync(c, allStages, VK_ACCESS_MEMORY_WRITE_BIT, transferStage, VK_ACCESS_TRANSFER_WRITE_BIT);
        VkClearColorValue zero{};
        vkCmdClearColorImage(c, dye[ping].image, VK_IMAGE_LAYOUT_GENERAL, &zero, 1, &range);
        vkCmdFillBuffer(c, particles.buffer, 0, VK_WHOLE_SIZE, 0);
    }
    sync(c, allStages, VK_ACCESS_MEMORY_WRITE_BIT, computeStage | VK_PIPELINE_STAGE_VERTEX_SHADER_BIT,
         readWrite);
    // Display the intervening half step without advancing the deterministic
    // 60 Hz simulation, consuming another input edge or delaying the cursor.
    Cue view = cue;
    view.tick += subframe;
    if (cue.age >= 0)
        view.age += subframe;
    if (subframe > 0 && !fresh) {
        // Bound extrapolation on discontinuous input (warp, refocus, or a
        // new stroke). Use the measured path through the projection, including
        // the orbit centre's spring, foreshortening and radial acceleration.
        auto lead = [&](float current, float past) {
            return subframe * std::clamp(current - past, -48.f, 48.f);
        };
        if (cue.mode == 4) {
            view.angle += subframe * std::remainder(cue.angle - previous.angle, 6.28318531f);
            view.cx += lead(cue.cx, previous.cx);
            view.cy += lead(cue.cy, previous.cy);
            for (unsigned j = 0; j < 4; j++) {
                auto& body = view.body[j];
                auto& before = previous.body[j];
                if (j != 3)
                    body.phase += view.angle - cue.angle;
                if (body.radius <= 0 || before.radius <= 0)
                    continue;
                body.x += lead(body.x, before.x);
                body.y += lead(body.y, before.y);
                body.radius = std::max(0.f, body.radius + lead(body.radius, before.radius));
            }
        } else if (cue.age < 0) {
            view.cx += lead(cue.vx, 0);
            view.cy += lead(cue.vy, 0);
            view.charge = std::clamp(cue.charge + lead(cue.charge, previous.charge), 0.f, 1.f);
            // The projected skull follows the inertial anchor in the smoke.
            if (cue.mode == 1) {
                view.body[2].x = lead(cue.body[2].x, previous.body[2].x);
                view.body[2].y = lead(cue.body[2].y, previous.body[2].y);
            }
        }
    }
    if (subframe > 0 && cue.mode == 3 && cue.age >= 0 && cue.age < 119) {
        // Predict the next half wave in scratch B, without depositing impacts
        // twice or changing the persistent state A used by the next tick.
        auto predict = view;
        predict.body[3].radius = 2;
        vkCmdPushConstants(c, layout, stages, 0, sizeof(Cue), &predict);
        dispatch(c, ripples, passes[ping], waveSide / 16, waveSide / 8);
        sync(c, computeStage, VK_ACCESS_SHADER_WRITE_BIT, computeStage, VK_ACCESS_SHADER_READ_BIT);
    }
    vkCmdPushConstants(c, layout, stages, 0, sizeof(Cue), &view);
    dispatch(c, shade[unsigned(cue.mode)], passes[ping], groups(width, 8), groups(height, 8));
    mark(b);
    // The first level of the light pyramid can hold a filtered snapshot
    // until the end of the droplet draw. Never sample a bound attachment.
    const bool water = cue.mode == 3;
    constexpr auto fragmentStage = VK_PIPELINE_STAGE_FRAGMENT_SHADER_BIT;
    if (water) {
        sync(c, computeStage, VK_ACCESS_SHADER_WRITE_BIT, computeStage, VK_ACCESS_SHADER_READ_BIT);
        dispatch(c, blur, blurSets[0], groups(glow[0].x, 8), groups(glow[0].y, 8));
        sync(c, computeStage, VK_ACCESS_SHADER_WRITE_BIT, fragmentStage, VK_ACCESS_SHADER_READ_BIT);
    }
    sync(c, computeStage, VK_ACCESS_SHADER_WRITE_BIT, VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
         VK_ACCESS_COLOR_ATTACHMENT_READ_BIT | VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT);
    VkRenderingAttachmentInfo color{VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO};
    color.imageView = scene.view;
    color.imageLayout = VK_IMAGE_LAYOUT_GENERAL;
    color.loadOp = VK_ATTACHMENT_LOAD_OP_LOAD;
    color.storeOp = VK_ATTACHMENT_STORE_OP_STORE;
    VkRenderingInfo ri{VK_STRUCTURE_TYPE_RENDERING_INFO};
    ri.renderArea.extent = {width, height};
    ri.layerCount = ri.colorAttachmentCount = 1;
    ri.pColorAttachments = &color;
    Cue spriteData = view;
    spriteData.body[0].phase = cue.body[3].phase;
    spriteData.body[3].phase = float(width);
    vkCmdPushConstants(c, layout, stages, 0, sizeof(Cue), &spriteData);
    vkCmdBeginRendering(c, &ri);
    vkCmdBindPipeline(c, VK_PIPELINE_BIND_POINT_GRAPHICS, water ? drops : sprites);
    vkCmdBindDescriptorSets(c, VK_PIPELINE_BIND_POINT_GRAPHICS, layout, 0, 1, &passes[ping], 0, nullptr);
    vkCmdDraw(c, 4, particleCount, 0, 0);
    vkCmdEndRendering(c);
    mark(b);
    if (water)
        sync(c, fragmentStage, 0, computeStage, 0);
    sync(c, VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT | computeStage,
         VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT | VK_ACCESS_SHADER_WRITE_BIT, computeStage,
         VK_ACCESS_SHADER_READ_BIT);
    for (unsigned i = 0; i < levels; i++) {
        dispatch(c, blur, blurSets[i], groups(glow[i].x, 8), groups(glow[i].y, 8));
        sync(c, computeStage, VK_ACCESS_SHADER_WRITE_BIT, computeStage, VK_ACCESS_SHADER_READ_BIT);
    }
    mark(b);
    Cue post = view;
    post.body[0] = {peak, white, float(kind), float(width)};
    // The review set can feed either output curve. A desktop surface always
    // retains alpha. The stage never reads application pixels.
    post.body[1].x = opaque ? 1.f : 0.f;
    vkCmdPushConstants(c, layout, stages, 0, sizeof(Cue), &post);
    const bool landscape = opaque && stage;
    auto postSet = landscape ? stageSets[ping] : passes[ping];
    VkImageMemoryBarrier boundary{VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER};
    if (target.image) {
        // Each command buffer owns this final descriptor set. start() has
        // retired its last submit. Only binding 11 varies between WSI images.
        postSet = b.native;
        VkDescriptorImageInfo storage{VK_NULL_HANDLE, reinterpret_cast<VkImageView>(target.view),
                                      VK_IMAGE_LAYOUT_GENERAL};
        VkWriteDescriptorSet w{VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET};
        w.dstSet = postSet;
        w.dstBinding = 11;
        w.descriptorCount = 1;
        w.descriptorType = storeType;
        w.pImageInfo = &storage;
        vkUpdateDescriptorSets(device, 1, &w, 0, nullptr);
        boundary.srcQueueFamilyIndex = boundary.dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED;
        boundary.image = reinterpret_cast<VkImage>(target.image);
        boundary.subresourceRange = range;
        boundary.newLayout = VK_IMAGE_LAYOUT_GENERAL;
        boundary.dstAccessMask = VK_ACCESS_SHADER_WRITE_BIT;
        vkCmdPipelineBarrier(c, VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, computeStage, 0, 0, nullptr, 0, nullptr, 1,
                             &boundary);
    }
    dispatch(c, landscape ? stage : resolve, postSet, groups(kind == 4 ? 1280 : width, 8),
             groups(kind == 4 ? 720 : height, 8));
    if (target.image) {
        boundary.oldLayout = boundary.newLayout;
        boundary.newLayout = VK_IMAGE_LAYOUT_PRESENT_SRC_KHR;
        boundary.srcAccessMask = VK_ACCESS_SHADER_WRITE_BIT;
        boundary.dstAccessMask = 0;
        vkCmdPipelineBarrier(c, computeStage, VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, 0, 0, nullptr, 0, nullptr,
                             1, &boundary);
    } else if (direct)
        sync(c, computeStage, VK_ACCESS_SHADER_WRITE_BIT, transferStage, VK_ACCESS_TRANSFER_READ_BIT);
    else
        sync(c, computeStage, VK_ACCESS_SHADER_WRITE_BIT, VK_PIPELINE_STAGE_HOST_BIT,
             VK_ACCESS_HOST_READ_BIT);
    mark(b);
    submit(b, !direct, reinterpret_cast<VkSemaphore>(target.ready));
}
Solar::Solar(int gridWidth, int outputWidth, SolarDevice shared, const Cell* curl)
    : gpu(std::make_unique<Impl>()) {
    gpu->open(gridWidth, outputWidth, shared, curl);
    reset();
}
Solar::~Solar() = default;
bool Solar::deviceGrid() const {
    return gpu->resident;
}
void Solar::push(Source source) {
    gpu->bins.push(source);
}
void Solar::reset() {
    gpu->bins.reset();
    gpu->fresh = true;
    gpu->volumeFresh = true;
    gpu->cue = {};
    gpu->cue.pen = -1000;
    gpu->cue.age = -1;
}
SolarDevice Solar::handles() const {
    return {gpu->physical, gpu->device, gpu->family, gpu->instance};
}
uint64_t Solar::preview(float subframe, float peak, float white) {
    gpu->draw(peak > 0 ? 3 : 6, peak, white, subframe, {}, true);
    return reinterpret_cast<uint64_t>(gpu->output.image);
}
const uint8_t* Solar::scRGB(bool transparent, float peak, float white, float subframe) {
    gpu->draw(2, peak, white, subframe, {}, !transparent);
    return static_cast<const uint8_t*>(gpu->host.mapped);
}
void Solar::enableStage() {
    // Only the optional review scene needs the terrain. Sample each 4K column
    // sixteen times, with an extra eighth of a screen on either end for warp.
    if (gpu->stage)
        return;
    constexpr unsigned samples = 3840 * 16 * 5 / 4 + 1;
    gpu->compute(gpu->terrain, spv::terrain_comp);
    gpu->compute(gpu->wake, spv::wake_comp);
    for (auto& t : gpu->lake)
        gpu->image(t, 512, 320);
    gpu->buffer(gpu->ridges, samples * 4 * sizeof(float), VK_BUFFER_USAGE_STORAGE_BUFFER_BIT, false);
    for (unsigned side = 0; side < std::size(gpu->stageSets); side++) {
        // The stage reads the matching flow history. Its private sets can
        // reuse the particle binding without changing any in-flight sets.
        auto& set = gpu->stageSets[side];
        gpu->makeSet(set, side, -1, Impl::Pass::Shore);
        gpu->bindBuffer(set, 6, gpu->ridges);
    }
    auto& init = gpu->ticks[0];
    gpu->start(init, false);
    for (auto& t : gpu->lake) {
        gpu->transition(init.cmd, t, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_GENERAL);
        VkClearColorValue zero{};
        gpu->vkCmdClearColorImage(init.cmd, t.image, VK_IMAGE_LAYOUT_GENERAL, &zero, 1, &range);
    }
    gpu->dispatch(init.cmd, gpu->terrain, gpu->stageSets[0], groups(samples, 64), 1);
    gpu->sync(init.cmd, computeStage, VK_ACCESS_SHADER_WRITE_BIT, computeStage, VK_ACCESS_SHADER_READ_BIT);
    gpu->submit(init, true);
    gpu->compute(gpu->stage, spv::stage_comp);
}
void Solar::simulate(const Cell* cells, const Cue& data) {
    gpu->simulate(cells, data);
}
bool Solar::wide() const {
    return gpu->wide;
}
const uint8_t* Solar::read(bool transparent, uint16_t* hdr, float peak, float white, float subframe) {
    gpu->draw(hdr ? 2 : transparent ? 1 : 0, peak, white, subframe, {}, !hdr && !transparent);
    if (hdr) {
        // Legacy callers own a separate, contiguous FP16 frame. Copy row
        // strips after the fence. scRGB() and both WSI paths skip this copy.
        const auto* src = static_cast<const uint16_t*>(gpu->host.mapped);
        const auto stride = gpu->width * 4;
#pragma omp parallel for schedule(static) if (gpu->width >= 1280)
        for (unsigned y = 0; y < gpu->height; y++)
            std::memcpy(hdr + stride * y, src + stride * y, stride * sizeof(uint16_t));
    }
    return static_cast<const uint8_t*>(gpu->host.mapped);
}
void Solar::desktop(uint8_t* dst) {
    // The live fallback always has a 1280 x 720 destination.
    if (gpu->width < 1280)
        throw std::runtime_error("invalid shared memory extent");
    gpu->draw(4, 0, 0);
    std::memcpy(dst, gpu->host.mapped, 1280 * 720 * 4);
}
uint64_t Solar::present(float peak, float white, bool hdr, float subframe) {
    gpu->draw(hdr ? 3 : 5, peak, white, subframe);
    return reinterpret_cast<uint64_t>(gpu->output.image);
}
void Solar::resolveTo(Scanout target, float peak, float white, float subframe) {
    gpu->draw(3, peak, white, subframe, target);
}
void Solar::finish() {
    check(gpu->vkQueueWaitIdle(gpu->queue), "finish queue");
}
