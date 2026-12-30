// SPDX-License-Identifier: GPL-2.0-or-later
// From the engine's hold.cpp (gnomac-krun), where its numbers were measured; the check at the start is Gnomac's.
// Loaded into KWin (LD_PRELOAD). The virtual screen says "shown" on a timer of its own, before macOS has let go of the
// picture before; drawn into again at once it could tear. So that one goes back only HOLD ms after the next has come.
// The clean fix is a fence on the flush in Linux's virtio-gpu driver, for host blobs too.
#include <QCoreApplication>
#include <QTimer>
#include <algorithm>
#include <chrono>
#include <cstring>
#include <dlfcn.h>
#include <fcntl.h>
#include <unistd.h>
namespace KWin { class GraphicsBuffer { public: void ref(); void unref(); }; }
constexpr int HOLD = 25;
// KWin::DrmFramebuffer's constructor: called for every picture that goes to the screen
#define CTOR "_ZN4KWin14DrmFramebufferC1ERKSt10shared_ptrINS_18DrmFramebufferDataEEPNS_14GraphicsBufferEONS_14FileDescriptorE"
extern "C" void shown(void *self, const void *data, KWin::GraphicsBuffer *b, void *fence) __asm__(CTOR);
extern "C" void shown(void *self, const void *data, KWin::GraphicsBuffer *b, void *fence)
{
    static const auto real = reinterpret_cast<decltype(&shown)>(dlsym(RTLD_NEXT, CTOR));
    static KWin::GraphicsBuffer *last;
    if (b && b != last) {
        b->ref();
        if (last) QTimer::singleShot(HOLD, Qt::PreciseTimer, qApp, [p = last] { p->unref(); });
        last = b;
    }
    real(self, data, b, fence);
}
// Apps' pictures say "with transparency" (AR24) though a full-screen one has none; the virtual screen lists only XR24, the same bytes without.
// So KWin drew each full-screen app's picture once more instead of passing it on. The clean fix: AR24 in virtio-gpu's virtio_gpu_formats[].
enum : uint32_t { XR24 = 0x34325258, AR24 = 0x34325241, BIGGEST_POINTER = 512 }; // the mouse pointer's own plane does want AR24
constexpr uint64_t ROWS = 0, UNKNOWN = 0x00ffffffffffffff; // plain rows, which is what this screen means by a layout it doesn't name
static qint64 handed; // when an app's picture was last passed on, ms
static qint64 now() { return std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::steady_clock::now().time_since_epoch()).count(); }
namespace KWin {
class FormatModifierMap { public: bool containsFormat(uint32_t format, uint64_t layout) const; };
bool FormatModifierMap::containsFormat(uint32_t format, uint64_t layout) const
{
    static const auto real = reinterpret_cast<bool (*)(const FormatModifierMap *, uint32_t, uint64_t)>(dlsym(RTLD_NEXT, "_ZNK4KWin17FormatModifierMap14containsFormatEjm"));
    if (real(this, format, layout)) return true;
    if (layout != ROWS || (format != AR24 && format != XR24) || !real(this, XR24, UNKNOWN)) return false;
    handed = now(); return true;
}
}
extern "C" int drmModeAddFB2(int fd, uint32_t w, uint32_t h, uint32_t format, const uint32_t bo[4], const uint32_t pitch[4], const uint32_t offset[4], uint32_t *id, uint32_t flags)
{
    static const auto real = reinterpret_cast<decltype(&drmModeAddFB2)>(dlsym(RTLD_NEXT, __func__));
    return real(fd, w, h, format == AR24 && w > BIGGEST_POINTER ? XR24 : format, bo, pitch, offset, id, flags);
}
// KWin starts each picture as late as it dares, by how long the last ones took to draw. One passed on takes no time, so it starts too late for
// the app's next picture. The same two numbers as in Gnomac (guest/kde/through.c, measured there): 2 ms to draw while passing on, 4 ms spare.
// And KWin's guess is the average plus twice the spread: one slow picture (an app starts, the Mac is busy) has it work two refreshes ahead for ten
// seconds and more, and Firefox in a window then loses every fifth picture of a video. The median of the last ones stays calm, yet follows a KWin that is always slow.
static int64_t took[15]; static unsigned drawn;
extern "C" void _ZN4KWin13RenderJournal3addENSt6chrono8durationIlSt5ratioILl1ELl1000000000EEEES5_(void *self, int64_t t, int64_t at)
{
    static const auto real = reinterpret_cast<void (*)(void *, int64_t, int64_t)>(dlsym(RTLD_NEXT, __func__));
    took[drawn++ % 15] = t; real(self, t, at);
}
static int64_t median() { int64_t t[15]; std::copy(took, took + 15, t); std::nth_element(t, t + 7, t + 15); return t[7]; }
extern "C" int64_t _ZNK4KWin13RenderJournal6resultEv(const void *self)
{
    static const auto real = reinterpret_cast<int64_t (*)(const void *)>(dlsym(RTLD_NEXT, __func__));
    return now() - handed < 100 ? 2000000 : drawn < 15 ? real(self) : std::min(real(self), std::max<int64_t>(8000000, median()));
}
extern "C" void _ZN4KWin10RenderLoop27setPresentationSafetyMarginENSt6chrono8durationIlSt5ratioILl1ELl1000000000EEEE(void *self, int64_t)
{
    static const auto real = reinterpret_cast<void (*)(void *, int64_t)>(dlsym(RTLD_NEXT, __func__));
    real(self, 4000000);
}
// Fedora's updates bring other KWins than the one this was written for. One without these functions, or one that crashed with this file in it
// (its starter then starts it again), runs without: pictures may tear, but there is a desktop.
__attribute__((constructor)) static void check(int, char **argv, char **)
{
    if (strcmp(program_invocation_short_name, "kwin_wayland")) return; // the starter: has to pass this on
    unsetenv("LD_PRELOAD");
    bool fits = true;
    for (const char *f : {CTOR, "_ZN4KWin14GraphicsBuffer3refEv", "_ZN4KWin14GraphicsBuffer5unrefEv", "_ZNK4KWin17FormatModifierMap14containsFormatEjm",
             "_ZNK4KWin13RenderJournal6resultEv", "_ZN4KWin13RenderJournal3addENSt6chrono8durationIlSt5ratioILl1ELl1000000000EEEES5_",
             "_ZN4KWin10RenderLoop27setPresentationSafetyMarginENSt6chrono8durationIlSt5ratioILl1ELl1000000000EEEE"})
        fits = fits && dlsym(RTLD_NEXT, f);
    char once[128]; snprintf(once, sizeof once, "%s/gnomac-kwin-%d", getenv("XDG_RUNTIME_DIR") ?: "/nowhere", getppid());
    if (fits && close(open(once, O_CREAT | O_EXCL | O_WRONLY | O_CLOEXEC, 0600)) == 0) return;
    fprintf(stderr, "gnomac: KWin runs without our picture timing: %s\n", fits ? "it crashed with it" : "this version is not the one it is for");
    execv("/proc/self/exe", argv);
}
