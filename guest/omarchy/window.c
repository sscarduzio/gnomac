// Preloaded into Hyprland (session.sh): its window on the Mac at the Retina screen's full sharpness, named "Omarchy — <machine>" as the other
// desktops' are, with a title bar, and trackpad scrolling told apart from a mouse wheel's. Hyprland's display library (aquamarine) has no scale and no title to
// set, and knows only how far something scrolled. All of it is done on the way to and from libwayland, not in aquamarine: Omarchy ships its
// own version of that, and one built from other sources crashes Hyprland.
//
// The Mac's side counts in points, Hyprland is told pixels: the window's size and the pointer's place times two on the way in, buffers of
// scale two on the way out.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <wayland-client.h>
#include <wayland-server-core.h>

#define SCALE 2
#define REAL(name) ({ static __typeof__(name) *real_; if (!real_) real_ = (__typeof__(name) *)dlsym(RTLD_NEXT, #name); real_; })
typedef void (*fn)(void);
enum { MOST = 16 };

static char title[90];

// Not for what Hyprland starts, nor for start-hyprland's other children
__attribute__((constructor)) static void once(void) {
    char host[65] = "";
    if (strcmp(program_invocation_short_name, "Hyprland")) return;
    unsetenv("LD_PRELOAD");
    gethostname(host, 64);
    host[strcspn(host, ".")] = 0;
    snprintf(title, sizeof title, "Omarchy — %s", host);
}

// ---- What Hyprland asks of the Mac ----

static int is(struct wl_proxy *p, const char *class) { return title[0] && !strcmp(wl_proxy_get_class(p), class); }

// The Mac's title bar, to move the window by: OrbStack draws one where it is asked (xdg-decoration), and Hyprland never does.
// Not in full screen: OrbStack's own would keep a strip for it.
static const struct wl_interface decoration;
static const struct wl_interface *made_of[] = { &decoration, NULL };
static const struct wl_message manager_asks[] = { { "destroy", "", made_of }, { "get_toplevel_decoration", "no", made_of } };
static const struct wl_message decoration_asks[] = { { "destroy", "", made_of + 1 }, { "set_mode", "u", made_of + 1 }, { "unset_mode", "", made_of + 1 } };
static const struct wl_message decoration_tells[] = { { "configure", "u", made_of + 1 } };
static const struct wl_interface manager = { "zxdg_decoration_manager_v1", 1, 2, manager_asks, 0, NULL };
static const struct wl_interface decoration = { "zxdg_toplevel_decoration_v1", 1, 3, decoration_asks, 1, decoration_tells };

static void on_global(void *found, struct wl_registry *r, uint32_t name, const char *interface, uint32_t version) {
    (void)version;
    if (!strcmp(interface, manager.name)) *(struct wl_proxy **)found = wl_registry_bind(r, name, &manager, 1);
}
static void on_global_gone(void *found, struct wl_registry *r, uint32_t name) { (void)found; (void)r; (void)name; }
static const struct wl_registry_listener globals = { on_global, on_global_gone };

static void title_bar(struct wl_proxy *toplevel) {
    struct wl_display *display = wl_proxy_get_display(toplevel);
    struct wl_event_queue *queue = wl_display_create_queue(display);  // Hyprland's events stay where they are
    struct wl_display *ours = wl_proxy_create_wrapper(display);
    struct wl_proxy *found = NULL;
    wl_proxy_set_queue((struct wl_proxy *)ours, queue);
    struct wl_registry *registry = wl_display_get_registry(ours);
    wl_proxy_wrapper_destroy(ours);
    wl_registry_add_listener(registry, &globals, &found);
    wl_display_roundtrip_queue(display, queue);
    if (found) wl_proxy_marshal_flags(wl_proxy_marshal_flags(found, 1, &decoration, 1, 0, NULL, toplevel), 1, NULL, 1, 0, 2);  // set_mode: server side
    wl_registry_destroy(registry);  // the queue lives as long as the window: the decoration's answers go there, and nobody needs them
}

static struct wl_proxy *to_fill;       // the window, until it fills the screen
static int pictures;                   // it has shown

static struct wl_proxy *ask(struct wl_proxy *p, uint32_t op, const struct wl_interface *i, uint32_t version, uint32_t flags, union wl_argument *a) {
    if (is(p, "xdg_toplevel") && op == 2) a[0].s = title;                             // set_title
    else if (is(p, "wl_surface") && op == 8) a[0].i = SCALE;                          // set_buffer_scale: the pointer's picture, which says 1
    else if (is(p, "wl_pointer") && op == 0) { a[2].i /= SCALE; a[3].i /= SCALE; }    // set_cursor: its hot spot
    // Asked now, the call may be p's last. get_xdg_surface: this surface is the window; get_toplevel
    int opens = is(p, "xdg_wm_base") && op == 2, fills = is(p, "xdg_surface") && op == 1, shown = is(p, "wl_surface") && op == 6;  // commit
    struct wl_proxy *made = REAL(wl_proxy_marshal_array_flags)(p, op, i, version, flags, a);
    if (opens) {
        union wl_argument scale = { .i = SCALE };
        struct wl_proxy *window = (struct wl_proxy *)a[1].o;
        REAL(wl_proxy_marshal_array_flags)(window, 8, NULL, wl_proxy_get_version(window), 0, &scale);
    }
    if (fills && made && getenv("GNOMAC_FULLSCREEN")) to_fill = made;
    else if (fills && made) title_bar(made);
    if (shown && to_fill && ++pictures == 10) {  // OrbStack forgets it when it is asked before the window is up
        union wl_argument screen = { .o = NULL };
        REAL(wl_proxy_marshal_array_flags)(to_fill, 11, NULL, wl_proxy_get_version(to_fill), 0, &screen);  // set_fullscreen, on any screen
        to_fill = NULL;
    }
    return made;
}

struct wl_proxy *wl_proxy_marshal_array_flags(struct wl_proxy *p, uint32_t op, const struct wl_interface *i, uint32_t version, uint32_t flags, union wl_argument *a) {
    return ask(p, op, i, version, flags, a);
}

// Arguments in the order of a message's signature: an optional version, "?" before what may be null, one letter each
static void arguments(const char *signature, union wl_argument *a, va_list in) {
    int n = 0;
    for (const char *c = signature; *c && n < MOST; c++) switch (*c) {
        case 'i': case 'u': case 'h': case 'f': a[n++].i = va_arg(in, int32_t); break;
        case 's': case 'o': case 'n': case 'a': a[n++].s = va_arg(in, const char *); break;
    }
}

struct wl_proxy *wl_proxy_marshal_flags(struct wl_proxy *p, uint32_t op, const struct wl_interface *i, uint32_t version, uint32_t flags, ...) {
    union wl_argument a[MOST] = { 0 };
    va_list in;
    va_start(in, flags);
    arguments(wl_proxy_get_interface(p)->methods[op].signature, a, in);
    va_end(in);
    return ask(p, op, i, version, flags, a);
}

// ---- What the Mac tells Hyprland ----

static fn *window, *pointer;           // Hyprland's own listeners
static fn windows[MOST], pointers[MOST];
#define TELL(who, n, ...) ((void (*)(void *, void *, __VA_ARGS__))who[n])

static void on_size(void *d, void *p, int32_t w, int32_t h, struct wl_array *states) {
    if (!w || !h) { w = 1440; h = 900; }
    TELL(window, 0, int32_t, int32_t, struct wl_array *)(d, p, w * SCALE, h * SCALE, states);
}
static void on_enter(void *d, void *p, uint32_t serial, void *surface, wl_fixed_t x, wl_fixed_t y) {
    TELL(pointer, 0, uint32_t, void *, wl_fixed_t, wl_fixed_t)(d, p, serial, surface, x * SCALE, y * SCALE);
}
static void on_motion(void *d, void *p, uint32_t time, wl_fixed_t x, wl_fixed_t y) {
    TELL(pointer, 2, uint32_t, wl_fixed_t, wl_fixed_t)(d, p, time, x * SCALE, y * SCALE);
}

// One frame of events: whether it was fingers may come after how far they moved
static struct { int moved, stopped; uint32_t time; wl_fixed_t by; } axes[2];
static int fingers, telling;           // of this frame; and while Hyprland passes on a finger's scrolling: 1, or 2 when they lifted
static wl_fixed_t far;                 // how far they went: Hyprland takes it for a wheel's, and saves it up until it makes a whole step

static void on_axis(void *d, void *p, uint32_t time, uint32_t axis, wl_fixed_t by) {
    if (axis > 1 || wl_proxy_get_version(p) < 5) { TELL(pointer, 4, uint32_t, uint32_t, wl_fixed_t)(d, p, time, axis, by); return; }  // no frames
    axes[axis].moved = 1; axes[axis].time = time; axes[axis].by += by;
}
static void on_source(void *d, void *p, uint32_t source) { (void)d; (void)p; fingers = source == WL_POINTER_AXIS_SOURCE_FINGER || source == WL_POINTER_AXIS_SOURCE_CONTINUOUS; }
static void on_stop(void *d, void *p, uint32_t time, uint32_t axis) { (void)d; (void)p; if (axis < 2) { axes[axis].stopped = 1; axes[axis].time = time; } }
static void on_frame(void *d, void *p) {
    for (int i = 0; i < 2; i++) {
        telling = fingers;
        far = axes[i].by;
        if (axes[i].moved) TELL(pointer, 4, uint32_t, uint32_t, wl_fixed_t)(d, p, axes[i].time, i, axes[i].by);
        telling = 2;
        if (axes[i].stopped) TELL(pointer, 4, uint32_t, uint32_t, wl_fixed_t)(d, p, axes[i].time, i, 0);
    }
    telling = fingers = 0;
    memset(axes, 0, sizeof axes);
    ((void (*)(void *, void *))pointer[5])(d, p);
}

int wl_proxy_add_listener(struct wl_proxy *p, fn *listener, void *data) {
    int n = wl_proxy_get_interface(p)->event_count;
    if (n > MOST) n = MOST;
    if (is(p, "xdg_toplevel") && (!window || window == listener)) {
        window = listener;
        memcpy(windows, listener, n * sizeof *listener);
        windows[0] = (fn)on_size;
        listener = windows;
    } else if (is(p, "wl_pointer") && n > 8 && (!pointer || pointer == listener)) {
        pointer = listener;
        memcpy(pointers, listener, n * sizeof *listener);
        pointers[0] = (fn)on_enter; pointers[2] = (fn)on_motion; pointers[4] = (fn)on_axis;
        pointers[5] = (fn)on_frame; pointers[6] = (fn)on_source; pointers[7] = (fn)on_stop;
        listener = pointers;
    }
    return REAL(wl_proxy_add_listener)(p, listener, data);
}

// ---- What Hyprland tells the apps: a wheel, always. While `telling` it is fingers ----

enum { AXIS = 4, AXIS_SOURCE = 6, AXIS_STOP, AXIS_DISCRETE, AXIS_VALUE120 };  // wl_pointer's events; their names are in either the client's or the server's header

static void tell(struct wl_resource *r, uint32_t op, union wl_argument *a) {
    if (telling && !strcmp(wl_resource_get_class(r), "wl_pointer")) switch (op) {
        case AXIS:
            if (telling == 2) {  // lifted: no distance, but the end of it
                if (wl_resource_get_version(r) < 5) return;
                op = AXIS_STOP;
            } else a[2].f = far;
            break;
        case AXIS_SOURCE: a[0].u = WL_POINTER_AXIS_SOURCE_FINGER; break;
        case AXIS_STOP: case AXIS_DISCRETE: case AXIS_VALUE120: return;  // a wheel's steps
    }
    REAL(wl_resource_post_event_array)(r, op, a);
}
void wl_resource_post_event_array(struct wl_resource *r, uint32_t op, union wl_argument *a) { tell(r, op, a); }
void wl_resource_post_event(struct wl_resource *r, uint32_t op, ...) {
    union wl_argument a[MOST] = { 0 };
    va_list in;
    va_start(in, op);
    arguments(wl_resource_get_interface(r)->events[op].signature, a, in);
    va_end(in);
    tell(r, op, a);
}
