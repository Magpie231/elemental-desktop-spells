#include "window.hpp"
#include "../pyre.hpp"
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>
#include <SDL.h>
#include <SDL_vulkan.h>
#include <algorithm>
#include <cstdio>
#include <stdexcept>
#include <string>
#include <vector>

namespace {
void require(VkResult result, const char* operation) {
    if (result != VK_SUCCESS)
        throw std::runtime_error(std::string(operation) + " (Vulkan " + std::to_string(int(result)) + ")");
}
struct Destination {
    VkImage image{};
    VkCommandBuffer command{};
    VkSemaphore finished{};
};
VkRect2D fit(unsigned w, unsigned h) {
    unsigned x = std::min(w, h * 16 / 9);
    unsigned y = std::min(h, w * 9 / 16);
    return {{int(w - x) / 2, int(h - y) / 2}, {std::max(x, 1u), std::max(y, 1u)}};
}
} // namespace

// Obtain WSI functions only in the player. The CLI exporter does not load
// SDL's Vulkan glue and the CPU path has no dependency on a Vulkan loader.
// clang-format off
#define SURFACE_FUNCTIONS(X)                        \
    X(vkGetDeviceQueue)                             \
    X(vkQueueWaitIdle)                              \
    X(vkDestroySurfaceKHR)                          \
    X(vkGetPhysicalDeviceSurfaceSupportKHR)         \
    X(vkGetPhysicalDeviceSurfaceCapabilitiesKHR)    \
    X(vkGetPhysicalDeviceSurfaceFormatsKHR)         \
    X(vkGetPhysicalDeviceSurfacePresentModesKHR)    \
    X(vkGetPhysicalDeviceFormatProperties)          \
    X(vkCreateSwapchainKHR)                         \
    X(vkDestroySwapchainKHR)                        \
    X(vkGetSwapchainImagesKHR)                      \
    X(vkCreateCommandPool)                          \
    X(vkDestroyCommandPool)                         \
    X(vkAllocateCommandBuffers)                     \
    X(vkAcquireNextImageKHR)                        \
    X(vkQueueSubmit)                                \
    X(vkQueuePresentKHR)                            \
    X(vkCreateFence)                                \
    X(vkDestroyFence)                               \
    X(vkWaitForFences)                              \
    X(vkResetFences)                                \
    X(vkCreateSemaphore)                            \
    X(vkDestroySemaphore)                           \
    X(vkResetCommandBuffer)                         \
    X(vkBeginCommandBuffer)                         \
    X(vkEndCommandBuffer)                           \
    X(vkCmdPipelineBarrier)                         \
    X(vkCmdClearColorImage)                         \
    X(vkCmdBlitImage)
// clang-format on

struct SolarWindow::Impl {
#define ENTRY(f) PFN_##f f{};
    SURFACE_FUNCTIONS(ENTRY)
#undef ENTRY
    SDL_Window* window{};
    bool scrgb = false;
    unsigned width{}, family{};
    VkInstance instance{};
    VkPhysicalDevice physical{};
    VkDevice device{};
    VkQueue queue{};
    VkSurfaceKHR surface{};
    VkCommandPool pool{};
    VkSwapchainKHR chain{};
    VkFence acquired{};
    VkExtent2D extent{}, drawable{};
    std::vector<Destination> targets;
    void open(SDL_Window* w, SolarDevice handles, unsigned size);
    void create(VkExtent2D size);
    void destroy();
    ~Impl();
    void record(const Destination& dst, VkImage src);
    void show(VkImage source);
};
void SolarWindow::Impl::open(SDL_Window* w, SolarDevice handles, unsigned size) {
    window = w;
    width = size;
    instance = static_cast<VkInstance>(handles.instance);
    physical = static_cast<VkPhysicalDevice>(handles.physical);
    device = static_cast<VkDevice>(handles.logical);
    family = handles.family;
    auto load = reinterpret_cast<PFN_vkGetInstanceProcAddr>(SDL_Vulkan_GetVkGetInstanceProcAddr());
    if (!load || !instance)
        throw std::runtime_error("SDL Vulkan loader missing");
#define LOAD(f)                                                                                              \
    f = reinterpret_cast<PFN_##f>(load(instance, #f));                                                       \
    if (!f)                                                                                                  \
        throw std::runtime_error(#f " unavailable");
    SURFACE_FUNCTIONS(LOAD)
#undef LOAD
#undef SURFACE_FUNCTIONS
    vkGetDeviceQueue(device, family, 0, &queue);
    if (!SDL_Vulkan_CreateSurface(window, instance, &surface))
        throw std::runtime_error(SDL_GetError());
    VkBool32 supported{};
    require(vkGetPhysicalDeviceSurfaceSupportKHR(physical, family, surface, &supported), "window support");
    if (!supported)
        throw std::runtime_error("queue cannot present to SDL");
    VkFenceCreateInfo fence{VK_STRUCTURE_TYPE_FENCE_CREATE_INFO};
    require(vkCreateFence(device, &fence, nullptr, &acquired), "window fence");
    int x = 0, y = 0;
    SDL_Vulkan_GetDrawableSize(window, &x, &y);
    if (x > 0 && y > 0)
        create({unsigned(x), unsigned(y)});
}
void SolarWindow::Impl::destroy() {
    if (queue)
        vkQueueWaitIdle(queue);
    for (auto& dst : targets)
        vkDestroySemaphore(device, dst.finished, nullptr);
    targets.clear();
    if (pool)
        vkDestroyCommandPool(device, pool, nullptr);
    if (chain)
        vkDestroySwapchainKHR(device, chain, nullptr);
    pool = {};
    chain = {};
}
SolarWindow::Impl::~Impl() {
    destroy();
    if (acquired)
        vkDestroyFence(device, acquired, nullptr);
    if (surface)
        vkDestroySurfaceKHR(instance, surface, nullptr);
}

void SolarWindow::Impl::create(VkExtent2D size) {
    destroy();
    drawable = size;
    VkSurfaceCapabilitiesKHR caps{};
    require(vkGetPhysicalDeviceSurfaceCapabilitiesKHR(physical, surface, &caps), "window limits");
    if (!(caps.supportedUsageFlags & VK_IMAGE_USAGE_TRANSFER_DST_BIT))
        throw std::runtime_error("window cannot receive a blit");
    extent = caps.currentExtent;
    if (extent.width == ~0u) {
        extent.width = std::clamp(size.width, caps.minImageExtent.width, caps.maxImageExtent.width);
        extent.height = std::clamp(size.height, caps.minImageExtent.height, caps.maxImageExtent.height);
    }
    if (extent.width == 0 || extent.height == 0)
        return;

    uint32_t n = 0;
    require(vkGetPhysicalDeviceSurfaceFormatsKHR(physical, surface, &n, nullptr), "window formats");
    std::vector<VkSurfaceFormatKHR> formats(n);
    require(vkGetPhysicalDeviceSurfaceFormatsKHR(physical, surface, &n, formats.data()), "window formats");
    // SDR already carries an sRGB curve. Select UNORM to avoid a second
    // transfer function. Linear scRGB must reach an FP16 surface unclamped.
    auto chosen = std::find_if(formats.begin(), formats.end(), [&](auto f) {
        if (scrgb) {
            if (f.colorSpace != VK_COLOR_SPACE_EXTENDED_SRGB_LINEAR_EXT ||
                f.format != VK_FORMAT_R16G16B16A16_SFLOAT)
                return false;
        } else if (f.colorSpace != VK_COLOR_SPACE_SRGB_NONLINEAR_KHR ||
                   (f.format != VK_FORMAT_B8G8R8A8_UNORM && f.format != VK_FORMAT_R8G8B8A8_UNORM))
            return false;
        VkFormatProperties props{};
        vkGetPhysicalDeviceFormatProperties(physical, f.format, &props);
        return (props.optimalTilingFeatures & VK_FORMAT_FEATURE_BLIT_DST_BIT) != 0;
    });
    if (chosen == formats.end())
        throw std::runtime_error(scrgb ? "no scRGB window format, omit --scrgb for SDR"
                                       : "no SDR window format");
    require(vkGetPhysicalDeviceSurfacePresentModesKHR(physical, surface, &n, nullptr), "present modes");
    std::vector<VkPresentModeKHR> modes(n);
    require(vkGetPhysicalDeviceSurfacePresentModesKHR(physical, surface, &n, modes.data()), "present modes");
    VkSwapchainCreateInfoKHR sc{VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR};
    sc.surface = surface;
    sc.imageExtent = extent;
    sc.imageFormat = chosen->format;
    sc.imageColorSpace = chosen->colorSpace;
    sc.imageUsage = VK_IMAGE_USAGE_TRANSFER_DST_BIT;
    sc.imageArrayLayers = 1;
    sc.minImageCount = std::max(caps.minImageCount, 3u);
    if (caps.maxImageCount)
        sc.minImageCount = std::min(sc.minImageCount, caps.maxImageCount);
    sc.preTransform = caps.currentTransform;
    sc.compositeAlpha =
        VkCompositeAlphaFlagBitsKHR(caps.supportedCompositeAlpha & -caps.supportedCompositeAlpha);
    bool mailbox = std::find(modes.begin(), modes.end(), VK_PRESENT_MODE_MAILBOX_KHR) != modes.end();
    sc.presentMode = mailbox ? VK_PRESENT_MODE_MAILBOX_KHR : VK_PRESENT_MODE_FIFO_KHR;
    sc.clipped = VK_TRUE;
    require(vkCreateSwapchainKHR(device, &sc, nullptr, &chain), "window swapchain");
    require(vkGetSwapchainImagesKHR(device, chain, &n, nullptr), "window images");
    std::vector<VkImage> images(n);
    require(vkGetSwapchainImagesKHR(device, chain, &n, images.data()), "window images");
    VkCommandPoolCreateInfo pc{VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO};
    pc.queueFamilyIndex = family;
    pc.flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT;
    require(vkCreateCommandPool(device, &pc, nullptr, &pool), "window command pool");
    VkCommandBufferAllocateInfo ca{VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO};
    ca.commandPool = pool;
    ca.commandBufferCount = 1;
    VkSemaphoreCreateInfo sem{VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO};
    targets.resize(n);
    for (size_t i = 0; i < n; i++) {
        targets[i].image = images[i];
        require(vkAllocateCommandBuffers(device, &ca, &targets[i].command), "window command");
        require(vkCreateSemaphore(device, &sem, nullptr, &targets[i].finished), "window semaphore");
    }
}

void SolarWindow::Impl::record(const Destination& dst, VkImage src) {
    auto cmd = dst.command;
    require(vkResetCommandBuffer(cmd, 0), "window reset");
    VkCommandBufferBeginInfo bi{VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
    bi.flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT;
    require(vkBeginCommandBuffer(cmd, &bi), "window begin");
    VkImageMemoryBarrier barrier{VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER};
    barrier.srcQueueFamilyIndex = barrier.dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED;
    barrier.image = dst.image;
    barrier.subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1};
    barrier.newLayout = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL;
    barrier.dstAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT;
    constexpr auto transfer = VK_PIPELINE_STAGE_TRANSFER_BIT;
    vkCmdPipelineBarrier(cmd, VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, transfer, 0, 0, nullptr, 0, nullptr, 1,
                         &barrier);
    barrier.oldLayout = barrier.newLayout;
    barrier.srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT;
    auto box = fit(extent.width, extent.height);
    if (box.extent.width != extent.width || box.extent.height != extent.height) {
        VkClearColorValue black{{0, 0, 0, 1}};
        vkCmdClearColorImage(cmd, dst.image, barrier.newLayout, &black, 1, &barrier.subresourceRange);
        vkCmdPipelineBarrier(cmd, transfer, transfer, 0, 0, nullptr, 0, nullptr, 1, &barrier);
    }
    VkImageBlit rect{};
    rect.srcSubresource = rect.dstSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1};
    rect.srcOffsets[1] = {int(width), int(width * 9 / 16), 1};
    rect.dstOffsets[0] = {box.offset.x, box.offset.y, 0};
    rect.dstOffsets[1] = {box.offset.x + int(box.extent.width), box.offset.y + int(box.extent.height), 1};
    vkCmdBlitImage(cmd, src, VK_IMAGE_LAYOUT_GENERAL, dst.image, barrier.newLayout, 1, &rect,
                   VK_FILTER_LINEAR);
    barrier.newLayout = VK_IMAGE_LAYOUT_PRESENT_SRC_KHR;
    barrier.dstAccessMask = 0;
    vkCmdPipelineBarrier(cmd, transfer, VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, 0, 0, nullptr, 0, nullptr, 1,
                         &barrier);
    require(vkEndCommandBuffer(cmd), "window end");
}

void SolarWindow::Impl::show(VkImage src) {
    int w = 0, h = 0;
    SDL_Vulkan_GetDrawableSize(window, &w, &h);
    if (w <= 0 || h <= 0)
        return;
    if (!chain || drawable.width != unsigned(w) || drawable.height != unsigned(h))
        create({unsigned(w), unsigned(h)});
    if (!chain)
        return;
    uint32_t index = 0;
    auto result = vkAcquireNextImageKHR(device, chain, 100000000, VK_NULL_HANDLE, acquired, &index);
    if (result == VK_ERROR_OUT_OF_DATE_KHR) {
        destroy();
        return;
    }
    if (result == VK_TIMEOUT || result == VK_NOT_READY)
        return;
    if (result != VK_SUBOPTIMAL_KHR)
        require(result, "acquire window image");
    // Reacquiring an image also retires the presentation engine's previous
    // wait on its semaphore. Reuse the command buffer with the same lifetime.
    require(vkWaitForFences(device, 1, &acquired, VK_TRUE, 1000000000ull), "acquire fence");
    require(vkResetFences(device, 1, &acquired), "reset acquire fence");
    auto& dst = targets.at(index);
    record(dst, src);
    VkSubmitInfo draw{VK_STRUCTURE_TYPE_SUBMIT_INFO};
    draw.commandBufferCount = 1;
    draw.pCommandBuffers = &dst.command;
    draw.signalSemaphoreCount = 1;
    draw.pSignalSemaphores = &dst.finished;
    require(vkQueueSubmit(queue, 1, &draw, VK_NULL_HANDLE), "submit window image");
    VkPresentInfoKHR present{VK_STRUCTURE_TYPE_PRESENT_INFO_KHR};
    present.waitSemaphoreCount = 1;
    present.pWaitSemaphores = &dst.finished;
    present.swapchainCount = 1;
    present.pSwapchains = &chain;
    present.pImageIndices = &index;
    result = vkQueuePresentKHR(queue, &present);
    if (result == VK_ERROR_OUT_OF_DATE_KHR || result == VK_SUBOPTIMAL_KHR)
        destroy();
    else
        require(result, "present window image");
}
SolarWindow::SolarWindow(SDL_Window* w, SolarDevice device, unsigned size, bool scrgb)
    : view(std::make_unique<Impl>()) {
    view->scrgb = scrgb;
    view->open(w, device, size);
}
SolarWindow::~SolarWindow() = default;
void SolarWindow::blit(uint64_t image) {
    view->show(reinterpret_cast<VkImage>(image));
}
Vec SolarWindow::pointer(int x, int y) const {
    int w = 0, h = 0;
    SDL_GetWindowSize(view->window, &w, &h);
    auto box = fit(std::max(1, w), std::max(1, h));
    return {(x - box.offset.x) * 1280.f / box.extent.width, (y - box.offset.y) * 720.f / box.extent.height};
}
