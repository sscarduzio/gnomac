// Preloaded into KWin with window-title.c: passes on what a trackpad's scrolling is. KWin in a window takes only the
// distance from OrbStack's events, not that it was fingers and when they lifted ("TODO: Send discreteDelta and source as
// well" in its wayland_backend.cpp), so apps took every swipe for a mouse wheel: no swipe back in Chrome, no scrolling that
// runs on by itself. If a later KWin says what it is itself, that is left as it is.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdint.h>
#include <string.h>
#include <wayland-client.h>

extern int host_colours;    // through.c
void hidden_release(void);  // hidden.c
void (**hidden_wrap(struct wl_proxy *, void (**)(void), void *))(void);

static const struct wl_pointer_listener *kwins;
static struct wl_pointer_listener ours;
// One frame of events: the source may come after the distance it belongs to
static struct { int moved, stopped, steps; uint32_t time; wl_fixed_t by; } axes[2];
static int source = -1, telling = -1, steps;  // as in the protocol; of the frame, and while KWin is told

static void on_axis(void *d, struct wl_pointer *p, uint32_t time, uint32_t axis, wl_fixed_t by) {
    if (axis > 1 || wl_proxy_get_version((struct wl_proxy *)p) < 5) { kwins->axis(d, p, time, axis, by); return; }  // no frames
    axes[axis].moved = 1; axes[axis].time = time; axes[axis].by += by;
}
static void on_source(void *d, struct wl_pointer *p, uint32_t s) { source = s; kwins->axis_source(d, p, s); }
static void on_stop(void *d, struct wl_pointer *p, uint32_t time, uint32_t axis) {
    if (axis < 2) { axes[axis].stopped = 1; axes[axis].time = time; }
    kwins->axis_stop(d, p, time, axis);
}
static void on_steps(void *d, struct wl_pointer *p, uint32_t axis, int32_t n) {
    if (axis < 2) axes[axis].steps += n;
    kwins->axis_discrete(d, p, axis, n);
}
static void on_frame(void *d, struct wl_pointer *p) {
    hidden_release();
    for (int i = 0; i < 2; i++) {
        telling = source; steps = axes[i].steps;
        if (axes[i].moved) kwins->axis(d, p, axes[i].time, i, axes[i].by);
        if (axes[i].stopped) { telling = WL_POINTER_AXIS_SOURCE_FINGER; kwins->axis(d, p, axes[i].time, i, 0); }  // KWin's word for lifted: 0
    }
    memset(axes, 0, sizeof axes);
    source = telling = -1;
    kwins->frame(d, p);
}

int wl_proxy_add_listener(struct wl_proxy *p, void (**listener)(void), void *data) {
    static int (*add)(struct wl_proxy *, void (**)(void), void *);
    if (!add) add = (int (*)(struct wl_proxy *, void (**)(void), void *))dlsym(RTLD_NEXT, "wl_proxy_add_listener");
    if (!strcmp(wl_proxy_get_class(p), "wp_color_manager_v1")) host_colours = 1;
    if (!strcmp(wl_proxy_get_class(p), "wl_pointer") && (!kwins || kwins == (void *)listener)) {
        kwins = (void *)listener;
        // as many entries as a version 7 pointer has, the most KWin asks for
        ours.enter = kwins->enter; ours.leave = kwins->leave; ours.motion = kwins->motion; ours.button = kwins->button;
        ours.axis = on_axis; ours.frame = on_frame; ours.axis_source = on_source; ours.axis_stop = on_stop; ours.axis_discrete = on_steps;
        listener = (void (**)(void))&ours;
    }
    return add(p, hidden_wrap(p, listener, data), data);
}

// KWin::InputDevice::pointerAxisChanged(PointerAxis, qreal delta, qint32 deltaV120, PointerAxisSource, bool inverted, bool autoscroll, microseconds, InputDevice *)
void _ZN4KWin11InputDevice18pointerAxisChangedENS_11PointerAxisEdiNS_17PointerAxisSourceEbbNSt6chrono8durationIlSt5ratioILl1ELl1000000EEEEPS0_(
    void *self, int axis, double by, int v120, int from, _Bool inverted, _Bool autoscroll, int64_t time, void *device) {
    static void (*tell)(void *, int, double, int, int, _Bool, _Bool, int64_t, void *);
    if (!tell) tell = (void (*)(void *, int, double, int, int, _Bool, _Bool, int64_t, void *))dlsym(RTLD_NEXT, __func__);
    if (!from && telling >= 0) {
        from = telling + 1;  // KWin counts from 1: wheel, finger, continuous, wheel tilt
        if (!v120) v120 = steps * 120;
    }
    tell(self, axis, by, v120, from, inverted, autoscroll, time, device);
}
