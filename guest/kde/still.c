// Preloaded into KWin: draws again only what changed. In a window, KWin 6.8 paints its whole screen anew for every frame, even a blinking cursor's: it
// does so when its colours change, and remembers having done it only for a host that takes any colour profile (m_previousColor in its
// wayland_layer.cpp and wayland_egl_backend.cpp), which OrbStack is not. That memory stays empty, and two empty ones count as equal: so the
// layer's colours are taken away just before KWin compares them, and are back before anything reads them. Only for the KWin this was read in.
// ponytail: `from` is never cleared when a layer goes; in a window the layers live as long as KWin does.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <limits.h>
#include <stdlib.h>
#include <string.h>

struct shared { void *it, *count; };  // a std::shared_ptr
extern struct shared *_ZNK4KWin11OutputLayer16colorDescriptionEv(const void *) __attribute__((weak));
static struct shared taken, *from;

static void colours_back(void) {
    if (from) *from = taken;
    from = 0;
}

static int known(void) {
    static int yes = -1;
    Dl_info in;
    char file[PATH_MAX];
    if (yes < 0) yes = _ZNK4KWin11OutputLayer16colorDescriptionEv && dladdr((void *)_ZNK4KWin11OutputLayer16colorDescriptionEv, &in) && realpath(in.dli_fname, file) && strstr(file, "libkwin.so.6.8.");
    return yes;
}

// KWin::OutputLayer::resetRepaints(): the last thing before a layer is drawn
void _ZN4KWin11OutputLayer13resetRepaintsEv(void *self) {
    static void (*reset)(void *);
    if (!reset) reset = (void (*)(void *))dlsym(RTLD_NEXT, __func__);
    colours_back();
    reset(self);
    if (!known()) return;
    from = _ZNK4KWin11OutputLayer16colorDescriptionEv(self);
    taken = *from;
    *from = (struct shared){ 0, 0 };
}

// KWin::OutputLayer::setColor(): new colours come after the old ones are back, or those would replace them
void _ZN4KWin11OutputLayer8setColorERKSt10shared_ptrINS_16ColorDescriptionEENS_15RenderingIntentERKNS_13ColorPipelineE(
    void *self, const struct shared *colours, int intent, const void *pipeline) {
    static void (*set)(void *, const struct shared *, int, const void *);
    if (!set) set = (void (*)(void *, const struct shared *, int, const void *))dlsym(RTLD_NEXT, __func__);
    colours_back();
    set(self, colours, intent, pipeline);
}

// KWin::RenderTarget::RenderTarget(GLFramebuffer *, const std::shared_ptr<ColorDescription> &): the first thing after the comparison
void _ZN4KWin12RenderTargetC1EPNS_13GLFramebufferERKSt10shared_ptrINS_16ColorDescriptionEE(void *self, void *buffer, const struct shared *colours) {
    static void (*make)(void *, void *, const struct shared *);
    if (!make) make = (void (*)(void *, void *, const struct shared *))dlsym(RTLD_NEXT, __func__);
    colours_back();
    make(self, buffer, colours);
}
