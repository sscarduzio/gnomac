// e2e-swipe <dx> <dy> [wheel]: plays the Mac's trackpad (or a mouse wheel) for e2e-swipe.sh, as OrbStack passes it on:
// two fingers move by dx, dy in 20 steps and lift, in the middle of the compositor $WAYLAND_DISPLAY names.
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <wayland-client.h>
#include "wlr-virtual-pointer-unstable-v1-client-protocol.h"
static struct zwlr_virtual_pointer_manager_v1 *m;
static void add(void *d, struct wl_registry *r, uint32_t n, const char *i, uint32_t v) {
    (void)d; (void)v;
    if (!strcmp(i, zwlr_virtual_pointer_manager_v1_interface.name)) m = wl_registry_bind(r, n, &zwlr_virtual_pointer_manager_v1_interface, 1);
}
static void gone(void *d, struct wl_registry *r, uint32_t n) { (void)d; (void)r; (void)n; }
static uint32_t now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1000 + t.tv_nsec / 1000000; }
int main(int c, char **a) {
    struct wl_display *d = wl_display_connect(0);
    if (!d || c < 3) return 1;
    wl_registry_add_listener(wl_display_get_registry(d), &(struct wl_registry_listener){ add, gone }, 0);
    wl_display_roundtrip(d);
    if (!m) { fputs("no virtual pointer here\n", stderr); return 1; }
    struct zwlr_virtual_pointer_v1 *p = zwlr_virtual_pointer_manager_v1_create_virtual_pointer(m, 0);
    double by[2] = { atof(a[2]), atof(a[1]) };  // the protocol's axis 0 is vertical
    int wheel = c > 3, steps = wheel ? 3 : 20;
    for (int i = 0; i < 2; i++) {  // the pointer arrives, and moves a little
        zwlr_virtual_pointer_v1_motion_absolute(p, now(), 500 + i, 550, 1000, 1000); zwlr_virtual_pointer_v1_frame(p); wl_display_roundtrip(d); usleep(300000);
    }
    for (int s = 0; s <= steps; s++) {
        if (s == steps && wheel) break;
        zwlr_virtual_pointer_v1_axis_source(p, wheel ? WL_POINTER_AXIS_SOURCE_WHEEL : WL_POINTER_AXIS_SOURCE_FINGER);
        for (int x = 0; x < 2; x++) if (by[x]) {
            if (s == steps) zwlr_virtual_pointer_v1_axis_stop(p, now(), x);
            else if (wheel) zwlr_virtual_pointer_v1_axis_discrete(p, now(), x, wl_fixed_from_double(by[x] > 0 ? 15 : -15), by[x] > 0 ? 1 : -1);
            else zwlr_virtual_pointer_v1_axis(p, now(), x, wl_fixed_from_double(by[x] / steps));
        }
        zwlr_virtual_pointer_v1_frame(p); wl_display_roundtrip(d); usleep(wheel ? 120000 : 12000);
    }
    usleep(200000);
    return 0;
}
