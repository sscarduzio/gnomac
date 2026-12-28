// In Linux: GPU draws a colour that changes and a bar that moves into three pictures in turn; prints which one is ready
#include <vulkan/vulkan.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#define C(x) do { VkResult r = x; if (r) { printf("failed %s: %d\n", #x, r); return 1; } } while (0)
int main(int ac, char **av) { int frames = atoi(av[1]); setvbuf(stdout, 0, _IOLBF, 0);
  VkApplicationInfo ai = {VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_3}; VkInstanceCreateInfo ii = {VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &ai};
  VkInstance in; C(vkCreateInstance(&ii, 0, &in)); uint32_t one = 1; VkPhysicalDevice pd; vkEnumeratePhysicalDevices(in, &one, &pd);
  VkPhysicalDeviceProperties pp; vkGetPhysicalDeviceProperties(pd, &pp); printf("%s\n", pp.deviceName);
  float pr = 1; VkDeviceQueueCreateInfo qi = {VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueCount = 1, .pQueuePriorities = &pr};
  VkPhysicalDeviceVulkan13Features f13 = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES, .dynamicRendering = 1};
  VkDeviceCreateInfo di = {VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .pNext = &f13, .queueCreateInfoCount = 1, .pQueueCreateInfos = &qi}; VkDevice d; C(vkCreateDevice(pd, &di, 0, &d)); VkQueue q; vkGetDeviceQueue(d, 0, 0, &q);
  VkPhysicalDeviceMemoryProperties mp; vkGetPhysicalDeviceMemoryProperties(pd, &mp);
  VkCommandPoolCreateInfo ci = {VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, .flags = 2}; VkCommandPool cp; C(vkCreateCommandPool(d, &ci, 0, &cp));
  VkImage im[3]; VkImageView iv[3]; VkCommandBuffer cb[3]; VkFence fe[3]; unsigned *px[3];
  VkCommandBufferAllocateInfo ca = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, 0, cp, 0, 3}; C(vkAllocateCommandBuffers(d, &ca, cb));
  for (int i = 0; i < 3; i++) {
    VkImageCreateInfo x = {VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, 0, 0, VK_IMAGE_TYPE_2D, VK_FORMAT_B8G8R8A8_UNORM, {1920, 1080, 1}, 1, 1, 1, VK_IMAGE_TILING_LINEAR, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT};
    C(vkCreateImage(d, &x, 0, &im[i])); VkMemoryRequirements r; vkGetImageMemoryRequirements(d, im[i], &r); VkImageSubresource sr = {1, 0, 0}; VkSubresourceLayout la; vkGetImageSubresourceLayout(d, im[i], &sr, &la);
    if (!i) printf("needs %lu, row %lu, types %x\n", r.size, la.rowPitch, r.memoryTypeBits);
    uint32_t t = 0; while (!(r.memoryTypeBits >> t & 1) || (mp.memoryTypes[t].propertyFlags & 6) != 6) if (++t >= mp.memoryTypeCount) { printf("no type\n"); return 1; }
    VkMemoryAllocateInfo m = {VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, 0, 8306688, t}; VkDeviceMemory me; C(vkAllocateMemory(d, &m, 0, &me)); C(vkBindImageMemory(d, im[i], me, 0)); C(vkMapMemory(d, me, 0, VK_WHOLE_SIZE, 0, (void **)&px[i]));
    VkImageViewCreateInfo v = {VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, 0, 0, im[i], VK_IMAGE_VIEW_TYPE_2D, x.format, {0}, {1, 0, 1, 0, 1}}; C(vkCreateImageView(d, &v, 0, &iv[i]));
    VkFenceCreateInfo fi = {VK_STRUCTURE_TYPE_FENCE_CREATE_INFO, .flags = 1}; C(vkCreateFence(d, &fi, 0, &fe[i])); }
  struct timespec next, a, b; clock_gettime(CLOCK_MONOTONIC, &next); double gpu = 0;
  for (int n = 0; n < frames; n++) { int i = n % 3; clock_gettime(CLOCK_MONOTONIC, &a); vkWaitForFences(d, 1, &fe[i], 1, -1); vkResetFences(d, 1, &fe[i]);
    VkCommandBufferBeginInfo bi = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO}; vkBeginCommandBuffer(cb[i], &bi);
    VkImageMemoryBarrier ba = {VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, 0, 0, 0x100, 0, 1, -1, -1, im[i], {1, 0, 1, 0, 1}}; vkCmdPipelineBarrier(cb[i], 1, 0x400, 0, 0, 0, 0, 0, 1, &ba);
    VkRenderingAttachmentInfo at = {VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = iv[i], .imageLayout = 1, .loadOp = 1, .clearValue.color.float32 = {(n % 240) / 240.f, .3, 1 - (n % 240) / 240.f, 1}};
    VkRenderingInfo ri = {VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = {{0, 0}, {1920, 1080}}, .layerCount = 1, .colorAttachmentCount = 1, .pColorAttachments = &at}; vkCmdBeginRendering(cb[i], &ri);
    VkClearAttachment c = {1, 0, {{{1, 1, 1, 1}}}}; VkClearRect rc = {{{n * 8 % 1800 + 8, 200}, {100, 700}}, 0, 1}; vkCmdClearAttachments(cb[i], 1, &c, 1, &rc); vkCmdEndRendering(cb[i]);
    VkMemoryBarrier hb = {VK_STRUCTURE_TYPE_MEMORY_BARRIER, 0, 0x100, 0x2000}; vkCmdPipelineBarrier(cb[i], 0x400, 0x4000, 0, 1, &hb, 0, 0, 0, 0); vkEndCommandBuffer(cb[i]);
    VkSubmitInfo si = {VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb[i]}; C(vkQueueSubmit(q, 1, &si, fe[i])); vkWaitForFences(d, 1, &fe[i], 1, -1);
    clock_gettime(CLOCK_MONOTONIC, &b); gpu += (b.tv_sec - a.tv_sec) * 1e3 + (b.tv_nsec - a.tv_nsec) / 1e6; printf("%d\n", i);
    if (n == 100) printf("pixel read by Linux %08x\n", px[i][0]);
    next.tv_nsec += 16666667; if (next.tv_nsec >= 1000000000) next.tv_nsec -= 1000000000, next.tv_sec++; clock_nanosleep(CLOCK_MONOTONIC, 1, &next, 0); }
  printf("mean ms to draw one %.2f\n", gpu / frames); }
