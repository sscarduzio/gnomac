// Preloaded into KWin with window-title.c: no drawing while its window on the Mac can't be seen (covered, minimized, on another Space, the
// Mac locked). OrbStack then answers each frame with "discarded", and KWin draws the next: 60 a second, each in a new buffer of 20-32 MB,
// all kept until the window closes. So KWin hears "discarded" only when OrbStack asks for a next frame (a frame's callback), which it does
// as soon as the window is seen again. A frame whose own callback came was seen: it is "discarded" when a newer one replaces it, and KWin
// hears that at once.
// Only on OrbStack's display (wayland-0): sway, which the tests use as a screen, also keeps the callback of a frame that changes nothing on
// it, and is waited for in vain. If OrbStack ever does that, Plasma stands still until the mouse moves.
//
// It also sets right the moment a frame was shown. OrbStack (2.3.1) tells it by Linux's raw clock, but it is read by the one that is kept
// right (CLOCK_MONOTONIC), and the two drift apart: 79 ms in 6 hours. KWin waited for moments still to come: 8-15 frames a second.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdint.h>
#include <string.h>
#include <time.h>
#include <wayland-client-core.h>

typedef void (*fn)(void);
static fn *feedback, *callback;        // KWin's own listeners
static void *output;                   // KWin's window: what both are called with. A second one (KWin has no such option here) is left alone
// Its frames under way, oldest first (two at most): the answer, the callback while it is still to come, and whether it was discarded without
// KWin knowing yet
static struct { struct wl_proxy *answer, *next; int held; } f[8];
static int n;
double hidden_beat = 17;               // from one of the display's pictures to the next, ms
static int orbstack;                   // KWin is on OrbStack's display

static void forget(struct wl_proxy *p) {
    for (int i = 0; i < n; i++) {
        if (f[i].next == p) f[i].next = 0;
        if (f[i].answer == p) { memmove(f + i, f + i + 1, (--n - i) * sizeof *f); return; }
    }
}
// Also when the mouse is over the window (scroll.c): it can be seen then, whatever OrbStack said
void hidden_release(void) {
    for (int i = 0; i < n;) {
        struct wl_proxy *p = f[i].answer;
        if (!f[i].held) { i++; continue; }
        forget(p);
        ((void (*)(void *, struct wl_proxy *))feedback[2])(output, p);  // KWin destroys its oldest frame: the list has changed
        i = 0;
    }
}
static void on_sync(void *d, struct wl_proxy *p, void *o) { ((void (*)(void *, struct wl_proxy *, void *))feedback[0])(d, p, o); }
static int64_t clock_ns(clockid_t c) { struct timespec t; clock_gettime(c, &t); return t.tv_sec * 1000000000LL + t.tv_nsec; }
// A moment more than a frame ahead gives the raw clock away. From then on always, so that the beat stays even
static int64_t shown_at(int64_t t, uint32_t every) {
    static int raw;
    int64_t now = clock_ns(CLOCK_MONOTONIC);
    if (t > now + (every ? every : 16666667)) raw = 1;
    return raw ? t - (clock_ns(CLOCK_MONOTONIC_RAW) - now) : t;
}
static void on_presented(void *d, struct wl_proxy *p, uint32_t hi, uint32_t lo, uint32_t ns, uint32_t every, uint32_t shi, uint32_t slo, uint32_t flags) {
    if (every) hidden_beat = every / 1e6;
    int64_t t = shown_at((int64_t)((uint64_t)hi << 32 | lo) * 1000000000 + ns, every);
    hidden_release();  // KWin takes every answer for its oldest frame's: they stay in order
    ((void (*)(void *, struct wl_proxy *, uint32_t, uint32_t, uint32_t, uint32_t, uint32_t, uint32_t, uint32_t))feedback[1])(d, p, t / 1000000000 >> 32, t / 1000000000, t % 1000000000, every, shi, slo, flags);
}
static void on_discarded(void *d, struct wl_proxy *p) {
    for (int i = 0; i < n; i++) if (f[i].answer == p && f[i].next && f[n - 1].next) { f[i].held = 1; return; }
    hidden_release();
    ((void (*)(void *, struct wl_proxy *))feedback[2])(d, p);
}
static void on_done(void *d, struct wl_proxy *p, uint32_t time) {
    forget(p);
    ((void (*)(void *, struct wl_proxy *, uint32_t))callback[0])(d, p, time);
    hidden_release();
}
static fn feedbacks[] = { (fn)on_sync, (fn)on_presented, (fn)on_discarded }, callbacks[] = { (fn)on_done };

// The listener to add in place of `l` (from scroll.c's wl_proxy_add_listener)
fn *hidden_wrap(struct wl_proxy *p, fn *l, void *data) {
    const char *class = wl_proxy_get_class(p);
    if (!orbstack) return l;
    if (!strcmp(class, "wp_presentation_feedback") && (!feedback || feedback == l)) {
        if (!output) output = data;
        if (data == output && n < 8) { feedback = l; f[n].answer = p; f[n].next = 0; f[n++].held = 0; return feedbacks; }
    } else if (output && data == output && !strcmp(class, "wl_callback") && (!callback || callback == l)) {
        callback = l;
        if (n) f[n - 1].next = p;  // KWin asks for both, in this order, with each frame
        return callbacks;
    }
    return l;
}
struct wl_display *wl_display_connect(const char *name) {
    orbstack = name && !strcmp(name, "wayland-0");
    return ((struct wl_display *(*)(const char *))dlsym(RTLD_NEXT, "wl_display_connect"))(name);
}
// KWin destroys both with the frame, or with the window: nothing of them is kept longer
void wl_proxy_destroy(struct wl_proxy *p) {
    static void (*destroy)(struct wl_proxy *);
    if (!destroy) destroy = (void (*)(struct wl_proxy *))dlsym(RTLD_NEXT, "wl_proxy_destroy");
    forget(p);
    destroy(p);
}
