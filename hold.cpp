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
