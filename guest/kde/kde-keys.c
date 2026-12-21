// Gnomac's key injector for KDE Plasma: "<evdev code> <1|0>" lines on stdin -> KWin's fake-input protocol
// (org_kde_kwin_fake_input v4 keyboard_key). KWin offers that protocol only to programs whose .desktop file lists
// it (gnomac-kde-keys.desktop), so no consent dialog is involved. Prints "ready" once KWin accepted it.
#include <stdio.h>
#include <string.h>
#include <wayland-client.h>
#include "fake-input-client-protocol.h"

static struct org_kde_kwin_fake_input *fi;

static void global(void *data, struct wl_registry *r, uint32_t name, const char *iface, uint32_t version) {
    (void)data;
    if (!strcmp(iface, org_kde_kwin_fake_input_interface.name) && version >= 4)
        fi = wl_registry_bind(r, name, &org_kde_kwin_fake_input_interface, 4);
}
static void global_remove(void *data, struct wl_registry *r, uint32_t name) { (void)data; (void)r; (void)name; }
static const struct wl_registry_listener listener = {global, global_remove};

int main(void) {
    struct wl_display *dpy = wl_display_connect(NULL);
    if (!dpy) { fprintf(stderr, "kde-keys: cannot connect to KWin (WAYLAND_DISPLAY)\n"); return 1; }
    wl_registry_add_listener(wl_display_get_registry(dpy), &listener, NULL);
    wl_display_roundtrip(dpy);
    if (!fi) { fprintf(stderr, "kde-keys: KWin does not offer fake input to this program\n"); return 2; }
    org_kde_kwin_fake_input_authenticate(fi, "Gnomac", "Cmd and other keys from the Mac");
    if (wl_display_roundtrip(dpy) < 0) return 3;
    printf("ready\n");
    fflush(stdout);
    char line[64];
    unsigned code, state;
    while (fgets(line, sizeof line, stdin)) {
        if (sscanf(line, "%u %u", &code, &state) != 2) continue;
        org_kde_kwin_fake_input_keyboard_key(fi, code, state ? 1 : 0);
        if (wl_display_flush(dpy) < 0) return 3;
    }
    return 0;
}
