// Preloaded into KWin with window-title.c: lets KWin pass an app's picture (a video in Chrome) straight on to the Mac instead of drawing it
// once more, which costs about as much power as the rest of playing it. KWin does so by itself, but not for a picture that comes with a
// colour profile when its own screen takes none: OrbStack's doesn't, and Chrome puts plain sRGB on everything. So apps don't see KWin's
// colour profiles (wp_color_manager_v1) either: they turn their colours into sRGB themselves, all that this screen shows.
// Since 2.3.0 OrbStack does take some, but only by name: too few for KWin, which needs gamma 2.2 and its own primaries.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdint.h>
#include <string.h>
#include <time.h>
#include <wayland-server-core.h>
#include "../handover.h"

static wl_display_global_filter_func_t kwins;

static bool offered(const struct wl_client *c, const struct wl_global *g, void *data) {
    if (!strcmp(wl_global_get_interface(g)->name, "wp_color_manager_v1")) return false;
    return kwins(c, g, data);
}
void wl_display_set_global_filter(struct wl_display *d, wl_display_global_filter_func_t filter, void *data) {
    kwins = filter;
    ((void (*)(struct wl_display *, wl_display_global_filter_func_t, void *))dlsym(RTLD_NEXT, __func__))(d, filter ? offered : filter, data);
}

// A video that an app passes on undecoded in colour (NV12, P010) came out red: Mesa's zink lists these formats but no layouts for them, and
// KWin then takes them for plain RGB and shows the brightness alone. Say what is so: plain rows, and only through the driver's own conversion.
typedef void (*fn)(void);
extern fn (*epoxy_eglGetProcAddress)(const char *) __attribute__((weak));
typedef unsigned (*layouts_fn)(void *, int32_t, int32_t, uint64_t *, unsigned *, int32_t *);
static fn (*egls)(const char *);
static layouts_fn egls_layouts;

static unsigned layouts(void *d, int32_t format, int32_t max, uint64_t *layout, unsigned *only_external, int32_t *n) {
    unsigned ok = egls_layouts(d, format, max, layout, only_external, n);
    if (ok && !*n && (format == 0x3231564e /* NV12 */ || format == 0x30313050 /* P010 */)) {
        *n = 1;
        if (max > 0) { layout[0] = 0; only_external[0] = 1; }
    }
    return ok;
}
static fn egl(const char *name) {
    fn f = egls(name);
    if (!f || strcmp(name, "eglQueryDmaBufModifiersEXT")) return f;
    egls_layouts = (layouts_fn)f;
    return (fn)layouts;
}
__attribute__((constructor)) static void hook(void) {
    if (!&epoxy_eglGetProcAddress) return; // not KWin
    epoxy_eglGetProcAddress("eglQueryDmaBufModifiersEXT"); // the first call makes epoxy look the real one up
    egls = epoxy_eglGetProcAddress;
    epoxy_eglGetProcAddress = egl;
}

// KWin starts each picture as late as it dares: as long before the Mac takes it as the last ones took to draw, and a margin. That margin it
// gets from OrbStack's answers whenever two of them come in the right order, and then keeps: anything from -3 to 18 ms, nearly a whole refresh.
// A picture passed on takes no time to draw, so within half a minute it started 1 ms before the Mac looks. Every third one came too late, and a
// video at 60 pictures a second showed 40. With 4 ms it is 7 ms ahead. KWin::RenderLoop::setPresentationSafetyMargin(std::chrono::nanoseconds)
void _ZN4KWin10RenderLoop27setPresentationSafetyMarginENSt6chrono8durationIlSt5ratioILl1ELl1000000000EEEE(void *self, int64_t theirs) {
    static void (*set)(void *, int64_t);
    (void)theirs;
    if (!set) set = (void (*)(void *, int64_t))dlsym(RTLD_NEXT, __func__);
    set(self, 4000000);
}

// KWin asks for a full-screen app's own picture before each of its own. Without one it paints. KWin::ItemView::scanoutCandidate() const
extern double hidden_beat;             // hidden.c
extern void *_ZNK4KWin11SurfaceItem6bufferEv(const void *) __attribute__((weak));
static int painting;
static double handed;                  // when a picture was last handed over, ms
static double ms(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1e3 + t.tv_nsec / 1e6; }
static void hand_over(int on) { painting = !on; }
void *_ZNK4KWin8ItemView16scanoutCandidateEv(const void *self) {
    static void *(*theirs)(const void *), *last, *was;
    if (!theirs) theirs = (void *(*)(const void *))dlsym(RTLD_NEXT, __func__);
    void *app = theirs(self), *picture = app ? _ZNK4KWin11SurfaceItem6bufferEv(app) : 0;
    if (!picture) return app;
    if (app != was) { was = app; state = HANDING; hand_over(1); }
    if (picture != last) {             // not when only the mouse moved
        last = picture;
        on_picture(ms(), hidden_beat, !painting);
    }
    if (painting) return 0;
    handed = ms();
    return app;
}
// How long KWin thinks its next picture takes to draw: what the last ones took, forgotten over some ten seconds. None is drawn while they are
// handed over, yet on its way down that guess had KWin start just as Chrome's picture came: 40 a second instead of 60, for two or three
// seconds, soon after each video went full screen. So then it is KWin's own least, 2 ms. KWin::RenderJournal::result() const
int64_t _ZNK4KWin13RenderJournal6resultEv(const void *self) {
    static int64_t (*theirs)(const void *);
    if (!theirs) theirs = (int64_t (*)(const void *))dlsym(RTLD_NEXT, __func__);
    return ms() - handed < 100 ? 2000000 : theirs(self);
}
