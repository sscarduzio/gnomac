// SPDX-License-Identifier: GPL-2.0-or-later
// The wall around the engine (wall.sb): whatever Linux makes this process do, macOS lets it reach only the machine, the shared folder and what a window needs.
// All that it starts (virgl_render_server, ssh) is behind it too, and nothing takes it down again. Works, or ends us: Linux never runs without it.
#include <CoreFoundation/CoreFoundation.h>
#include <fcntl.h>
#include <libgen.h>
#include <limits.h>
#include <pwd.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/stat.h>
#include <unistd.h>
#include "wall.h"
int sandbox_init_with_parameters(const char *profile, uint64_t flags, const char *const params[], char **why); // in libSystem, without a header; Firefox stands behind it too, Chrome behind its sibling sandbox_compile_string

static void no(const char *what, const char *why) { fprintf(stderr, "Linux was not started: macOS did not close it off from your files (%s: %s)\n", what, why);
    if (!getenv("QUIET")) CFUserNotificationDisplayAlert(0, kCFUserNotificationStopAlertLevel, NULL, NULL, NULL, CFSTR("Linux was not started"), CFSTR("macOS did not close it off from your files. Start it again; if that does not help, install Gnomac again."), NULL, NULL, NULL, NULL);
    exit(WALL_FAILED); }
static char *real(const char *p) { // as macOS itself calls it: the wall compares these names
    char *r = malloc(PATH_MAX); int f = open(p, O_EVTONLY); if (f < 0 || fcntl(f, F_GETPATH, r)) no(p, "not there"); close(f); return r; }
static char *in(char *dir, const char *f) { char *r; asprintf(&r, "%s/%s", dir, f); return r; }
static char *folder(int which) { char b[PATH_MAX]; if (!confstr(which, b, sizeof b)) no("folder", "not there"); return real(b); }
static char *home(void) { struct passwd *p = getpwuid(getuid()); if (!p) no("home", "unknown"); return real(p->pw_dir); }
static char *text(CFURLRef u) { char b[PATH_MAX]; if (!u || !CFURLGetFileSystemRepresentation(u, true, (UInt8 *)b, sizeof b)) no("the app", "not there"); return real(b); }

static int outside = -1; // start.sh gives it as 9
bool please(const char *what) { char l[40]; int n = snprintf(l, sizeof l, "%s\n", what); return outside >= 0 && write(outside, l, n) == n; }

void wall(const char *disk, const char *net) {
    struct stat s; if (!fstat(9, &s) && S_ISFIFO(s.st_mode)) outside = 9;
    CFBundleRef me = CFBundleGetMainBundle(); CFStringRef id_ = CFBundleGetIdentifier(me); char id[200] = ""; if (id_) CFStringGetCString(id_, id, sizeof id, kCFStringEncodingUTF8);
    char *app = text(CFBundleCopyBundleURL(me)), *machine = real("vm/."), *caches = folder(_CS_DARWIN_USER_CACHE_DIR), *share = getenv("SHARE"), *disk2 = getenv("DISK2"), *render = getenv("RENDER_SERVER_EXEC_PATH"), port[8] = "", pid[16], rules[20000], *why = NULL;
    FILE *f = fopen("vm/port", "r"); if (!f || !fgets(port, sizeof port, f) || !atoi(port)) no("vm/port", "no port"); fclose(f); port[strcspn(port, "\n")] = 0;
    if (share) setenv("SHARE", share = real(share), 1); // the shared folder may be a link; libkrun follows none
    if (!render) no("RENDER_SERVER_EXEC_PATH", "not set");
    CFURLRef u = CFBundleCopyResourceURL(me, CFSTR("wall"), CFSTR("sb"), NULL); char *sb = text(u); f = fopen(sb, "r"); size_t n = f ? fread(rules, 1, sizeof rules - 1, f) : 0; if (!n || !feof(f)) no(sb, "cannot be read"); rules[n] = 0; fclose(f);
    char *cache = in(caches, *id ? id : "com.apple.metal"); mkdir(cache, 0755); // behind the wall nobody can make or replace it
    if (lstat(cache, &s) || !S_ISDIR(s.st_mode)) no(cache, "not a folder"); // a link would open whatever it leads to
    snprintf(pid, sizeof pid, "%d", getpid());
    const char *p[] = {"ROLE", "win", "MACHINE", machine, "APP", app, "TMP", folder(_CS_DARWIN_USER_TEMP_DIR), "USER0", folder(_CS_DARWIN_USER_DIR), "CACHE", real(cache), "HOME", home(), "ID", *id ? id : "win",
        "SHARE", share ? share : "/dev/null", "DISK", real(disk), "DISK2", disk2 ? real(disk2) : "/dev/null", "RENDER", real(render), "NET", in(real(dirname(strdup(net))), basename(strdup(net))), /* a socket cannot be opened */ "PORT", port, "PID", pid, NULL};
    if (sandbox_init_with_parameters(rules, 0, p, &why)) no("sandbox", why ? why : "?");
    int t = open("/Users", O_RDONLY); if (t >= 0) no("sandbox", "it has no effect"); // believe nobody
}
