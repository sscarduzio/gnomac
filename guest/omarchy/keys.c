// Gnomac's key injector for Omarchy: "<evdev code> <1|0>" lines on stdin -> a second keyboard in Hyprland (its virtual-keyboard protocol),
// with the layout of the first. Hyprland's shortcuts count the modifiers of all keyboards together. Prints "ready" once it is there.
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>
#include <wayland-client.h>
#include <xkbcommon/xkbcommon.h>
#include "virtual-keyboard-client-protocol.h"

static struct zwp_virtual_keyboard_manager_v1 *manager;
static struct zwp_virtual_keyboard_v1 *ours;
static struct wl_seat *seat;
static struct xkb_context *context;
static struct xkb_state *state;

static void send_modifiers(void) {
    zwp_virtual_keyboard_v1_modifiers(ours, xkb_state_serialize_mods(state, XKB_STATE_MODS_DEPRESSED), xkb_state_serialize_mods(state, XKB_STATE_MODS_LATCHED),
                                      xkb_state_serialize_mods(state, XKB_STATE_MODS_LOCKED), xkb_state_serialize_layout(state, XKB_STATE_LAYOUT_EFFECTIVE));
}
static void on_keymap(void *d, struct wl_keyboard *k, uint32_t format, int fd, uint32_t size) {
    (void)d; (void)k;
    char *text = mmap(NULL, size, PROT_READ, MAP_PRIVATE, fd, 0);
    struct xkb_keymap *map = text == MAP_FAILED ? NULL : xkb_keymap_new_from_string(context, text, XKB_KEYMAP_FORMAT_TEXT_V1, 0);
    if (map && !state) {
        zwp_virtual_keyboard_v1_keymap(ours, format, fd, size);
        state = xkb_state_new(map);
    }
    if (map) xkb_keymap_unref(map);
    if (text != MAP_FAILED) munmap(text, size);
    close(fd);
}
static void on_enter(void *d, struct wl_keyboard *k, uint32_t s, struct wl_surface *f, struct wl_array *keys) { (void)d; (void)k; (void)s; (void)f; (void)keys; }
static void on_leave(void *d, struct wl_keyboard *k, uint32_t s, struct wl_surface *f) { (void)d; (void)k; (void)s; (void)f; }
static void on_key(void *d, struct wl_keyboard *k, uint32_t s, uint32_t t, uint32_t key, uint32_t down) { (void)d; (void)k; (void)s; (void)t; (void)key; (void)down; }
static void on_modifiers(void *d, struct wl_keyboard *k, uint32_t s, uint32_t a, uint32_t b, uint32_t c, uint32_t g) { (void)d; (void)k; (void)s; (void)a; (void)b; (void)c; (void)g; }
static const struct wl_keyboard_listener keyboard = { on_keymap, on_enter, on_leave, on_key, on_modifiers, NULL };

static void global(void *d, struct wl_registry *r, uint32_t name, const char *is, uint32_t version) {
    (void)d; (void)version;
    if (!strcmp(is, "wl_seat") && !seat) seat = wl_registry_bind(r, name, &wl_seat_interface, 1);
    if (!strcmp(is, "zwp_virtual_keyboard_manager_v1")) manager = wl_registry_bind(r, name, &zwp_virtual_keyboard_manager_v1_interface, 1);
}
static void global_remove(void *d, struct wl_registry *r, uint32_t name) { (void)d; (void)r; (void)name; }
static const struct wl_registry_listener registry = { global, global_remove };

int main(void) {
    struct wl_display *dpy = wl_display_connect(NULL);
    if (!dpy) { fprintf(stderr, "keys: cannot connect to Hyprland (WAYLAND_DISPLAY)\n"); return 1; }
    context = xkb_context_new(0);
    wl_registry_add_listener(wl_display_get_registry(dpy), &registry, NULL);
    wl_display_roundtrip(dpy);
    if (!manager || !seat || !context) { fprintf(stderr, "keys: Hyprland offers no virtual keyboard\n"); return 2; }
    // Hyprland's keyboard before ours is there: the one asked for its layout is the Mac's
    wl_keyboard_add_listener(wl_seat_get_keyboard(seat), &keyboard, NULL);
    ours = zwp_virtual_keyboard_manager_v1_create_virtual_keyboard(manager, seat);
    if (wl_display_roundtrip(dpy) < 0 || wl_display_roundtrip(dpy) < 0 || !state) { fprintf(stderr, "keys: no keyboard layout from Hyprland\n"); return 3; }
    puts("ready");
    fflush(stdout);
    char line[64];
    unsigned code, down;
    while (fgets(line, sizeof line, stdin)) {
        if (sscanf(line, "%u %u", &code, &down) != 2 || code > 767) continue;
        struct timespec t;
        clock_gettime(CLOCK_MONOTONIC, &t);
        enum xkb_state_component changed = xkb_state_update_key(state, code + 8, down ? XKB_KEY_DOWN : XKB_KEY_UP);
        zwp_virtual_keyboard_v1_key(ours, t.tv_sec * 1000 + t.tv_nsec / 1000000, code, down ? 1 : 0);
        if (changed) send_modifiers();
        if (wl_display_roundtrip(dpy) < 0) return 3;
    }
    zwp_virtual_keyboard_v1_destroy(ours);
    wl_display_roundtrip(dpy);
    return 0;
}
