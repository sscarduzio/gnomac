/* VK_LAYER_ORB_no_uint8_index: hide 8-bit index buffer support on OrbStack's Venus GPU.
 *
 * OrbStack's host renderer (Vulkan -> Metal) advertises indexTypeUint8 but draws nothing for
 * vkCmdBindIndexBuffer(..., VK_INDEX_TYPE_UINT8). zink uses the native path whenever
 * VK_{KHR,EXT}_index_type_uint8 is enumerated and indexTypeUint8 is set, so GNOME Shell / Cogl text
 * (glDrawElements GL_UNSIGNED_BYTE) vanishes. With both hidden, zink converts ubyte indices to ushort.
 *
 * With ORB_NO_RGB10=1 (KWin, see kde/kwin.conf) it also hides the 10-bit format A2B10G10R10 (DRM AB30): OrbStack
 * offers it to Wayland clients but shows it with red and blue swapped, and KWin prefers it to the 8-bit ones.
 *
 * Applies only to devices whose name contains "OrbStack" (ORB_FIX_UINT8_ALL=1: every device).
 * Disable with ORB_FIX_UINT8_DISABLE=1 (implicit-layer disable_environment). See build/zink-venus-bug.md. */
#include <vulkan/vk_layer.h>
#include <vulkan/vulkan.h>
#include <pthread.h>
#include <stdlib.h>
#include <string.h>

#define LAYER_NAME "VK_LAYER_ORB_no_uint8_index"
#define EXPORT __attribute__((visibility("default")))
#define MAXH 64

static void *key(const void *h) { return *(void *const *)h; } /* loader dispatch pointer */

/* Instances and their physical devices share a dispatch key; so do devices and their queues/cmd bufs. */
static struct inst {
  void *k;
  PFN_vkGetInstanceProcAddr gipa;
  PFN_vkDestroyInstance destroy;
  PFN_vkEnumerateDeviceExtensionProperties enum_dev_ext;
  PFN_vkGetPhysicalDeviceProperties props;
  PFN_vkGetPhysicalDeviceFeatures2 feats2, feats2khr;
  PFN_vkGetPhysicalDeviceFormatProperties fmt;
  PFN_vkGetPhysicalDeviceFormatProperties2 fmt2, fmt2khr;
  PFN_vkCreateDevice create_device;
} insts[MAXH];
static struct dev { void *k; PFN_vkGetDeviceProcAddr gdpa; PFN_vkDestroyDevice destroy; } devs[MAXH];
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;

static struct inst *find_inst(const void *h) {
  void *k = key(h);
  for (int i = 0; i < MAXH; i++) if (insts[i].k == k) return &insts[i];
  return NULL;
}
static struct dev *find_dev(const void *h) {
  void *k = key(h);
  for (int i = 0; i < MAXH; i++) if (devs[i].k == k) return &devs[i];
  return NULL;
}

static int applies(struct inst *in, VkPhysicalDevice pd) {
  const char *all = getenv("ORB_FIX_UINT8_ALL");
  if (all && *all == '1') return 1;
  VkPhysicalDeviceProperties p;
  in->props(pd, &p);
  return strstr(p.deviceName, "OrbStack") != NULL;
}

static int is_uint8_ext(const char *n) {
  return !strcmp(n, VK_KHR_INDEX_TYPE_UINT8_EXTENSION_NAME) || !strcmp(n, VK_EXT_INDEX_TYPE_UINT8_EXTENSION_NAME);
}

static VKAPI_ATTR VkResult VKAPI_CALL EnumerateDeviceExtensionProperties(VkPhysicalDevice pd, const char *layer,
                                                                         uint32_t *count, VkExtensionProperties *out) {
  if (layer && !strcmp(layer, LAYER_NAME)) { *count = 0; return VK_SUCCESS; }
  struct inst *in = find_inst(pd);
  if (!applies(in, pd)) return in->enum_dev_ext(pd, layer, count, out);
  uint32_t n = 0;
  VkResult r = in->enum_dev_ext(pd, layer, &n, NULL);
  if (r != VK_SUCCESS) return r;
  VkExtensionProperties *all = calloc(n ? n : 1, sizeof *all);
  r = in->enum_dev_ext(pd, layer, &n, all);
  if (r < 0) { free(all); return r; }
  uint32_t m = 0;
  for (uint32_t i = 0; i < n; i++) if (!is_uint8_ext(all[i].extensionName)) all[m++] = all[i];
  if (!out) { *count = m; r = VK_SUCCESS; }
  else {
    uint32_t c = *count < m ? *count : m;
    memcpy(out, all, c * sizeof *all);
    r = c < m ? VK_INCOMPLETE : VK_SUCCESS;
    *count = c;
  }
  free(all);
  return r;
}

static void clear_uint8(VkPhysicalDeviceFeatures2 *f) {
  for (VkBaseOutStructure *s = (VkBaseOutStructure *)f->pNext; s; s = s->pNext) {
    if (s->sType == VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_INDEX_TYPE_UINT8_FEATURES)
      ((VkPhysicalDeviceIndexTypeUint8Features *)s)->indexTypeUint8 = VK_FALSE;
    else if (s->sType == VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_4_FEATURES)
      ((VkPhysicalDeviceVulkan14Features *)s)->indexTypeUint8 = VK_FALSE;
  }
}
static VKAPI_ATTR void VKAPI_CALL GetPhysicalDeviceFeatures2(VkPhysicalDevice pd, VkPhysicalDeviceFeatures2 *f) {
  struct inst *in = find_inst(pd);
  in->feats2(pd, f);
  if (applies(in, pd)) clear_uint8(f);
}
static VKAPI_ATTR void VKAPI_CALL GetPhysicalDeviceFeatures2KHR(VkPhysicalDevice pd, VkPhysicalDeviceFeatures2 *f) {
  struct inst *in = find_inst(pd);
  (in->feats2khr ? in->feats2khr : in->feats2)(pd, f);
  if (applies(in, pd)) clear_uint8(f);
}

static int hidden(struct inst *in, VkPhysicalDevice pd, VkFormat f) {
  const char *on = getenv("ORB_NO_RGB10");
  return on && *on == '1' && f == VK_FORMAT_A2B10G10R10_UNORM_PACK32 && applies(in, pd);
}
static VKAPI_ATTR void VKAPI_CALL GetFormatProperties(VkPhysicalDevice pd, VkFormat f, VkFormatProperties *p) {
  struct inst *in = find_inst(pd);
  in->fmt(pd, f, p);
  if (hidden(in, pd, f)) memset(p, 0, sizeof *p);
}
static void clear_format(VkFormatProperties2 *p) {
  memset(&p->formatProperties, 0, sizeof p->formatProperties);
  for (VkBaseOutStructure *s = (VkBaseOutStructure *)p->pNext; s; s = s->pNext) {
    if (s->sType == VK_STRUCTURE_TYPE_FORMAT_PROPERTIES_3) {
      VkFormatProperties3 *q = (VkFormatProperties3 *)s;
      q->linearTilingFeatures = q->optimalTilingFeatures = q->bufferFeatures = 0;
    } else if (s->sType == VK_STRUCTURE_TYPE_DRM_FORMAT_MODIFIER_PROPERTIES_LIST_EXT)
      ((VkDrmFormatModifierPropertiesListEXT *)s)->drmFormatModifierCount = 0;
    else if (s->sType == VK_STRUCTURE_TYPE_DRM_FORMAT_MODIFIER_PROPERTIES_LIST_2_EXT)
      ((VkDrmFormatModifierPropertiesList2EXT *)s)->drmFormatModifierCount = 0;
  }
}
static VKAPI_ATTR void VKAPI_CALL GetFormatProperties2(VkPhysicalDevice pd, VkFormat f, VkFormatProperties2 *p) {
  struct inst *in = find_inst(pd);
  in->fmt2(pd, f, p);
  if (hidden(in, pd, f)) clear_format(p);
}
static VKAPI_ATTR void VKAPI_CALL GetFormatProperties2KHR(VkPhysicalDevice pd, VkFormat f, VkFormatProperties2 *p) {
  struct inst *in = find_inst(pd);
  (in->fmt2khr ? in->fmt2khr : in->fmt2)(pd, f, p);
  if (hidden(in, pd, f)) clear_format(p);
}

static VKAPI_ATTR VkResult VKAPI_CALL CreateInstance(const VkInstanceCreateInfo *ci, const VkAllocationCallbacks *a,
                                                     VkInstance *out) {
  VkLayerInstanceCreateInfo *li = (VkLayerInstanceCreateInfo *)ci->pNext;
  while (li && !(li->sType == VK_STRUCTURE_TYPE_LOADER_INSTANCE_CREATE_INFO && li->function == VK_LAYER_LINK_INFO))
    li = (VkLayerInstanceCreateInfo *)li->pNext;
  if (!li) return VK_ERROR_INITIALIZATION_FAILED;
  PFN_vkGetInstanceProcAddr gipa = li->u.pLayerInfo->pfnNextGetInstanceProcAddr;
  li->u.pLayerInfo = li->u.pLayerInfo->pNext;
  PFN_vkCreateInstance create = (PFN_vkCreateInstance)gipa(NULL, "vkCreateInstance");
  VkResult r = create(ci, a, out);
  if (r != VK_SUCCESS) return r;
  pthread_mutex_lock(&lock);
  for (int i = 0; i < MAXH; i++) if (!insts[i].k) {
    struct inst *in = &insts[i];
    VkInstance I = *out;
    in->k = key(I);
    in->gipa = gipa;
    in->destroy = (PFN_vkDestroyInstance)gipa(I, "vkDestroyInstance");
    in->enum_dev_ext = (PFN_vkEnumerateDeviceExtensionProperties)gipa(I, "vkEnumerateDeviceExtensionProperties");
    in->props = (PFN_vkGetPhysicalDeviceProperties)gipa(I, "vkGetPhysicalDeviceProperties");
    in->feats2 = (PFN_vkGetPhysicalDeviceFeatures2)gipa(I, "vkGetPhysicalDeviceFeatures2");
    in->feats2khr = (PFN_vkGetPhysicalDeviceFeatures2)gipa(I, "vkGetPhysicalDeviceFeatures2KHR");
    if (!in->feats2) in->feats2 = in->feats2khr;
    in->fmt = (PFN_vkGetPhysicalDeviceFormatProperties)gipa(I, "vkGetPhysicalDeviceFormatProperties");
    in->fmt2 = (PFN_vkGetPhysicalDeviceFormatProperties2)gipa(I, "vkGetPhysicalDeviceFormatProperties2");
    in->fmt2khr = (PFN_vkGetPhysicalDeviceFormatProperties2)gipa(I, "vkGetPhysicalDeviceFormatProperties2KHR");
    if (!in->fmt2) in->fmt2 = in->fmt2khr;
    in->create_device = (PFN_vkCreateDevice)gipa(I, "vkCreateDevice");
    break;
  }
  pthread_mutex_unlock(&lock);
  return VK_SUCCESS;
}

static VKAPI_ATTR void VKAPI_CALL DestroyInstance(VkInstance I, const VkAllocationCallbacks *a) {
  struct inst *in = find_inst(I);
  PFN_vkDestroyInstance d = in->destroy;
  pthread_mutex_lock(&lock); memset(in, 0, sizeof *in); pthread_mutex_unlock(&lock);
  d(I, a);
}

static VKAPI_ATTR VkResult VKAPI_CALL CreateDevice(VkPhysicalDevice pd, const VkDeviceCreateInfo *ci,
                                                   const VkAllocationCallbacks *a, VkDevice *out) {
  VkLayerDeviceCreateInfo *li = (VkLayerDeviceCreateInfo *)ci->pNext;
  while (li && !(li->sType == VK_STRUCTURE_TYPE_LOADER_DEVICE_CREATE_INFO && li->function == VK_LAYER_LINK_INFO))
    li = (VkLayerDeviceCreateInfo *)li->pNext;
  if (!li) return VK_ERROR_INITIALIZATION_FAILED;
  PFN_vkGetInstanceProcAddr gipa = li->u.pLayerInfo->pfnNextGetInstanceProcAddr;
  PFN_vkGetDeviceProcAddr gdpa = li->u.pLayerInfo->pfnNextGetDeviceProcAddr;
  li->u.pLayerInfo = li->u.pLayerInfo->pNext;
  PFN_vkCreateDevice create = (PFN_vkCreateDevice)gipa(NULL, "vkCreateDevice");
  if (!create) create = find_inst(pd)->create_device;
  VkResult r = create(pd, ci, a, out);
  if (r != VK_SUCCESS) return r;
  pthread_mutex_lock(&lock);
  for (int i = 0; i < MAXH; i++) if (!devs[i].k) {
    devs[i].k = key(*out);
    devs[i].gdpa = gdpa;
    devs[i].destroy = (PFN_vkDestroyDevice)gdpa(*out, "vkDestroyDevice");
    break;
  }
  pthread_mutex_unlock(&lock);
  return VK_SUCCESS;
}

static VKAPI_ATTR void VKAPI_CALL DestroyDevice(VkDevice d, const VkAllocationCallbacks *a) {
  struct dev *dv = find_dev(d);
  PFN_vkDestroyDevice f = dv->destroy;
  pthread_mutex_lock(&lock); memset(dv, 0, sizeof *dv); pthread_mutex_unlock(&lock);
  f(d, a);
}

EXPORT VKAPI_ATTR PFN_vkVoidFunction VKAPI_CALL orb_GetDeviceProcAddr(VkDevice d, const char *n) {
  if (!strcmp(n, "vkGetDeviceProcAddr")) return (PFN_vkVoidFunction)orb_GetDeviceProcAddr;
  if (!strcmp(n, "vkDestroyDevice")) return (PFN_vkVoidFunction)DestroyDevice;
  struct dev *dv = find_dev(d);
  return dv ? dv->gdpa(d, n) : NULL;
}

EXPORT VKAPI_ATTR PFN_vkVoidFunction VKAPI_CALL orb_GetInstanceProcAddr(VkInstance I, const char *n) {
#define X(name, fn) if (!strcmp(n, name)) return (PFN_vkVoidFunction)fn
  X("vkGetInstanceProcAddr", orb_GetInstanceProcAddr);
  X("vkGetDeviceProcAddr", orb_GetDeviceProcAddr);
  X("vkCreateInstance", CreateInstance);
  X("vkDestroyInstance", DestroyInstance);
  X("vkCreateDevice", CreateDevice);
  X("vkDestroyDevice", DestroyDevice);
  X("vkEnumerateDeviceExtensionProperties", EnumerateDeviceExtensionProperties);
  X("vkGetPhysicalDeviceFeatures2", GetPhysicalDeviceFeatures2);
  X("vkGetPhysicalDeviceFeatures2KHR", GetPhysicalDeviceFeatures2KHR);
  X("vkGetPhysicalDeviceFormatProperties", GetFormatProperties);
  X("vkGetPhysicalDeviceFormatProperties2", GetFormatProperties2);
  X("vkGetPhysicalDeviceFormatProperties2KHR", GetFormatProperties2KHR);
#undef X
  if (!I) return NULL;
  struct inst *in = find_inst(I);
  return in ? in->gipa(I, n) : NULL;
}

EXPORT VKAPI_ATTR VkResult VKAPI_CALL vkNegotiateLoaderLayerInterfaceVersion(VkNegotiateLayerInterface *v) {
  if (v->loaderLayerInterfaceVersion > 2) v->loaderLayerInterfaceVersion = 2;
  v->pfnGetInstanceProcAddr = orb_GetInstanceProcAddr;
  v->pfnGetDeviceProcAddr = orb_GetDeviceProcAddr;
  v->pfnGetPhysicalDeviceProcAddr = NULL;
  return VK_SUCCESS;
}
