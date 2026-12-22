// Preloaded into KWin (kwin.conf): names its window on the Mac "KDE Plasma — <machine>", as GNOME's is, so that Gnomac
// can tell two machines apart. KWin itself says "KDE Wayland Compositor WL-0 — Press right control key..." for every
// one and has no option for it. If KWin ever sets its title another way, that title is back and Gnomac still finds it.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static uint16_t title[80] = u"KDE Plasma — ";
// A QString over text it doesn't own, as QStringLiteral makes one: no data block, the text, its length
static struct { void *d; const uint16_t *text; int64_t len; } name = { 0, title, 0 };

// not for what KWin starts
__attribute__((constructor)) static void once(void) {
    if (!strcmp(program_invocation_short_name, "kwin_wayland")) unsetenv("LD_PRELOAD");
}

// KWayland::Client::XdgShellSurface::setTitle(const QString &)
void _ZN8KWayland6Client15XdgShellSurface8setTitleERK7QString(void *self, const void *kwins) {
    if (!name.len) {
        char host[65] = "";
        gethostname(host, 64);
        while (title[name.len]) name.len++;
        for (char *c = host; *c && *c != '.'; c++) title[name.len++] = *c;
    }
    void (*set)(void *, const void *) = dlsym(RTLD_NEXT, __func__);
    if (set) set(self, &name);
    (void)kwins;
}
