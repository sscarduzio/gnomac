// In krunkit: memory of one agreed size is an IOSurface's own, so what Linux's GPU work draws there, a Mac window can show as it is
#import <Foundation/Foundation.h>
#import <IOSurface/IOSurface.h>
#include <vulkan/vulkan.h>
#include <Hypervisor/Hypervisor.h>
#define SIZE 8306688ull // 1920x1080x4, whole 16 KB pages
#define SAY(...) do { FILE *f = fopen(getenv("SHARE_LOG"), "a"); fprintf(f, __VA_ARGS__); fclose(f); } while (0)
static void *mine[64]; static int n;
static VkResult alloc(VkDevice d, const VkMemoryAllocateInfo *i, const VkAllocationCallbacks *a, VkDeviceMemory *m) {
    if (i->allocationSize > 4000000) SAY("asked for %llu\n", i->allocationSize);
    if (i->allocationSize != SIZE || n == 64) return vkAllocateMemory(d, i, a, m);
    IOSurfaceRef s = IOSurfaceCreate((CFDictionaryRef)@{(id)kIOSurfaceWidth: @1920, (id)kIOSurfaceHeight: @1080, (id)kIOSurfaceBytesPerElement: @4,
        (id)kIOSurfaceBytesPerRow: @7680, (id)kIOSurfaceAllocSize: @(SIZE), (id)kIOSurfacePixelFormat: @((unsigned)'BGRA'), @"IOSurfaceIsGlobal": @YES});
    void *p = IOSurfaceGetBaseAddress(s);
    VkImportMemoryHostPointerInfoEXT h = {VK_STRUCTURE_TYPE_IMPORT_MEMORY_HOST_POINTER_INFO_EXT, NULL, VK_EXTERNAL_MEMORY_HANDLE_TYPE_HOST_ALLOCATION_BIT_EXT, p};
    VkMemoryAllocateInfo c = {VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, &h, SIZE, i->memoryTypeIndex};
    VkResult r = vkAllocateMemory(d, &c, a, m); void *q = NULL; VkResult r2 = vkMapMemory(d, *m, 0, VK_WHOLE_SIZE, 0, &q); if (!r2) vkUnmapMemory(d, *m);
    mine[n++] = p; SAY("surface %u base %p aligned %d alloc %d mapped-same %d\n", IOSurfaceGetID(s), p, ((uintptr_t)p & 16383) == 0, r, p == q);
    return r;
}
static hv_return_t map(void *p, hv_ipa_t g, size_t z, hv_memory_flags_t f) {
    hv_return_t r = hv_vm_map(p, g, z, f);
    for (int i = 0; i < n; i++) if (p == mine[i]) SAY("into Linux: base %p size %zu -> %d\n", p, z, r);
    return r;
}
static PFN_vkVoidFunction dproc(VkDevice d, const char *s) { return strcmp(s, "vkAllocateMemory") ? vkGetDeviceProcAddr(d, s) : (PFN_vkVoidFunction)alloc; }
__attribute__((used, section("__DATA,__interpose"))) static struct { const void *a, *b; } swap[] = {{alloc, vkAllocateMemory}, {map, hv_vm_map}, {dproc, vkGetDeviceProcAddr}};
