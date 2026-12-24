// Preloaded into KWin with window-title.c: lets KWin pass an app's picture (a video in Chrome) straight on to the Mac instead of drawing it
// once more, which costs about as much power as the rest of playing it. KWin does so by itself, but not for a picture that comes with a
// colour profile when its own screen takes none: OrbStack's doesn't, and Chrome puts plain sRGB on everything. So apps don't see KWin's
// colour profiles (wp_color_manager_v1) either: they turn their colours into sRGB themselves, all that this screen shows.
// If OrbStack ever takes profiles, KWin asks it about them (scroll.c's wl_proxy_add_listener sees that) and apps get them back.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <string.h>
#include <wayland-server-core.h>

int host_colours;
static wl_display_global_filter_func_t kwins;

static bool offered(const struct wl_client *c, const struct wl_global *g, void *data) {
    if (!host_colours && !strcmp(wl_global_get_interface(g)->name, "wp_color_manager_v1")) return false;
    return kwins(c, g, data);
}
void wl_display_set_global_filter(struct wl_display *d, wl_display_global_filter_func_t filter, void *data) {
    kwins = filter;
    ((void (*)(struct wl_display *, wl_display_global_filter_func_t, void *))dlsym(RTLD_NEXT, __func__))(d, filter ? offered : filter, data);
}
