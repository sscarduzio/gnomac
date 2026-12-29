// SPDX-License-Identifier: GPL-2.0-or-later
// From the engine (gnomac-krun, hold-gnome.c), where it was measured: for GNOME what the first part of kde/hold.cpp is for KWin. Loaded into gnome-shell (LD_PRELOAD).
// The virtual screen says "shown" on a timer of its own, before macOS has let go of the picture before. mutter then draws into that one at once, the Mac's GPU
// has to wait for macOS, and a video in Firefox loses every fifth picture. So a picture goes back to Mesa HOLD ms after mutter is done with it, or when the
// next one comes: one at most is held, for Mesa has four and mutter uses three.
// The other half is CLUTTER_PAINT=disable-dynamic-max-render-time beside it: mutter's guess of its drawing time jumps up with one slow picture, comes down
// over many seconds, and it shows 40 pictures a second meanwhile. With that it always starts one refresh ahead.
// If GNOME crashes within a minute, its next start is a plain one, without both, until Linux restarts: slower video, but always a desktop. An update that no longer
// uses these functions never calls them; a library that cannot be loaded is left out by the loader with one line in the journal.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#define HOLD 25
unsigned g_timeout_add_full(int priority, unsigned ms, int (*f)(void *), void *data, void (*notify)(void *)); // gnome-shell has glib; no need for its headers
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static void *held_surface, *held;
static void (*give)(void *, void *), (*destroy)(void *);
static uintptr_t turn;
static char trying[128]; // this file is there: a start that has not lasted a minute yet
static time_t began;
static int plain;
static time_t now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec; }
static void ended(int status, void *unused) { if (!status && *trying) unlink(trying); } // Log Out is no crash
__attribute__((constructor)) static void start(void)
{
    give = (void (*)(void *, void *))dlsym(RTLD_NEXT, "gbm_surface_release_buffer"); destroy = (void (*)(void *))dlsym(RTLD_NEXT, "gbm_surface_destroy");
    if (strcmp(program_invocation_short_name, "gnome-shell")) return;
    unsetenv("LD_PRELOAD"); // not for the apps it starts
    snprintf(trying, sizeof trying, "%s/gnomac-shell-trying", getenv("XDG_RUNTIME_DIR") ?: "/nowhere");
    int f = open(trying, O_CREAT | O_EXCL | O_WRONLY | O_CLOEXEC, 0600); began = now(); plain = f < 0 || !give || !destroy;
    if (f >= 0) { close(f); on_exit(ended, NULL); }
    if (plain) { unsetenv("CLUTTER_PAINT"); fprintf(stderr, "gnomac: GNOME runs without our picture timing: %s\n", f < 0 ? "its last start did not last a minute" : "it is not for this version"); }
}
static void give_back(void) { if (held) give(held_surface, held); held = NULL; }
static int late(void *mine)
{
    pthread_mutex_lock(&lock); if ((uintptr_t)mine == turn) give_back(); pthread_mutex_unlock(&lock);
    return 0; // once
}
void gbm_surface_release_buffer(void *surface, void *bo)
{
    if (plain) { give(surface, bo); return; }
    pthread_mutex_lock(&lock); if (*trying && now() - began > 60) { unlink(trying); *trying = 0; }
    give_back(); held_surface = surface; held = bo; turn++;
    g_timeout_add_full(-100, HOLD, late, (void *)turn, NULL); pthread_mutex_unlock(&lock);
}
void gbm_surface_destroy(void *surface)
{
    pthread_mutex_lock(&lock); if (held_surface == surface) give_back(); pthread_mutex_unlock(&lock);
    destroy(surface);
}
