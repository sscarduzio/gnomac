// Loaded into Hyprland (LD_PRELOAD). Linux hides a virtual screen's pointer plane from a program until it says that it tells where in the picture
// the pointer's tip is. Hyprland does tell, but never says so (aquamarine 0.16), and draws the pointer itself: behind the hand by a frame or two
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

__attribute__((constructor)) static void only_here(void) { if (!strcmp(program_invocation_short_name, "Hyprland")) unsetenv("LD_PRELOAD"); } // not in what it starts

int drmSetClientCap(int fd, uint64_t cap, uint64_t value) {
    int (*real)(int, uint64_t, uint64_t) = dlsym(RTLD_NEXT, "drmSetClientCap"), r = real(fd, cap, value);
    if (cap == 3 && value && !r) real(fd, 6, 1); // DRM_CLIENT_CAP_ATOMIC, then DRM_CLIENT_CAP_CURSOR_PLANE_HOTSPOT: refused where there is nothing to hide
    return r;
}
