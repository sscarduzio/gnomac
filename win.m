// SPDX-License-Identifier: GPL-2.0-or-later
// Starts a Linux machine with libkrun and shows its whole screen in one Mac window. Linux's pictures are never copied on the way:
// the memory Linux's GPU work drew into is the texture that is put on the window.
// win DISK SEED NET-SOCKET WIDTH HEIGHT
#include <dlfcn.h>
#import <Carbon/Carbon.h>
#import <AppKit/AppKit.h>
#import <Metal/Metal.h>
#import <QuartzCore/CAMetalLayer.h>
#import <IOSurface/IOSurface.h>
#import <QuartzCore/QuartzCore.h>
#include <libkrun.h>
#include <objc/runtime.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <fcntl.h>
#include <stdatomic.h>
#include "splash.h"
#include "capture.h"
#include "wall.h"
void krun_gpu_display_changed(void); // ours, in dep/libkrun
void clip_start(void), woke(void); // clip.m
void camera_start(const char *path), camera_allow(bool yes); // camera.m
void krun_snd_microphone_allow(bool yes); // libkrun

static _Atomic int W, H, Hz = 60, Dpi = 192; // 96 for each step of the Mac's own scale: desktops then choose exactly 2 on Retina, 1 elsewhere
static _Atomic bool told; // the app says what is going on
static id<MTLDevice> gpu; static id<MTLCommandQueue> queue; static id<MTLRenderPipelineState> pipe_; static CAMetalLayer *layer;
static NSMutableDictionary<NSNumber *, id<MTLTexture>> *shared; static uint32_t next_id = 1;
static id<MTLTexture> front, plain; static uint8_t *cpu; static dispatch_queue_t draw; static _Atomic int waiting, flips, shown;

static bool tell(void *u, KrunStr s) { fwrite(s.data, 1, s.len, stderr); return true; }
static KrunPushStrVtable tell_v = KRUN_VTABLE(KrunPushStrVtable, .drop = NULL, .push = tell);
#define TRY(x) do { KrunError e = NULL; x; if (e) { fprintf(stderr, "%s: ", #x); KrunVtableHandle h = KRUN_TEMP_OBJ(KRUN_PUSH_STR_TYPE_TAG, &tell_v, NULL); \
    krun_error_message(e, &h); fputc('\n', stderr); exit(1); } } while (0)

// --- the screen
static _Atomic int early, late, checked, colours; // TEAR=1: with one colour a picture, those with two colours when they arrive (not drawn yet) and after they were shown (drawn over too soon)
static bool torn(id<MTLTexture> t, uint32_t *c) { const uint32_t *p = (void *)((char *)t.buffer.contents + t.bufferOffset); size_t r = t.bufferBytesPerRow / 4; *c = p[r * 20 + 960];
    for (int y = 20; y < t.height; y += 40) for (int x = 40; x < t.width; x += 300) if (p[r * y + x] != *c) return true; return false; }
static void put(id<MTLTexture> t) { // the newest picture wins; one waits at most
    static int tear = -1; if (tear < 0) tear = getenv("TEAR") != NULL;
    if (tear && t.buffer) { static uint32_t last; uint32_t c; checked++; early += torn(t, &c); colours += c != last; last = c; }
    @synchronized (layer) { front = t; }
    flips++;
    if (atomic_exchange(&waiting, 1)) return;
    dispatch_async(draw, ^{ @autoreleasepool {
        id<CAMetalDrawable> d = [layer nextDrawable]; waiting = 0;
        id<MTLTexture> t; @synchronized (layer) { t = front; }
        if (!d || !t) return;
        MTLRenderPassDescriptor *p = [MTLRenderPassDescriptor new];
        p.colorAttachments[0].texture = d.texture; p.colorAttachments[0].loadAction = MTLLoadActionDontCare; p.colorAttachments[0].storeAction = MTLStoreActionStore;
        id<MTLCommandBuffer> c = [queue commandBuffer]; id<MTLRenderCommandEncoder> e = [c renderCommandEncoderWithDescriptor:p];
        [e setRenderPipelineState:pipe_]; [e setFragmentTexture:t atIndex:0]; [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3]; [e endEncoding];
        if (tear && t.buffer) [c addCompletedHandler:^(id<MTLCommandBuffer> x) { uint32_t k; late += torn(t, &k); }];
        [c presentDrawable:d]; [c commit]; shown++;
    } });
}
// Linux's memory itself is what the window server shows. REDRAW=1 draws it into a picture of ours first, to compare.
static CALayer *direct; static __unsafe_unretained id shown_now; static NSMutableDictionary<NSNumber *, id> *surfaces; static id on_surface; static _Atomic int same, busy; static _Atomic bool had; // had: there was a desktop
// The last page of a picture's memory says "macOS still shows this"; virglrenderer waits for it (at most 40 ms) before Linux's GPU work writes to the picture
static char held_key; static void hold_it(id surf, uint32_t yes) { id<MTLBuffer> b = objc_getAssociatedObject(surf, &held_key); if (b) atomic_store((_Atomic uint32_t *)((char *)b.contents + b.length - getpagesize()), yes); }
static char stuck_key; // on a surface that macOS had not let go of in time
static void let_go(id old, int ms) { // macOS doesn't tell, so look; now and then it never lets go of one (or only much later), so not longer than two pictures
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 3 * NSEC_PER_MSEC), dispatch_get_global_queue(QOS_CLASS_USER_INTERACTIVE, 0), ^{ if (old == shown_now) return; if (ms < 34 && IOSurfaceIsInUse((__bridge IOSurfaceRef)old)) let_go(old, ms + 3); else { if (ms >= 34) objc_setAssociatedObject(old, &stuck_key, @YES, OBJC_ASSOCIATION_RETAIN); hold_it(old, 0); } }); }
// IOSurfaceAddress is a private key: a surface over memory that exists already
static id surface(id<MTLBuffer> b, size_t w, size_t h, size_t row, uint32_t format) {
    id s = CFBridgingRelease(IOSurfaceCreate((__bridge CFDictionaryRef)@{@"IOSurfaceWidth": @(w), @"IOSurfaceHeight": @(h), @"IOSurfaceBytesPerRow": @(row), @"IOSurfaceBytesPerElement": @4,
        @"IOSurfacePixelFormat": @(format), @"IOSurfaceAllocSize": @(b.length), @"IOSurfaceAddress": @((uint64_t)b.contents)}));
    if (s) objc_setAssociatedObject(s, &held_key, b, OBJC_ASSOCIATION_RETAIN); return s; }
static void show(id surf) {
    static id last; flips++;
    if (splash_up()) { IOSurfaceRef f = (__bridge IOSurfaceRef)surf; if (splash_desktop(IOSurfaceGetBaseAddress(f), IOSurfaceGetBytesPerRow(f), (int)IOSurfaceGetWidth(f), (int)IOSurfaceGetHeight(f))) { had = true; splash_lift(); } }
    if (surf == last && !direct.hidden) { same++; return; } // Linux reports a picture for every refresh, new or not
    busy += IOSurfaceIsInUse((__bridge IOSurfaceRef)surf); id old = last; last = shown_now = surf; hold_it(surf, 1); // Linux drew over a picture that macOS had not let go of
    [CATransaction begin]; CATransaction.disableActions = YES; direct.hidden = NO; direct.contents = surf; [CATransaction commit]; [CATransaction flush]; shown++; if (old) let_go(old, 3);
}
static KrunResult info(void *u, uint32_t i, KrunDisplayInfoWriter w, KrunError *e) {
    krun_display_info_writer_size(w, W, H); krun_display_info_writer_refresh_rate(w, Hz); krun_display_info_writer_dpi(w, Dpi); krun_display_info_writer_destroy(w); return 0; }
static KrunResult conf(void *u, uint32_t s, uint32_t w, uint32_t h, uint32_t f, KrunError *e) {
    fprintf(stderr, "screen by copy, %ux%u format %u\n", w, h, f); free(cpu); cpu = calloc(w * h, 4);
    MTLTextureDescriptor *d = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:f == 1 || f == 2 ? MTLPixelFormatBGRA8Unorm : MTLPixelFormatRGBA8Unorm width:w height:h mipmapped:NO];
    plain = [gpu newTextureWithDescriptor:d]; return 0; }
static KrunResult off(void *u, uint32_t s, KrunError *e) { fprintf(stderr, "screen off\n"); if (had) splash_show("Closing your desktop"); return 0; }
static KrunResult al(void *u, uint32_t s, uint32_t *r, KrunError *e) { *r = 0; return 0; }
static KrunResult fb(void *u, uint32_t f, KrunBytesMut *r, KrunError *e) { r->data = cpu; r->len = plain.width * plain.height * 4; return 0; }
static KrunResult pf(void *u, uint32_t s, uint32_t f, const KrunRect *r, KrunError *e) {
    [plain replaceRegion:MTLRegionMake2D(0, 0, plain.width, plain.height) mipmapLevel:0 withBytes:cpu bytesPerRow:plain.width * 4];
    bool desktop = splash_desktop(cpu, plain.width * 4, (int)plain.width, (int)plain.height);
    if (desktop) splash_lift(); else if (had) splash_show("Closing your desktop"); else if (!told) splash_say("Starting Linux");
    if (!direct.hidden) { [CATransaction begin]; CATransaction.disableActions = YES; direct.hidden = YES; [CATransaction commit]; [CATransaction flush]; }
    put(plain); return 0; }
static KrunResult imp(void *u, const int fd[4], KrunDmabufInfo i, uint32_t *r, KrunError *e) {
    struct stat st; fstat(fd[0], &st); size_t n = st.st_size; void *p = mmap(NULL, n, PROT_READ | PROT_WRITE, MAP_SHARED, fd[0], 0); close(fd[0]);
    if (p == MAP_FAILED) return KRUN_ERROR_DISPLAY_BACKEND_UNSPECIFIED_ERROR;
    id<MTLBuffer> b = [gpu newBufferWithBytesNoCopy:p length:n options:MTLResourceStorageModeShared deallocator:^(void *q, NSUInteger l) { munmap(q, l); }];
    MTLTextureDescriptor *d = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:(i.fourcc & 0xff) == 'A' && (i.fourcc >> 8 & 0xff) == 'B' ? MTLPixelFormatRGBA8Unorm : MTLPixelFormatBGRA8Unorm width:i.width height:i.height mipmapped:NO];
    d.storageMode = MTLStorageModeShared; d.usage = MTLTextureUsageShaderRead;
    id<MTLTexture> t = [b newTextureWithDescriptor:d offset:i.planes[0].offset bytesPerRow:i.planes[0].stride];
    fprintf(stderr, "picture %u: %ux%u %.4s row %u, %zu bytes, texture %s\n", next_id, i.width, i.height, (char *)&i.fourcc, i.planes[0].stride, n, t ? "ok" : "FAILED");
    if (!t) return KRUN_ERROR_DISPLAY_BACKEND_UNSPECIFIED_ERROR;
    *r = next_id++; shared[@(*r)] = t; splash_say("Loading your desktop");
    if (!getenv("REDRAW") && !getenv("TEAR") && !i.planes[0].offset) surfaces[@(*r)] = surface(b, i.width, i.height, i.planes[0].stride, t.pixelFormat == MTLPixelFormatRGBA8Unorm ? 'RGBA' : 'BGRA');
    return 0; }
static KrunResult rel(void *u, uint32_t i, KrunError *e) { [shared removeObjectForKey:@(i)]; [surfaces removeObjectForKey:@(i)]; return 0; } // ponytail: macOS may show a freed picture for one refresh; keep the last one if that is ever seen
static id<MTLTexture> on;
static KrunResult cs(void *u, uint32_t s, uint32_t i, const KrunRect *r, KrunError *e) { @autoreleasepool { on = shared[@(i)]; // libkrun's thread empties no pool of its own
    id o = surfaces[@(i)]; IOSurfaceRef f = (__bridge IOSurfaceRef)o; // One that stays in use without being shown would cost Linux 36 ms each time it comes round, every fourth picture: a new one over the same memory starts at 0
    if (o != shown_now && objc_getAssociatedObject(o, &stuck_key)) surfaces[@(i)] = surface(objc_getAssociatedObject(o, &held_key), IOSurfaceGetWidth(f), IOSurfaceGetHeight(f), IOSurfaceGetBytesPerRow(f), IOSurfaceGetPixelFormat(f)) ?: o;
    on_surface = surfaces[@(i)]; } return 0; }
static KrunResult pd(void *u, uint32_t s, const KrunRect *r, KrunError *e) { @autoreleasepool { if (on_surface) show(on_surface); else put(on); } return 0; }
static NSCursor *arrow; static NSView *view_; static uint32_t picture; // Linux's own pointer picture on the Mac's pointer, so it never lags. None: Linux draws its own into the desktop, and the Mac's is clear
static NSImage *clear(void) { NSImage *n = [[NSImage alloc] initWithSize:NSMakeSize(16, 16)]; // with no picture in it macOS shows its arrow
    NSBitmapImageRep *b = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL pixelsWide:16 pixelsHigh:16 bitsPerSample:8 samplesPerPixel:4 hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:0 bitsPerPixel:0];
    memset(b.bitmapData, 0, b.bytesPerRow * 16); [n addRepresentation:b]; return n; }
static void cur(void *u, uint32_t s, uint32_t cw, uint32_t ch, uint32_t x, uint32_t y, KrunBytes px) {
    NSImage *m; if (px.len) { CGDataProviderRef d = CGDataProviderCreateWithCFData((__bridge CFDataRef)[NSData dataWithBytes:px.data length:px.len]); CGColorSpaceRef c = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGImageRef i = CGImageCreate(cw, ch, 8, 32, cw * 4, c, kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst, d, NULL, false, kCGRenderingIntentDefault); m = [[NSImage alloc] initWithCGImage:i size:NSZeroSize]; CGImageRelease(i); CGColorSpaceRelease(c); CGDataProviderRelease(d); }
    uint32_t sum = 0; for (size_t i = 0; i + 4 <= px.len; i += 4) sum = sum * 31 + *(const uint32_t *)((const char *)px.data + i); // which picture; 0: nothing to see
    dispatch_async(dispatch_get_main_queue(), ^{ picture = sum; double k = view_.bounds.size.width / W; NSImage *n = m ?: clear(); if (m) n.size = NSMakeSize(cw * k, ch * k);
        arrow = !m && cw ? NSCursor.arrowCursor : [[NSCursor alloc] initWithImage:n hotSpot:NSMakePoint(MIN(x, cw) * k, MIN(y, ch) * k)]; // a size without pixels: libkrun can't read the picture, and Linux draws none
        [view_.window invalidateCursorRectsForView:view_]; }); }
static KrunDisplayContextVtable ctx_v = KRUN_VTABLE(KrunDisplayContextVtable, .display_info = info, .configure_scanout_frame = conf, .disable_scanout = off, .alloc_frame = al, .frame_buffer = fb,
    .present_frame = pf, .import_dmabuf = imp, .release_dmabuf = rel, .configure_scanout_dmabuf = cs, .present_dmabuf = pd, .set_cursor = cur);
// Linux's icon in the Dock and in ⌘Tab: a sign for its desktop on a dark tile over the machine's name, so that it isn't taken for the app, nor one Linux for another.
// Our own are the gnome for GNOME and a green O of pixels, after Omarchy's, for Omarchy. KDE's is its logo, a registered trademark of KDE e.V., and stands for nothing but KDE
static NSBezierPath *path(const char *d) { // of an SVG's: M (and lines from there), C, Z, all absolute
    NSBezierPath *p = [NSBezierPath bezierPath]; int n; double v[6]; for (char c; (c = *d); d += n) { d++; n = 0;
        if (c == 'M') for (BOOL on = NO; sscanf(d, "%lf%*[ ,]%lf%n", v, v + 1, &n) == 2; on = YES, d += n, n = 0) { NSPoint q = NSMakePoint(v[0], v[1]); if (on) [p lineToPoint:q]; else [p moveToPoint:q]; }
        else if (c == 'C') while (sscanf(d, "%lf %lf %lf %lf %lf %lf%n", v, v + 1, v + 2, v + 3, v + 4, v + 5, &n) == 6) { [p curveToPoint:NSMakePoint(v[4], v[5]) controlPoint1:NSMakePoint(v[0], v[1]) controlPoint2:NSMakePoint(v[2], v[3])]; d += n; n = 0; }
        else if (c == 'Z') [p closePath]; }
    return p; }
static void fill(NSBezierPath *p, uint32_t top, uint32_t bottom) { NSColor *(^c)(uint32_t) = ^(uint32_t x) { return [NSColor colorWithSRGBRed:(x >> 16) / 255. green:(x >> 8 & 255) / 255. blue:(x & 255) / 255. alpha:1]; };
    [[[NSGradient alloc] initWithStartingColor:c(top) endingColor:c(bottom)] drawInBezierPath:p angle:90]; } // y grows downwards here
static void sign(const char *desktop) { // in the logo's own 1024 units
    if (!strcmp(desktop, "omarchy")) { static const char o[15][10] = {"..22211..", ".2222111.", "332...111", "333...211", "333...221", "333...222", "433...222", "443...322", "444...332", "444...333", "544...333", "554...433", "555...443", ".5555444.", "..55544.."};
        const uint32_t c[] = {0xE3F2CC, 0xBFE098, 0x93CB58, 0x5C8440, 0x274A34}; NSGraphicsContext.currentContext.shouldAntialias = NO; for (int y = 0; y < 15; y++) for (int x = 0; x < 9; x++) if (o[y][x] != '.') fill([NSBezierPath bezierPathWithRect:NSMakeRect(512 + (x - 4.5) * 42, 500 + (y - 7.5) * 42, 42.5, 42.5)], c[o[y][x] - '1'], c[o[y][x] - '1']); return; }
    if (!strcmp(desktop, "kde")) { fill([NSBezierPath bezierPathWithRoundedRect:NSMakeRect(212, 200, 600, 600) xRadius:130 yRadius:130], 0x1D99F3, 0x1D99F3); NSBezierPath *p = path("M117.5,200 116,200.5 100,200 99,198 94.5,176 94,175.5 88,173.5 81,170 59,183 57.5,182 46.5,171 46,170 46.5,169 58.5,151 59.5,149 59.5,148 56.5,142 54,134.5 30,128 29.5,127 29.5,111 31,109.5 52,105.5 55,104 57.5,97 60.5,92 47,70 48,68.5 59,57.5 60,57 63,58.5 82,71.5 87,69 90,68 90.5,79 83,83.5 79,86.5 74,92 69.5,98 67.5,102 64.5,111 63.5,117 63.5,124 64.5,131 65.5,135 67.5,140 70,144 71.5,147 77,153 85,159.5 90,162 96,164.5 100,165.5 107,166.5 112,166 118,165.5 122,164.5 128,162 136,157.5 140,154 144,149.5 147.5,145 149,142 150,142 161,158 164,157.5 164.5,158 171,169 172,171 171.5,172 160,183.5 158,183 138,170 137,169.5 130,173.5 124,175.5 123.5,176 118.5,198ZM165.5,149 162,150 125,95.5 124.5,96 124.5,97 124.5,144 121,145 100,148.5 96,148.5 95.5,148 95.5,32 96,31.5 98,31 120,28.5 124,28.5 124.5,29 124.5,78 125,79 162,29.5 189,35.5 192,37 153.5,87 153.5,88 191.5,140 191,141Z");
        NSAffineTransform *t = [NSAffineTransform transform]; [t translateXBy:212 yBy:200]; [t scaleBy:600 / 225.]; [p transformUsingAffineTransform:t]; fill(p, 0xFFFFFF, 0xFFFFFF); return; }
    fill(path("M297 440C290 440 734 440 727 440C741 580 693 678 615.2 720C567.9 744.5 537.8 755 512 790C486.2 755 456.1 744.5 408.8 720C331 678 283 580 297 440Z"), 0xFFFFFF, 0xCBD6EA); // docs/logo.svg's gnome
    [[NSColor colorWithSRGBRed:1 green:0.70 blue:0.36 alpha:1] set]; [[NSBezierPath bezierPathWithOvalInRect:NSMakeRect(454, 442, 116, 100)] fill];
    fill(path("M304 450C349 325 419 220 534 180C629 148 716 185 742 270C694 242 654 260 659 310C664 355 694 392 720 450Z"), 0x5BE584, 0x1FA344); fill([NSBezierPath bezierPathWithRoundedRect:NSMakeRect(262, 394, 500, 76) xRadius:38 yRadius:38], 0x2CC257, 0x15803A); }
static NSImage *icon_of(NSString *name, const char *desktop) {
    return [NSImage imageWithSize:NSMakeSize(512, 512) flipped:NO drawingHandler:^(NSRect r) {
        NSBezierPath *tile = [NSBezierPath bezierPathWithRoundedRect:NSMakeRect(50, 50, 412, 412) xRadius:93 yRadius:93];
        [[[NSGradient alloc] initWithStartingColor:[NSColor colorWithSRGBRed:0.23 green:0.25 blue:0.32 alpha:1] endingColor:[NSColor colorWithSRGBRed:0.06 green:0.07 blue:0.10 alpha:1]] drawInBezierPath:tile angle:-90];
        [NSGraphicsContext saveGraphicsState]; NSAffineTransform *t = [NSAffineTransform transform]; [t translateXBy:256 - 512 * 0.4 yBy:308 + 500 * 0.4]; [t scaleXBy:0.4 yBy:-0.4]; [t concat]; sign(desktop); [NSGraphicsContext restoreGraphicsState];
        NSMutableParagraphStyle *p = [NSMutableParagraphStyle new]; p.alignment = NSTextAlignmentCenter; p.lineBreakMode = NSLineBreakByTruncatingTail; NSDictionary *a; CGFloat size = 92;
        do a = @{NSFontAttributeName: [NSFont systemFontOfSize:size weight:NSFontWeightBold], NSForegroundColorAttributeName: NSColor.whiteColor, NSParagraphStyleAttributeName: p}; while ([name sizeWithAttributes:a].width > 372 && (size -= 4) > 52);
        CGFloat h = [name sizeWithAttributes:a].height; [name drawInRect:NSMakeRect(70, 122 - h / 2, 372, h) withAttributes:a]; return YES; }]; }

// The name under it. macOS has no public call for that; without this one, or should it fail, the app's name stays
static void call_it(NSString *name) { CFTypeRef (*asn)(void) = dlsym(RTLD_DEFAULT, "_LSGetCurrentApplicationASN"); OSStatus (*set)(int, CFTypeRef, CFStringRef, CFStringRef, void *) = dlsym(RTLD_DEFAULT, "_LSSetApplicationInformationItem");
    CFStringRef *key = dlsym(RTLD_DEFAULT, "_kLSDisplayNameKey"); CFTypeRef me = asn ? asn() : NULL; if (me && set && key) set(-2, me, *key, (__bridge CFStringRef)name, NULL); }

static uint32_t one(void *u) { return 1; }
static uint64_t feat(void *u) { return 3; }
static KrunDisplayContext mk(void *u, KrunError *e) { return krun_vtable_handle_new(KRUN_DISPLAY_CONTEXT_TYPE_TAG, &ctx_v, NULL); }
static KrunDisplayBackendVtable back_v = KRUN_VTABLE(KrunDisplayBackendVtable, .max_displays = one, .features = feat, .create_context = mk);

// --- keyboard, mouse, and a touchpad for what the Mac's trackpad scrolls
enum { KEYBOARD = 1, MOUSE, PAD }; enum { PAD_MM = 100, PAD_MAX = 100000000 }; // steps to a mm, and so many that no finger ever comes to an edge
typedef struct { int fd[2], kind; } In; static In kbd, mouse, pad; static const double PAD_POINT = PAD_MM / 10.517; // steps for a point on the screen: libinput makes 10.517 points of a mm
static void ev(In *i, int type, int code, int value) { KrunInputEvent e = {type, code, value}; write(i->fd[1], &e, sizeof e); }
static void syn(In *i) { ev(i, 0, 0, 0); }
static KrunResult txt(KrunBytesMut b, uint8_t *r, const char *s) { size_t n = MIN(strlen(s), b.len); memcpy(b.data, s, n); *r = n; return 0; }
static KrunResult nam(void *u, KrunBytesMut b, uint8_t *r, KrunError *e) { return txt(b, r, (char *[]){"Gnomac keyboard", "Gnomac mouse", "Gnomac touchpad"}[((In *)u)->kind - 1]); }
static KrunResult ser(void *u, KrunBytesMut b, uint8_t *r, KrunError *e) { return txt(b, r, "gnomac"); }
static KrunResult ids(void *u, KrunInputDeviceIds *i, KrunError *e) { int k = ((In *)u)->kind; *i = (KrunInputDeviceIds){k == KEYBOARD ? 5 : 6, 0x4852, k, 1}; return 0; } // the keyboard as if by Bluetooth: while someone types on a built-in one, libinput stops the touchpad, which the Mac doesn't
static KrunResult cap(void *u, uint8_t t, KrunBytesMut b, uint8_t *r, KrunError *e) {
    int top = 0;
#define BIT(n) do { int x = n; if (x / 8 < b.len) { b.data[x / 8] |= 1 << x % 8; top = MAX(top, x / 8 + 1); } } while (0)
    memset(b.data, 0, b.len);
    if (((In *)u)->kind == PAD) { if (t == 1) { BIT(0x110); BIT(0x111); BIT(0x145); BIT(0x14a); BIT(0x14d); } if (t == 3) { BIT(0); BIT(1); BIT(0x2f); BIT(0x35); BIT(0x36); BIT(0x39); } }
    else if (((In *)u)->kind == MOUSE) { if (t == 1) for (int c = 0x110; c < 0x115; c++) BIT(c); if (t == 2) { BIT(6); BIT(8); BIT(11); BIT(12); } if (t == 3) { BIT(0); BIT(1); } }
    else if (t == 1) for (int c = 1; c < 249; c++) BIT(c);
    *r = top; return 0; }
static KrunResult absi(void *u, uint8_t a, KrunInputAbsInfo *i, KrunError *e) { bool p = ((In *)u)->kind == PAD; *i = (KrunInputAbsInfo){0, !p ? 32767 : a == 0x2f ? 1 : a == 0x39 ? 65535 : PAD_MAX, 0, 0, p && a != 0x2f && a != 0x39 ? PAD_MM : 0}; return 0; }
static KrunResult prop(void *u, KrunBytesMut b, uint8_t *r, KrunError *e) { *r = ((In *)u)->kind == PAD; if (*r) b.data[0] = 1; return 0; }
static KrunEventRx note(void *u, KrunError *e) { return krun_event_rx_from_fd(((In *)u)->fd[0], 0, 0); }
static KrunResult nex(void *u, bool *some, KrunInputEvent *r, KrunError *e) { *some = read(((In *)u)->fd[0], r, sizeof *r) == sizeof *r; return 0; }
static KrunInputEventSourceVtable src_v = KRUN_VTABLE(KrunInputEventSourceVtable, .notification_event = note, .next_event = nex);
static KrunInputEventSource src(void *u, KrunError *e) { return krun_vtable_handle_new(KRUN_INPUT_EVENT_SOURCE_TYPE_TAG, &src_v, u); }
static KrunInputBackendVtable in_v = KRUN_VTABLE(KrunInputBackendVtable, .device_name = nam, .serial_number = ser, .device_ids = ids, .event_capabilities = cap, .abs_info = absi, .properties = prop, .create_event_source = src);
static KrunInputDevice input(In *i, int kind) { i->kind = kind; pipe(i->fd); fcntl(i->fd[0], F_SETFL, O_NONBLOCK); fcntl(i->fd[1], F_SETFL, O_NONBLOCK); return krun_input_device_new(krun_vtable_handle_new(KRUN_INPUT_BACKEND_TYPE_TAG, &in_v, i)); }

static const uint8_t keys[128] = { // Mac key code -> Linux key code
    30, 31, 32, 33, 35, 34, 44, 45, 46, 47, 86, 48, 16, 17, 18, 19, 21, 20, 2, 3, 4, 5, 7, 6, 13, 10, 8, 12, 9, 11, 27, 24, 22, 26, 23, 25, 28, 38, 36, 40, 37, 39, 43, 51, 53, 49, 50, 52,
    15, 57, 41, 14, 0, 1, 126, 125, 42, 58, 56, 29, 54, 100, 97, 0, 187, 83, 0, 55, 0, 78, 0, 69, 0, 0, 0, 98, 96, 0, 74, 188, 189, 117, 82, 79, 80, 81, 75, 76, 77, 71, 190, 72, 73, 0, 0, 0,
    63, 64, 65, 61, 66, 67, 0, 87, 0, 183, 186, 184, 0, 68, 0, 88, 0, 185, 110, 102, 104, 111, 62, 107, 60, 109, 59, 105, 106, 108, 103, 0};

@interface View : NSView @end
@implementation View
- (BOOL)acceptsFirstResponder { return YES; }
- (void)resetCursorRects { if (splash_up()) return; // no desktop yet: the Mac's arrow
    [self addCursorRect:self.bounds cursor:arrow ?: (arrow = [[NSCursor alloc] initWithImage:clear() hotSpot:NSZeroPoint])]; }
- (BOOL)acceptsFirstMouse:(NSEvent *)e { return YES; }
static bool held[256], option; // option: left ⌥ is Super and ⌘ is Alt; right ⌥ stays for symbols
static int linux_code(int c) { return option && c == 58 ? 125 : option && (c == 54 || c == 55) ? 56 : keys[c]; }
// on European (ISO) keyboards the Mac names the key left of 1 and the one beside the left Shift the other way round
static int linux_key(NSEvent *e) { int k = e.keyCode < 128 ? linux_code(e.keyCode) : 0; if (e.keyCode != 10 && e.keyCode != 50) return k;
    CGEventRef c = e.CGEvent; int64_t t = c ? CGEventGetIntegerValueField(c, kCGKeyboardEventKeyboardType) : 0; // each keyboard has its own; an event of our tests has none
    return KBGetLayoutType((SInt16)(t ?: LMGetKbdType())) == kKeyboardISO ? 41 + 86 - k : k; }
- (void)key:(NSEvent *)e down:(int)d { int k = linux_key(e); if (k) { held[k] = d; ev(&kbd, 1, k, d); syn(&kbd); } }
- (void)letGo { [self lift]; for (int k = 0; k < 256; k++) if (held[k]) { held[k] = false; ev(&kbd, 1, k, 0); syn(&kbd); } } // Cmd-Tab: the Mac tells another window that Cmd is up
- (void)keyDown:(NSEvent *)e { if (!e.isARepeat && !capture_key(e)) [self key:e down:1]; }
- (void)keyUp:(NSEvent *)e { [self key:e down:0]; }
- (BOOL)performKeyEquivalent:(NSEvent *)e { if (e.type != NSEventTypeKeyDown) return NO; NSUInteger both = NSEventModifierFlagControl | NSEventModifierFlagCommand; // ⌃⌘: what the menu has (full screen) is the Mac's, the rest is Linux's
    if ((e.modifierFlags & both) == both && [NSApp.mainMenu performKeyEquivalent:e]) return YES; [self keyDown:e]; return YES; }
- (void)flagsChanged:(NSEvent *)e {
    static const int bit[][2] = {{55, 8}, {54, 16}, {56, 2}, {60, 4}, {58, 32}, {61, 64}, {59, 1}, {62, 0x2000}};
    for (int i = 0; i < 8; i++) if (e.keyCode == bit[i][0]) [self key:e down:(e.modifierFlags & bit[i][1]) != 0]; [self performSelector:@selector(look) withObject:nil afterDelay:0.3]; }
// another window may get the "up" of ⌘ ⇧ ⌥ ⌃, or we the "down" after we let go of all: while Linux has one down, ask the Mac whether it still is
- (void)look { static const NSUInteger mod[][3] = {{NSEventModifierFlagCommand, 55, 54}, {NSEventModifierFlagShift, 56, 60}, {NSEventModifierFlagOption, 58, 61}, {NSEventModifierFlagControl, 59, 62}};
    [NSObject cancelPreviousPerformRequestsWithTarget:self selector:_cmd object:nil]; bool any = false; NSUInteger on = NSEvent.modifierFlags;
    for (int i = 0; i < 4; i++) for (int j = 1; j < 3; j++) { int k = linux_code((int)mod[i][j]); if (!held[k]) continue;
        if (on & mod[i][0]) any = true; else { held[k] = false; ev(&kbd, 1, k, 0); syn(&kbd); } }
    if (any) [self performSelector:_cmd withObject:nil afterDelay:0.3]; }
- (void)move:(NSEvent *)e { NSPoint p = [self convertPoint:e.locationInWindow fromView:nil]; NSSize s = self.bounds.size;
    ev(&mouse, 3, 0, MAX(0, MIN(32767, p.x / s.width * 32767))); ev(&mouse, 3, 1, MAX(0, MIN(32767, (1 - p.y / s.height) * 32767))); syn(&mouse); }
- (void)mouseMoved:(NSEvent *)e { [self move:e]; }
- (void)mouseDragged:(NSEvent *)e { [self move:e]; }
- (void)rightMouseDragged:(NSEvent *)e { [self move:e]; }
- (void)button:(int)b down:(int)d at:(NSEvent *)e { [self move:e]; ev(&mouse, 1, b, d); syn(&mouse); }
- (void)mouseDown:(NSEvent *)e { [self button:0x110 down:1 at:e]; }
- (void)mouseUp:(NSEvent *)e { [self button:0x110 down:0 at:e]; }
- (void)rightMouseDown:(NSEvent *)e { [self button:0x111 down:1 at:e]; }
- (void)rightMouseUp:(NSEvent *)e { [self button:0x111 down:0 at:e]; }
// Two fingers on Linux's touchpad move as far as the page is to go. So programs know where a scroll ends (back and forward by a swipe). libinput wants
// to see 1.6 mm before it takes a movement for one, and throws away more than 20 mm in 12 ms: it gets the first before the Mac's points, and never the second
static double at_[2], owed[2], sent; static int stage; static bool over; enum { UP, DOWN, MOVING };
- (void)frame:(bool)down { for (int i = 0; i < 2; i++) { ev(&pad, 3, 0x2f, i); if (!down || !stage) ev(&pad, 3, 0x39, down ? i : -1); for (int a = 0; a < 2 && down; a++) ev(&pad, 3, 0x35 + a, at_[a] + (a ? 0 : i * 20 * PAD_MM)); }
    for (int a = 0; a < 2 && down; a++) ev(&pad, 3, a, at_[a]); if (!down || !stage) { ev(&pad, 1, 0x14a, down); ev(&pad, 1, 0x14d, down); } syn(&pad); sent = CACurrentMediaTime(); }
- (void)lift { owed[0] = owed[1] = over = 0; if (stage) [self frame:false]; stage = UP; }
- (void)flow { static bool waits; if (waits) return; double ms = (CACurrentMediaTime() - sent) * 1000, most = MAX(fabs(owed[0]), fabs(owed[1])), k = MIN(1, MIN(ms, 16) * PAD_MM / most); int a = fabs(owed[1]) >= fabs(owed[0]);
    if (most && (!stage || ms >= 4)) switch (stage) {
        case UP: at_[0] = at_[1] = PAD_MAX / 2; [self frame:true]; stage = DOWN; break;
        case DOWN: for (int i = 0; i < 2; i++) { at_[a] += copysign(i ? 1 : 2 * PAD_MM, owed[a]); [self frame:true]; } stage = MOVING; break;
        default: for (int i = 0; i < 2; i++) { double d = owed[i] * k; at_[i] += d; owed[i] -= d; } [self frame:true]; }
    if (stage && MAX(fabs(owed[0]), fabs(owed[1])) >= 1) { waits = true; dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 4 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{ waits = false; [self flow]; }); }
    else if (over) [self lift]; }
- (void)fingers:(NSEvent *)e { static double way[2]; double d[] = {-e.scrollingDeltaX, -e.scrollingDeltaY}; NSEventPhase p = e.phase, m = e.momentumPhase, end = NSEventPhaseEnded | NSEventPhaseCancelled; SEL lift = @selector(finish);
    if (p & (NSEventPhaseBegan | NSEventPhaseMayBegin)) { [self lift]; way[0] = way[1] = 0; }
    if (m && (!stage || over)) return;
    [NSObject cancelPreviousPerformRequestsWithTarget:self selector:lift object:nil];
    for (int a = 0; a < 2; a++) { owed[a] += d[a] * PAD_POINT; way[a] += fabs(d[a]); } if (d[0] || d[1]) [self flow];
    if (m & end || ((m || p & end) && way[0] > way[1] && way[0] > 0.35 * self.bounds.size.width)) [self finish]; // sideways it ends as soon as Chrome (0.3 of its width) would go back: not a second later
    else if (p & end) [self performSelector:lift withObject:nil afterDelay:0.1]; } // else it runs on as the Mac does, in every program
- (void)finish { over = stage; [self flow]; }
- (void)wheel:(NSEvent *)e { static double y, x; double k = e.hasPreciseScrollingDeltas ? 1 : 120; y += e.scrollingDeltaY * k; x -= e.scrollingDeltaX * k; int a = y, b = x; y -= a; x -= b;
    if (a) ev(&mouse, 2, 11, a); if (b) ev(&mouse, 2, 12, b); if (a || b) syn(&mouse); }
// Up and down it is a mouse's fine wheel, which every program scrolls as far as the Mac does; many take a touchpad's for 4 to 12 times as much
- (void)scrollWheel:(NSEvent *)e { static double way[2]; static bool side; if (e.phase & (NSEventPhaseBegan | NSEventPhaseMayBegin)) way[0] = way[1] = side = 0;
    if (way[0] + way[1] < 30) { way[0] += fabs(e.scrollingDeltaX); way[1] += fabs(e.scrollingDeltaY); bool was = side; side = e.phase && way[0] > way[1]; if (was && !side) [self lift]; } // the first 30 points say which way it goes
    if (side && (e.phase | e.momentumPhase)) [self fingers:e]; else [self wheel:e]; } // a mouse's wheel has neither
- (void)updateTrackingAreas { for (NSTrackingArea *a in self.trackingAreas) [self removeTrackingArea:a];
    [self addTrackingArea:[[NSTrackingArea alloc] initWithRect:NSZeroRect options:NSTrackingMouseMoved | NSTrackingActiveInKeyWindow | NSTrackingInVisibleRect owner:self userInfo:nil]]; }
@end

// Linux's screen is as big as the window. Asked once the size has settled; until then the old picture is stretched.
@interface Sizer : NSObject <NSWindowDelegate> @end
@implementation Sizer
- (void)windowDidResignKey:(NSNotification *)n { [(View *)[n.object contentView] letGo]; }
- (BOOL)windowShouldClose:(NSWindow *)w { [NSApp terminate:nil]; return NO; }
- (void)windowDidResize:(NSNotification *)n { [NSObject cancelPreviousPerformRequestsWithTarget:self]; [self performSelector:@selector(tell:) withObject:n.object afterDelay:0.2]; }
- (void)tell:(NSWindow *)w { NSSize s = [w.contentView convertSizeToBacking:w.contentView.bounds.size]; int x = (int)s.width & ~7, y = (int)s.height & ~1; // Linux's modes are multiples of 8 wide
    if (w.inLiveResize) { [self performSelector:@selector(tell:) withObject:w afterDelay:0.2]; return; }
    if (x < 640 || y < 400 || (x == W && y == H)) return;
    W = x; H = y; dispatch_async(draw, ^{ layer.drawableSize = CGSizeMake(x, y); }); krun_gpu_display_changed(); }
@end

static bool has(const char *d) { const char *s = getenv("SKIP"); return !(s && strstr(s, d)); }
static void option_super(bool on) { [(View *)view_ letGo]; option = on; capture_ask(!on); }
// tests: a line on vm/ctl becomes an event for the window: "click X Y", "move X Y", "scroll DY [DX PHASE]" (1 began, 2 goes on, 4 ended, 16 + these: running on; none: a mouse's fine wheel), "wheel N", "key CODE [FLAGS]", "chord CODE FLAGS", "hold CODE", "lost", "size W H", "full", "boot", "about", "settings", "front PID" (lets that program come to the front), "close", "shot", "camera 1|0", "mic 1|0", "cmd_capture 1|0", "option_super 1|0", "captured" (says on stderr who has the shortcuts), "pointer" (whose the pointer is, and its picture) (points from the top left; Mac key codes)
static void control(NSWindow *w) {
    mkfifo("vm/ctl", 0600); FILE *f = fopen("vm/ctl", "r+"); char l[100];
    while (f && fgets(l, sizeof l, f)) {
        double a = 0, b = 0, d = 0; char c[16] = ""; sscanf(l, "%15s %lf %lf %lf", c, &a, &b, &d); NSString *cmd = @(c); l[strcspn(l, "\n")] = 0; const char *rest = l + MIN(4, strlen(l));
        dispatch_sync(dispatch_get_main_queue(), ^{ static NSPoint at;
            NSEvent *(^m)(NSEventType) = ^(NSEventType t) { return [NSEvent mouseEventWithType:t location:at modifierFlags:0 timestamp:0 windowNumber:w.windowNumber context:nil eventNumber:0 clickCount:1 pressure:1]; };
            if ([cmd isEqual:@"click"] || [cmd isEqual:@"move"]) { at = NSMakePoint(a, w.contentView.bounds.size.height - b); [w.contentView mouseMoved:m(NSEventTypeMouseMoved)]; }
            if ([cmd isEqual:@"click"]) { [w.contentView mouseDown:m(NSEventTypeLeftMouseDown)]; [w.contentView mouseUp:m(NSEventTypeLeftMouseUp)]; } // not through the window: one in the background may keep them
            if ([cmd isEqual:@"size"]) [w setContentSize:NSMakeSize(a, b)];
            if ([cmd isEqual:@"wake"]) woke();
            if ([cmd isEqual:@"camera"]) camera_allow(a == 1); // the app's switches: off until it says otherwise, here or with CAMERA=1 and MIC=1
            if ([cmd isEqual:@"mic"]) krun_snd_microphone_allow(a == 1);
            if ([cmd isEqual:@"cmd_capture"]) capture_allow(a == 1);
            if ([cmd isEqual:@"option_super"]) option_super(a == 1);
            if ([cmd isEqual:@"captured"]) capture_say();
            if ([cmd isEqual:@"pointer"]) fprintf(stderr, "pointer: %s\n", splash_up() || arrow == NSCursor.arrowCursor ? "the Mac's" : !picture ? "clear" : [NSString stringWithFormat:@"Linux's %08x", picture].UTF8String);
            if ([cmd isEqual:@"hold"]) { [(View *)w.contentView key:[NSEvent keyEventWithType:NSEventTypeKeyDown location:NSZeroPoint modifierFlags:0 timestamp:0 windowNumber:w.windowNumber context:nil characters:@"" charactersIgnoringModifiers:@"" isARepeat:NO keyCode:a] down:1]; [w.delegate windowDidResignKey:[NSNotification notificationWithName:@"" object:w]]; } // pressed, then another window
            if ([cmd isEqual:@"lost"]) [w.contentView flagsChanged:[NSEvent keyEventWithType:NSEventTypeFlagsChanged location:NSZeroPoint modifierFlags:NSEventModifierFlagCommand | 8 timestamp:0 windowNumber:w.windowNumber context:nil characters:@"" charactersIgnoringModifiers:@"" isARepeat:NO keyCode:55]]; // ⌘ down, and no "up" ever
            if ([cmd isEqual:@"close"]) dispatch_async(dispatch_get_main_queue(), ^{ [w performClose:nil]; });
            if ([cmd isEqual:@"about"]) [NSApp orderFrontStandardAboutPanel:nil];
            if ([cmd isEqual:@"say"]) { told = true; splash_say(rest); } // the app sets Linux up: what it is doing
            if ([cmd isEqual:@"settings"]) splash_settings();
            if ([cmd isEqual:@"front"] && NSApp.active) { NSRunningApplication *p = [NSRunningApplication runningApplicationWithProcessIdentifier:(pid_t)a]; // "Gnomac Settings": macOS lets no program to the front unless the one there agrees
                if (p) { [NSApp yieldActivationToApplication:p]; [p activateFromApplication:NSRunningApplication.currentApplication options:0]; } }
            if ([cmd isEqual:@"boot"]) splash_toggle(); // as the menu does
            if ([cmd isEqual:@"shot"] && direct.contents) { IOSurfaceRef f = (__bridge IOSurfaceRef)direct.contents; int x = (int)IOSurfaceGetWidth(f), y = (int)IOSurfaceGetHeight(f); // vm/shot.png, also while the Mac is locked
                CGColorSpaceRef rgb = CGColorSpaceCreateWithName(kCGColorSpaceSRGB); CGContextRef g = CGBitmapContextCreate(IOSurfaceGetBaseAddress(f), x, y, 8, IOSurfaceGetBytesPerRow(f), rgb, kCGImageAlphaNoneSkipFirst | kCGBitmapByteOrder32Little);
                CGImageRef i = CGBitmapContextCreateImage(g); [[[[NSBitmapImageRep alloc] initWithCGImage:i] representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:@"vm/shot.png" atomically:YES]; CGImageRelease(i); CGContextRelease(g); CGColorSpaceRelease(rgb); }
            if ([cmd isEqual:@"full"]) [w toggleFullScreen:nil];
            if ([cmd isEqual:@"scroll"]) { CGEventRef e = CGEventCreateScrollWheelEvent(NULL, kCGScrollEventUnitPixel, 2, (int)a, (int)b); int p = d; if (p) CGEventSetIntegerValueField(e, p & 16 ? kCGScrollWheelEventMomentumPhase : kCGScrollWheelEventScrollPhase, p & 16 ? (p & 4 ? 3 : p & 15) : p); [w.contentView scrollWheel:[NSEvent eventWithCGEvent:e]]; CFRelease(e); }
            if ([cmd isEqual:@"wheel"]) { CGEventRef e = CGEventCreateScrollWheelEvent(NULL, kCGScrollEventUnitLine, 1, (int)a); [w.contentView scrollWheel:[NSEvent eventWithCGEvent:e]]; CFRelease(e); }
            if ([cmd isEqual:@"chord"]) { // "chord CODE FLAGS": with ⇧ ⌃ ⌥ ⌘ (NSEventModifierFlags) held, by AppKit's own way to the window
                static const int mod[][3] = {{56, 1 << 17, 2}, {59, 1 << 18, 1}, {58, 1 << 19, 32}, {55, 1 << 20, 8}}; __block NSUInteger on = 0;
                void (^k)(NSEventType, int) = ^(NSEventType t, int code) { [NSApp postEvent:[NSEvent keyEventWithType:t location:NSZeroPoint modifierFlags:on timestamp:0 windowNumber:w.windowNumber context:nil characters:@"" charactersIgnoringModifiers:@"" isARepeat:NO keyCode:code] atStart:NO]; };
                for (int i = 0; i < 4; i++) if ((int)b & mod[i][1]) { on |= mod[i][1] | mod[i][2]; k(NSEventTypeFlagsChanged, mod[i][0]); }
                k(NSEventTypeKeyDown, a); k(NSEventTypeKeyUp, a);
                for (int i = 0; i < 4; i++) if ((int)b & mod[i][1]) { on &= ~(NSUInteger)(mod[i][1] | mod[i][2]); k(NSEventTypeFlagsChanged, mod[i][0]); } }
            if ([cmd isEqual:@"key"]) for (int d = 1; d >= 0; d--)
                [w.contentView performSelector:d ? @selector(keyDown:) : @selector(keyUp:) withObject:[NSEvent keyEventWithType:d ? NSEventTypeKeyDown : NSEventTypeKeyUp location:NSZeroPoint modifierFlags:(NSUInteger)b
                    timestamp:0 windowNumber:w.windowNumber context:nil characters:@"" charactersIgnoringModifiers:@"" isARepeat:NO keyCode:a]];
        });
    }
}
static void machine(char **av) {
    TRY(krun_init_log(2, getenv("DEBUG") ? KRUN_LOG_LEVEL_DEBUG : KRUN_LOG_LEVEL_WARN, KRUN_LOG_STYLE_AUTO, 0, &e));
    KrunMmioDeviceManager m = krun_mmio_device_manager_new();
    KrunConsoleBuilder cb = krun_console_device_builder(); int none[2]; pipe(none); int n = none[0], log = open(getenv("SERIAL") ?: "serial.log", O_WRONLY | O_CREAT | O_TRUNC, 0644);
    TRY(krun_console_builder_add_default_console(cb, n, log, log, &e)); KrunConsoleDevice c; TRY(c = krun_console_builder_build(cb, &e)); krun_mmio_device_manager_add(m, c);
    KrunBlockDevice b; TRY(b = krun_block_device_new(KRUN_STR("root"), KRUN_PATH(av[1]), strstr(av[1], ".img") ? KRUN_DISK_FORMAT_RAW : KRUN_DISK_FORMAT_QCOW2, &e)); krun_block_device_set_sync_mode(b, getenv("SYNC") ? atoi(getenv("SYNC")) : KRUN_SYNC_MODE_BARRIER); // barrier: a power cut can cost the newest writes, never their order. SYNC=2, full: all that Linux has flushed survives, at a seventh of the speed for many small files
    krun_mmio_device_manager_add(m, b);
    KrunBlockDevice s; TRY(s = krun_block_device_new(KRUN_STR("seed"), KRUN_PATH(av[2]), KRUN_DISK_FORMAT_RAW, &e)); krun_block_device_set_read_only(s, true); krun_mmio_device_manager_add(m, s);
    if (getenv("DISK2")) { KrunBlockDevice d; TRY(d = krun_block_device_new(KRUN_STR("second"), KRUN_PATH(getenv("DISK2")), KRUN_DISK_FORMAT_RAW, &e)); // /dev/vdc: Gnomac installs Omarchy on it
        krun_block_device_set_sync_mode(d, getenv("SYNC") ? atoi(getenv("SYNC")) : KRUN_SYNC_MODE_BARRIER); krun_mmio_device_manager_add(m, d); }
    uint8_t mac[] = {0x5a, 0x94, 0xef, 0xe4, 0x0c, 0xee}; KrunNetDevice net;
    TRY(net = krun_net_device_new_unixgram_path(KRUN_STR("net0"), KRUN_PATH(av[3]), mac, 1 | 2 | 1 << 7 | 1 << 10 | 1 << 11 | 1 << 14, KRUN_NET_FLAGS_VFKIT, &e)); krun_mmio_device_manager_add(m, net);
    KrunRngDevice r; TRY(r = krun_rng_device_new(&e)); krun_mmio_device_manager_add(m, r);
    KrunBalloonDevice o; TRY(o = krun_balloon_device_new(&e)); krun_balloon_device_set_free_page_reporting_mode(o, KRUN_FREE_PAGE_REPORTING_MODE_REPLACE); krun_mmio_device_manager_add(m, o); // memory that Linux frees goes back to the Mac; the default mode gives nothing back
    if (getenv("SHARE")) { KrunFsDevice f; TRY(f = krun_fs_device_new(KRUN_STR("mac"), KRUN_PATH(getenv("SHARE")), &e)); // real permissions, and all belongs to Linux's first user
        TRY(krun_fs_device_set_permission_semantics(f, KRUN_PERMISSION_SEMANTICS_LINUX_SIMPLIFIED_FIXED_OWNER, &e)); TRY(krun_fs_device_set_fixed_owner(f, 1000, 1000, &e)); TRY(krun_fs_device_set_cache_timeouts(f, 900, 900, &e)); TRY(krun_fs_device_set_cache_policy(f, KRUN_CACHE_POLICY_KEEP_UNCHANGED, &e)); /* what the Mac changes shows within a second */ krun_mmio_device_manager_add(m, f); }
    if (has("camera")) { KrunVsockDevice v; TRY(v = krun_vsock_device_new(3, 0, &e)); krun_vsock_device_add_unix_port(v, 5610, KRUN_PATH("vm/camera.sock"), false); krun_vsock_device_add_unix_port(v, 5611, KRUN_PATH("vm/open.sock"), false); /* "Gnomac Settings" in Linux: the app listens there */ krun_mmio_device_manager_add(m, v); }
    if (has("snd")) { KrunSndDevice a; TRY(a = krun_snd_device_new(&e)); krun_mmio_device_manager_add(m, a); }
    if (has("gpu")) { KrunGpuDevice g; TRY(g = krun_gpu_device_new(KRUN_GPU_CAPSET_VENUS, &e)); krun_gpu_device_set_shm_size(g, 8ull << 30);
    krun_gpu_device_set_display_backend(g, krun_vtable_handle_new(KRUN_DISPLAY_BACKEND_TYPE_TAG, &back_v, NULL)); krun_mmio_device_manager_add(m, g); }
    if (has("input")) { krun_mmio_device_manager_add(m, input(&kbd, KEYBOARD)); krun_mmio_device_manager_add(m, input(&mouse, MOUSE)); krun_mmio_device_manager_add(m, input(&pad, PAD)); }
    KrunPayload p; TRY(p = krun_payload_load_firmware(KRUN_PATH(getenv("EFI") ?: "/opt/homebrew/share/krunkit/KRUN_EFI.silent.fd"), KRUN_STR(""), &e));
    KrunVmmBuilder v = krun_vmm_builder_new(); TRY(krun_vmm_builder_vcpus(v, getenv("CPUS") ? atoi(getenv("CPUS")) : 6, &e)); TRY(krun_vmm_builder_ram_mib(v, getenv("RAM") ? atoi(getenv("RAM")) : (int)MIN(16384, NSProcessInfo.processInfo.physicalMemory >> 21), &e)); krun_vmm_builder_payload(v, p); krun_vmm_builder_devices(v, m);
    krun_vmm_builder_reset_exit_code(v, 10); // Restart in Linux: start.sh's caller starts it again
    TRY(krun_vmm_builder_add_serial_console(v, n, log, &e)); // the firmware waits for a serial port for ever
    KrunVmm vm; TRY(vm = krun_vmm_builder_build(v, &e)); TRY(krun_vmm_run_and_exit(vm, &e));
}

int main(int ac, char **av) { @autoreleasepool {
    if (ac < 2) execl([NSBundle.mainBundle.resourcePath stringByAppendingString:@"/start.sh"].fileSystemRepresentation, "start.sh", NULL); // double-clicked: comes back here with arguments
    if (ac < 6) { fprintf(stderr, "win DISK SEED NET-SOCKET WIDTH HEIGHT\n"); return 1; }
    wall(av[1], av[3]); // before anything of Linux's, and for good
    W = atoi(av[4]); H = atoi(av[5]);
    gpu = MTLCreateSystemDefaultDevice(); queue = [gpu newCommandQueue]; shared = [NSMutableDictionary new]; surfaces = [NSMutableDictionary new]; draw = dispatch_queue_create("draw", DISPATCH_QUEUE_SERIAL);
    NSError *err; id<MTLLibrary> l = [gpu newLibraryWithSource:@"#include <metal_stdlib>\nusing namespace metal; struct V { float4 p [[position]]; float2 t; };\n"
        "vertex V v(uint i [[vertex_id]]) { float2 q = float2(i << 1 & 2, i & 2); return {float4(q * float2(2, -2) + float2(-1, 1), 0, 1), q}; }\n"
        "fragment float4 f(V i [[stage_in]], texture2d<float> t [[texture(0)]]) { constexpr sampler s(filter::linear); return float4(t.sample(s, i.t).rgb, 1); }" options:nil error:&err];
    MTLRenderPipelineDescriptor *pd_ = [MTLRenderPipelineDescriptor new]; pd_.vertexFunction = [l newFunctionWithName:@"v"]; pd_.fragmentFunction = [l newFunctionWithName:@"f"]; pd_.colorAttachments[0].pixelFormat = MTLPixelFormatBGRA8Unorm;
    pipe_ = [gpu newRenderPipelineStateWithDescriptor:pd_ error:&err]; if (!pipe_) { NSLog(@"%@", err); return 1; }
    NSApplication *app = NSApplication.sharedApplication; app.activationPolicy = NSApplicationActivationPolicyRegular;
    CGFloat k = NSScreen.mainScreen.backingScaleFactor; Dpi = (int)(96 * k); Hz = (int)NSScreen.mainScreen.maximumFramesPerSecond ?: 60; NSRect rc = NSMakeRect(0, 0, W / k, H / k);
    NSWindow *w = [[NSWindow alloc] initWithContentRect:rc styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable backing:NSBackingStoreBuffered defer:NO];
    w.title = getenv("TITLE") ? @(getenv("TITLE")) : [NSBundle.mainBundle objectForInfoDictionaryKey:@"CFBundleName"] ?: @"Gnomac"; if (getenv("TITLE")) { NSString *n = w.title; app.applicationIconImage = icon_of(n, getenv("DESKTOP") ?: ""); dispatch_async(dispatch_get_main_queue(), ^{ call_it(n); }); } w.contentMinSize = NSMakeSize(400, 300); static Sizer *sizer; w.delegate = sizer = [Sizer new]; w.collectionBehavior = NSWindowCollectionBehaviorFullScreenPrimary; [w center];
    View *view = [[View alloc] initWithFrame:rc]; view_ = view; layer = [CAMetalLayer layer]; layer.device = gpu; layer.pixelFormat = MTLPixelFormatBGRA8Unorm; layer.drawableSize = CGSizeMake(W, H); layer.opaque = YES;
    view.layer = layer; view.wantsLayer = YES;
    direct = [CALayer layer]; direct.hidden = YES; direct.opaque = YES; direct.contentsGravity = kCAGravityResize; direct.frame = layer.bounds; direct.autoresizingMask = kCALayerWidthSizable | kCALayerHeightSizable; [layer addSublayer:direct]; w.contentView = view; [w makeFirstResponder:view]; [w makeKeyAndOrderFront:nil]; splash_menu(); splash_button(w); splash_show("Getting ready"); if (getenv("FULL")) { [app activateIgnoringOtherApps:YES]; [w toggleFullScreen:nil]; }
    [NSTimer scheduledTimerWithTimeInterval:5 repeats:YES block:^(NSTimer *t) { int f = atomic_exchange(&flips, 0), s = atomic_exchange(&shown, 0); if (f) fprintf(stderr, "a second: %.1f from Linux, %.1f shown, %.1f the same again; %d drawn over while on screen\n", f / 5., s / 5., atomic_exchange(&same, 0) / 5., atomic_exchange(&busy, 0));
        if (checked) fprintf(stderr, "of %d: new colour %d, two colours on arrival %d, after showing %d\n", atomic_exchange(&checked, 0), atomic_exchange(&colours, 0), atomic_exchange(&early, 0), atomic_exchange(&late, 0)); }];
    signal(SIGTERM, SIG_IGN); static dispatch_source_t term; term = dispatch_source_create(DISPATCH_SOURCE_TYPE_SIGNAL, SIGTERM, 0, dispatch_get_main_queue()); dispatch_source_set_event_handler(term, ^{ [NSApp terminate:nil]; }); dispatch_resume(term); // as polite as closing the window
    [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyUp handler:^(NSEvent *e) { if (e.modifierFlags & NSEventModifierFlagCommand) [view keyUp:e]; return e; }]; // with ⌘ held AppKit tells no window that a key is up: Linux would think it still down
    static id busy_; busy_ = [NSProcessInfo.processInfo beginActivityWithOptions:NSActivityUserInitiatedAllowingIdleSystemSleep | NSActivityLatencyCritical reason:@"Linux is running"]; // else App Nap stops Linux for seconds while its window is covered; without "latency critical" all its threads still fall to priority 20 after 30 to 40 s, and a busy Mac stops it for up to 0.3 s
    const char *sup = getenv("OPTION_SUPER"), *cap = getenv("CMD_CAPTURE"); capture_start(w, ^{ [view letGo]; }); option_super(sup && !strcmp(sup, "1")); capture_allow(!cap || strcmp(cap, "0"));
    const char *mic = getenv("MIC"); krun_snd_microphone_allow(mic && !strcmp(mic, "1"));
    camera_start("vm/camera.sock"); [NSThread detachNewThreadWithBlock:^{ machine(av); }]; [NSThread detachNewThreadWithBlock:^{ control(w); }]; clip_start();
    [app run];
} }
