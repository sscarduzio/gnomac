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
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <time.h>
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

// ---- Pictures handed straight on ----
// An app's own full-screen picture goes to the Mac as it is (on_area, below). For those, aquamarine makes the Mac's end of a buffer anew
// at every frame and drops the last one while it is on the screen, and Hyprland gives the buffer back to the app at once. Here the
// ends are kept and used again, and the app gets its buffer back when the Mac is done with it.
// Both ends of a buffer are the same memory: its inode says which.

static ino_t inode(int fd) { struct stat s; return fstat(fd, &s) ? 0 : s.st_ino; }

static struct end { struct wl_proxy *p; fn *listener; void *data; ino_t memory; unsigned last; int gone, shown; } ends[32];  // the Mac's
struct own { struct wl_listener dies; struct wl_resource *r; ino_t memory; int32_t w, h; int held; struct own *next; };  // the app's
static struct own *owns;
static struct wl_proxy *surface;       // the window's
static struct end *next;               // its next picture
static ino_t adding;
static unsigned commits;
static int handing;                    // the last picture was an app's own

static struct end *end_of(struct wl_proxy *p) {
    for (struct end *e = ends; e < ends + 32; e++) if (e->p == p) return e;
    return NULL;
}
static void drop(struct end *e) {
    struct wl_proxy *p = e->p;
    memset(e, 0, sizeof *e);
    REAL(wl_proxy_marshal_array_flags)(p, 0, NULL, wl_proxy_get_version(p), WL_MARSHAL_FLAG_DESTROY, NULL);
}
static void on_release(void *d, struct wl_proxy *p) {
    struct end *e = d;
    e->shown = 0;
    if (!e->gone) ((void (*)(void *, struct wl_proxy *))e->listener[0])(e->data, p);
    for (struct own *o = owns; o; o = o->next) if (o->held && o->memory == e->memory) {
        o->held = 0;
        REAL(wl_resource_post_event_array)(o->r, 0, NULL);
    }
}
static fn releases[] = { (fn)on_release };

// Before a request goes out: 1 if it needn't
static int buffers(struct wl_proxy *p, uint32_t op, union wl_argument *a, struct wl_proxy **made) {
    struct end *e;
    if (is(p, "zwp_linux_buffer_params_v1")) {
        if (op == 1 && !a[1].u) adding = inode(a[0].h);  // add
        if (op == 3 && adding) for (e = ends; e < ends + 32; e++) if (e->p && e->gone && e->memory == adding) { e->gone = 0; *made = e->p; return 1; }  // create_immed
    } else if (is(p, "wl_buffer") && op == 0 && (e = end_of(p))) {
        e->gone = 1;
        return 1;
    } else if (p == surface && op == 1) next = a[0].o ? end_of((struct wl_proxy *)a[0].o) : NULL;  // attach
    else if (p == surface && op == 6) {                                                            // commit
        commits++;
        if (next) {
            handing = 0;
            for (struct own *o = owns; o; o = o->next) handing |= o->memory == next->memory;
            next->shown = 1; next->last = commits; next = NULL; }
        for (e = ends; e < ends + 32; e++) if (e->p && e->gone && !e->shown && commits - e->last > 60) drop(e);
    }
    return 0;
}

// ---- When to draw ----
// The Mac asks for the next picture just when it takes one. Hyprland answers in no time: some came before that, some after, and every
// other one was never seen. A third of a refresh later is always after.

static struct wl_event_loop *loop;     // Hyprland's
static struct wl_event_source *wait;
static struct { struct wl_proxy *p; fn *listener; void *data; uint32_t ms; } asked;

static int on_waited(void *d) {
    struct wl_proxy *p = asked.p;
    (void)d;
    asked.p = NULL;
    if (p) ((void (*)(void *, struct wl_proxy *, uint32_t))asked.listener[0])(asked.data, p, asked.ms);
    return 0;
}
static double beat = 17;               // from one picture to the next, ms

static double ms_now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1e3 + t.tv_nsec / 1e6;
}
static void on_asked(void *d, struct wl_proxy *p, uint32_t ms) {
    static double last;
    double now = ms_now(), gap = now - last;
    last = now;
    if (gap > 3 && gap < 25) beat += (gap - beat) / 16;
    (void)p;
    asked.data = d;
    asked.ms = ms;
    if (!wait && loop) wait = wl_event_loop_add_timer(loop, on_waited, NULL);
    if (!wait || wl_event_source_timer_update(wait, 1 + beat / 3.2)) on_waited(NULL);  // 0 would be never
}
static fn askeds[] = { (fn)on_asked };

// Nothing shines through the window: the Mac then shows its picture as it is, and doesn't mix it with what is behind
static struct wl_proxy *compositor;
static void solid(void) {
    union wl_argument none[1] = { { .o = NULL } }, all[4] = { { .i = 0 }, { .i = 0 }, { .i = INT32_MAX }, { .i = INT32_MAX } }, it;
    struct wl_proxy *region = compositor ? REAL(wl_proxy_marshal_array_flags)(compositor, 1, &wl_region_interface, wl_proxy_get_version(compositor), 0, none) : NULL;
    if (!region) return;
    it.o = (struct wl_object *)region;
    REAL(wl_proxy_marshal_array_flags)(region, 1, NULL, 1, 0, all);                                 // add
    REAL(wl_proxy_marshal_array_flags)(surface, 4, NULL, wl_proxy_get_version(surface), 0, &it);    // set_opaque_region
    REAL(wl_proxy_marshal_array_flags)(region, 0, NULL, 1, WL_MARSHAL_FLAG_DESTROY, NULL);
}

struct wl_display *wl_display_create(void) {
    struct wl_display *d = REAL(wl_display_create)();
    if (title[0] && d) loop = wl_display_get_event_loop(d);
    return d;
}
void wl_proxy_destroy(struct wl_proxy *p) {
    if (p && asked.p == p) asked.p = NULL;
    REAL(wl_proxy_destroy)(p);
}

static struct wl_proxy *ask(struct wl_proxy *p, uint32_t op, const struct wl_interface *i, uint32_t version, uint32_t flags, union wl_argument *a) {
    if (is(p, "xdg_toplevel") && op == 2) a[0].s = title;                             // set_title
    else if (is(p, "wl_surface") && op == 8) a[0].i = SCALE;                          // set_buffer_scale: the pointer's picture, which says 1
    else if (is(p, "wl_pointer") && op == 0) { a[2].i /= SCALE; a[3].i /= SCALE; }    // set_cursor: its hot spot
    // Asked now, the call may be p's last. get_xdg_surface: this surface is the window; get_toplevel
    int opens = is(p, "xdg_wm_base") && op == 2, fills = is(p, "xdg_surface") && op == 1, shown = is(p, "wl_surface") && op == 6;  // commit
    struct wl_proxy *made = NULL;
    if (title[0] && buffers(p, op, a, &made)) return made;
    if (is(p, "wl_compositor")) compositor = p;
    made = REAL(wl_proxy_marshal_array_flags)(p, op, i, version, flags, a);
    if (p == surface && op == 3) asked.p = made;                                      // frame
    if (made && adding && is(made, "wl_buffer")) {
        struct end *e = end_of(NULL);
        if (e) *e = (struct end){ .p = made, .memory = adding, .last = commits };
        adding = 0;
    }
    if (opens) {
        union wl_argument scale = { .i = SCALE };
        surface = (struct wl_proxy *)a[1].o;
        REAL(wl_proxy_marshal_array_flags)(surface, 8, NULL, wl_proxy_get_version(surface), 0, &scale);
        solid();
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

static int wide, high;                 // the window, in points

static void on_size(void *d, void *p, int32_t w, int32_t h, struct wl_array *states) {
    if (!w || !h) { w = 1440; h = 900; }
    wide = w; high = h;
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
    struct end *e = title[0] ? end_of(p) : NULL;
    if (e) {
        int again = !!e->listener;
        e->listener = listener;
        e->data = data;
        return again ? 0 : REAL(wl_proxy_add_listener)(p, releases, e);
    }
    if (p == asked.p) {
        asked.listener = listener;
        listener = askeds;
    } else if (is(p, "xdg_toplevel") && (!window || window == listener)) {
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
    if (owns && op == 0 && !strcmp(wl_resource_get_class(r), "wl_buffer"))            // release: not while the Mac shows it
        for (struct own *o = owns; o; o = o->next) if (o->r == r)
            for (struct end *e = ends; e < ends + 32; e++) if (e->p && e->shown && e->memory == o->memory) { o->held = 1; return; }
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

// ---- What the apps tell Hyprland ----

// An app that draws for long needs more buffers than the Mac leaves it, and would wait for each: a page heavy on graphics came to 22 pictures
// a second instead of 56. So one that can't keep up with the display is painted for, a second long: if that makes it faster, until it is next
// in full screen, or keeps up again (it only stumbled), and that ever more rarely. If not, it wants no more (a film), and is handed over again.
static const fn *surfaces;             // wl_surface: destroy, attach, ...
static enum { HANDING, SETTLING, TRYING, PAINTING } state;

static void hand_over(int on) {
    static int s = -1;                 // open until the next time: Hyprland answers
    struct sockaddr_un a = { .sun_family = AF_UNIX };
    char line[80];
    const char *run = getenv("XDG_RUNTIME_DIR"), *me = getenv("HYPRLAND_INSTANCE_SIGNATURE");
    if (s >= 0) close(s);
    s = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC | SOCK_NONBLOCK, 0);
    snprintf(a.sun_path, sizeof a.sun_path, "%s/hypr/%s/.socket.sock", run ? run : "", me ? me : "");
    int n = snprintf(line, sizeof line, "/eval hl.config({ render = { direct_scanout = %d } })", on);
    if (s >= 0 && !connect(s, (struct sockaddr *)&a, sizeof a)) (void)!write(s, line, n);
}

static void on_picture(void) {
    static double since, handed, known, tried, rest = 30000;
    static int n;
    double now = ms_now(), rate;
    if (now - since > 2000) { since = now; n = 0; }  // it stood still
    n++;
    if (now - since < 1000) return;
    rate = (n - 1) * 1000 / (now - since);
    since = now;
    n = 1;
    switch (state) {
        case HANDING:                  // under 20 it is no film and no game
            if (handing && rate > 20 && rate < 880 / beat && (rate < known * .9 || rate > known * 1.1) && now - tried > 10000) {
                handed = rate;
                tried = now;
                state = SETTLING;
                hand_over(0);
            }
            break;
        case SETTLING: state = TRYING; break;
        case TRYING:
            state = rate > handed * 1.12 ? PAINTING : HANDING;
            if (state == PAINTING) { tried = now; break; }
            known = handed;
            hand_over(1);
            break;
        case PAINTING:
            if (rate < 950 / beat) tried = now;
            else if (now - tried > rest) { rest *= 2; tried = now - 9000; state = HANDING; hand_over(1); }  // judged a second later
            break;
    }
}
static void on_attach(struct wl_client *c, struct wl_resource *r, struct wl_resource *b, int32_t x, int32_t y) {
    for (struct own *o = owns; b && o; o = o->next) if (o->r == b && o->w == wide * SCALE && o->h == high * SCALE) on_picture();
    ((void (*)(struct wl_client *, struct wl_resource *, struct wl_resource *, int32_t, int32_t))surfaces[1])(c, r, b, x, y);
}

// Hyprland hands a full-screen app's picture straight on (render:direct_scanout) if nothing shines through it, and compares that area,
// in points, with the picture's pixels ("TODO: this is wrong"): never enough on a Retina screen. An area that covers the window gets
// the pixels' numbers; more than all of it is still all of it.
static const fn *region;               // Hyprland's own answers
static void on_area(struct wl_client *c, struct wl_resource *r, int32_t x, int32_t y, int32_t w, int32_t h) {
    if (wide && x <= 0 && y <= 0 && x + w >= wide && y + h >= high) {
        w *= SCALE; h *= SCALE;
        if (state != HANDING) hand_over(1);
        state = HANDING;
    }
    ((void (*)(struct wl_client *, struct wl_resource *, int32_t, int32_t, int32_t, int32_t))region[1])(c, r, x, y, w, h);
}

static void on_dies(struct wl_listener *l, void *r) {
    struct own **o = &owns;
    while (*o && (*o)->r != r) o = &(*o)->next;
    if (*o) *o = (*o)->next;
    free(l);  // the first in its struct own
}
static const fn *params;               // zwp_linux_buffer_params_v1: destroy, add, create, create_immed
static struct wl_resource *whose;
static ino_t whose_memory;
static void on_plane(struct wl_client *c, struct wl_resource *r, int32_t fd, uint32_t plane, uint32_t offset, uint32_t stride, uint32_t high_, uint32_t low) {
    if (!plane) { whose = r; whose_memory = inode(fd); }
    ((void (*)(struct wl_client *, struct wl_resource *, int32_t, uint32_t, uint32_t, uint32_t, uint32_t, uint32_t))params[1])(c, r, fd, plane, offset, stride, high_, low);
}
static void on_buffer(struct wl_client *c, struct wl_resource *r, uint32_t id, int32_t w, int32_t h, uint32_t format, uint32_t flags) {
    int ours = r == whose && whose_memory;
    ((void (*)(struct wl_client *, struct wl_resource *, uint32_t, int32_t, int32_t, uint32_t, uint32_t))params[3])(c, r, id, w, h, format, flags);
    struct wl_resource *b = ours ? wl_client_get_object(c, id) : NULL;
    struct own *o = b ? calloc(1, sizeof *o) : NULL;
    whose = NULL;
    if (!o) return;
    *o = (struct own){ .dies.notify = on_dies, .r = b, .memory = whose_memory, .w = w, .h = h, .next = owns };
    owns = o;
    wl_resource_add_destroy_listener(b, &o->dies);
}

void wl_resource_set_implementation(struct wl_resource *r, const void *does, void *data, wl_resource_destroy_func_t gone) {
    static fn regions[3], paramses[MOST], surfaceses[MOST];
    const char *class = title[0] && does ? wl_resource_get_class(r) : "";
    if (!strcmp(class, "wl_region") && (!region || region == does)) {  // destroy, add, subtract
        region = does;
        memcpy(regions, does, sizeof regions);
        regions[1] = (fn)on_area;
        does = regions;
    } else if (!strcmp(class, "zwp_linux_buffer_params_v1") && (!params || params == does)) {
        params = does;
        memcpy(paramses, does, wl_resource_get_interface(r)->method_count * sizeof *paramses);
        paramses[1] = (fn)on_plane; paramses[3] = (fn)on_buffer;
        does = paramses;
    } else if (!strcmp(class, "wl_surface") && (!surfaces || surfaces == does)) {
        surfaces = does;
        memcpy(surfaceses, does, wl_resource_get_interface(r)->method_count * sizeof *surfaceses);
        surfaceses[1] = (fn)on_attach;
        does = surfaceses;
    }
    REAL(wl_resource_set_implementation)(r, does, data, gone);
}
