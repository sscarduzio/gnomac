#!/bin/bash
# cursor-check.sh: whose pointer the Mac shows over Linux's window: its own until there is a desktop, then a clear one until Linux sends a picture, its own again for a picture libkrun can't read, never one with no picture in it (macOS shows its arrow for that). No Linux, no window
cd "$(dirname "$0")" || exit 1; T=$(mktemp -d); trap 'rm -rf "$T"' EXIT; D=dep/libkrun
cat > "$T/c.m" <<'M'
#define main win_main
#include "win.m"
#undef main
static int seen(void) { CGImageRef i = [arrow.image CGImageForProposedRect:NULL context:nil hints:nil]; if (!i) return -1; NSBitmapImageRep *b = [[NSBitmapImageRep alloc] initWithCGImage:i]; int n = 0;
    for (int y = 0; y < b.pixelsHigh; y++) for (int x = 0; x < b.pixelsWide; x++) n += [b colorAtX:x y:y].alphaComponent > 0; return n; }
@interface T : View @end
@implementation T
static NSCursor *got; - (void)addCursorRect:(NSRect)r cursor:(NSCursor *)c { got = c; }
@end
static int ask(void) { got = nil; [view_ resetCursorRects]; if (!got || got == NSCursor.arrowCursor) return -2; arrow = got; return seen(); }
static int now(uint32_t w, uint32_t h, KrunBytes px) { cur(NULL, 0, w, h, 0, 0, px); [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.1]]; return ask(); }
int main(void) { @autoreleasepool { [NSApplication sharedApplication]; view_ = [[T alloc] initWithFrame:NSMakeRect(0, 0, 100, 100)]; W = 100; static uint32_t px[64 * 64]; for (int i = 0; i < 10; i++) px[i] = 0xffffffff;
    KrunBytes none = {0}, some = {.data = (void *)px, .len = sizeof px}; splash_show("x"); int boot = ask(); splash_lift(); int up = ask(), on = now(64, 64, some), off_ = now(0, 0, none), on2 = now(64, 64, some), bad = now(64, 64, none); splash_show("x"); int bye = ask();
    int ok = boot == -2 && !up && on > 0 && !off_ && on2 > 0 && bad == -2 && bye == -2;
    printf("%s: starting %d, desktop %d, a picture %d, hidden %d, a picture %d, unreadable %d, closing %d (visible pixels; -2 the Mac's own, -1 no picture in it)\n", ok ? "ok" : "WRONG", boot, up, on, off_, on2, bad, bye); return !ok; } }
M
clang -fobjc-arc -Wno-everything -I. -I$D/include -o "$T/c" "$T/c.m" clip.m camera.m splash.m capture.m wall.c -L$D/target/release -lkrun -Wl,-headerpad_max_install_names -framework AppKit -framework Carbon -framework Metal -framework QuartzCore -framework IOSurface -framework AVFoundation -framework CoreMedia -framework CoreVideo &&
    install_name_tool -change libkrun.2.dylib "$PWD/$D/target/release/libkrun.dylib" "$T/c" && codesign -f -s - "$T/c" 2>/dev/null && "$T/c"
