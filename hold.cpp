// Loaded into KWin (LD_PRELOAD). The virtual screen says "shown" on a timer of its own, before macOS has let go of the
// picture before; drawn into again at once it could tear. So that one goes back only HOLD ms after the next has come.
// The clean fix is a fence on the flush in Linux's virtio-gpu driver, for host blobs too.
#include <QCoreApplication>
#include <QTimer>
#include <cstring>
#include <dlfcn.h>
namespace KWin { class GraphicsBuffer { public: void ref(); void unref(); }; }
__attribute__((constructor)) static void only_kwin() { if (!strcmp(program_invocation_short_name, "kwin_wayland")) unsetenv("LD_PRELOAD"); } // its starter has to pass it on
static int hold()
{
#ifdef SWEEP
    int ms = 0; if (FILE *f = fopen("/tmp/hold", "r")) { if (fscanf(f, "%d", &ms)) {} fclose(f); } return ms;
#else
    static const int ms = qEnvironmentVariableIntValue("HOLD"); return ms;
#endif
}
// KWin::DrmFramebuffer's constructor: called for every picture that goes to the screen
#define CTOR "_ZN4KWin14DrmFramebufferC1ERKSt10shared_ptrINS_18DrmFramebufferDataEEPNS_14GraphicsBufferEONS_14FileDescriptorE"
extern "C" void shown(void *self, const void *data, KWin::GraphicsBuffer *b, void *fence) __asm__(CTOR);
extern "C" void shown(void *self, const void *data, KWin::GraphicsBuffer *b, void *fence)
{
    static const auto real = reinterpret_cast<decltype(&shown)>(dlsym(RTLD_NEXT, CTOR));
    static KWin::GraphicsBuffer *last;
    if (b && b != last) {
        b->ref();
        if (last) QTimer::singleShot(hold(), Qt::PreciseTimer, qApp, [p = last] { p->unref(); });
        last = b;
    }
    real(self, data, b, fence);
}
// Apps' pictures say "with transparency" (AR24) though a full-screen one has none; the virtual screen lists only XR24, the same bytes without.
// So KWin drew each full-screen app's picture once more instead of passing it on. The clean fix: AR24 in virtio-gpu's virtio_gpu_formats[].
enum : uint32_t { XR24 = 0x34325258, AR24 = 0x34325241, BIGGEST_POINTER = 512 }; // the mouse pointer's own plane does want AR24
constexpr uint64_t ROWS = 0, UNKNOWN = 0x00ffffffffffffff; // plain rows, which is what this screen means by a layout it doesn't name
namespace KWin {
class FormatModifierMap { public: bool containsFormat(uint32_t format, uint64_t layout) const; };
bool FormatModifierMap::containsFormat(uint32_t format, uint64_t layout) const
{
    static const auto real = reinterpret_cast<bool (*)(const FormatModifierMap *, uint32_t, uint64_t)>(dlsym(RTLD_NEXT, "_ZNK4KWin17FormatModifierMap14containsFormatEjm"));
    return real(this, format, layout) || (layout == ROWS && (format == AR24 || format == XR24) && real(this, XR24, UNKNOWN));
}
}
extern "C" int drmModeAddFB2(int fd, uint32_t w, uint32_t h, uint32_t format, const uint32_t bo[4], const uint32_t pitch[4], const uint32_t offset[4], uint32_t *id, uint32_t flags)
{
    static const auto real = reinterpret_cast<decltype(&drmModeAddFB2)>(dlsym(RTLD_NEXT, __func__));
    return real(fd, w, h, format == AR24 && w > BIGGEST_POINTER ? XR24 : format, bo, pitch, offset, id, flags);
}
