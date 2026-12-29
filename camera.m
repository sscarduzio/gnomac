// SPDX-License-Identifier: GPL-2.0-or-later
// The Mac's camera as an ordinary USB webcam in Linux, for which Fedora has all drivers: its USB/IP driver (vhci-hcd) takes a USB device from a
// socket, here one of the machine's own (vsock), and uvcvideo makes /dev/video0 of it. Raw 1280x720 NV12, as the Mac makes it.
// The Mac's camera, and its green light, are on only between a Linux program's start and stop. GNOMAC_CAMERA=fake: a made-up picture with a counter.
#import <AVFoundation/AVFoundation.h>
#import <AppKit/AppKit.h>
#import <sys/socket.h>
#import <sys/stat.h>
#import <sys/uio.h>
#import <sys/un.h>
enum { W = 1280, H = 720, SIZE = W * H * 3 / 2, PACKET = 48 << 10, STALL = -32, GONE = -104 }; // PACKET: USB 3's biggest: 29 make a picture, and Linux asks for as many at once, so a picture is one request; Linux's error numbers
#define W2(x) (x) & 255, (x) >> 8 & 255
#define W4(x) W2(x), (x) >> 16 & 255, (x) >> 24 & 255
static const uint8_t device[] = {18, 1, W2(0x300), 0xef, 2, 1, 9, W2(0x1d6b), W2(0x0102), W2(0x100), 1, 2, 0, 1};
static const uint8_t bos[] = {5, 15, W2(5 + 7 + 10), 2, 7, 16, 2, W4(0), 10, 16, 3, 0, W2(8), 3, 0, W2(0)}; // USB 3
static const uint8_t config[] = {9, 2, W2(9 + 8 + 9 + 13 + 17 + 9 + 9 + 14 + 27 + 30 + 6 + 9 + 7 + 6), 2, 1, 0, 0x80, 50,
    8, 11, 0, 2, 14, 3, 0, 2, 9, 4, 0, 0, 0, 14, 1, 0, 2, // one function; its control interface:
    13, 36, 1, W2(0x100), W2(13 + 17 + 9), W4(48000000), 1, 1, 17, 36, 2, 1, W2(0x201), 0, 0, W2(0), W2(0), W2(0), 2, 0, 0, 9, 36, 3, 2, W2(0x101), 0, 1, 0, // camera 1 -> USB 2
    9, 4, 1, 0, 0, 14, 2, 0, 0, 14, 36, 1, 1, W2(14 + 27 + 30 + 6), 0x81, 0, 2, 0, 0, 0, 1, 0, // the stream: one format, one size, 30 a second
    27, 36, 4, 1, 1, 'N', 'V', '1', '2', 0, 0, 16, 0, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71, 12, 1, 0, 0, 0, 0,
    30, 36, 5, 1, 0, W2(W), W2(H), W4(SIZE * 240), W4(SIZE * 240), W4(SIZE), W4(333333), 1, W4(333333), 6, 36, 13, 1, 1, 4,
    9, 4, 1, 1, 1, 14, 2, 0, 0, 7, 5, 0x81, 5, W2(1024), 1, 6, 48, 15, 2, W2(PACKET)}; // and its other setting, chosen while a program films: the pipe
static const uint8_t probe[26] = {W2(0), 1, 1, W4(333333), W2(0), W2(0), W2(0), W2(0), W2(0), W4(SIZE), W4(PACKET)};

typedef struct { uint32_t cmd, seq, dev, in, ep; union { struct { uint32_t flags, len, frame, packets, interval; uint8_t setup[8]; }; struct { uint32_t status, got, start, count; }; uint32_t unlink; uint32_t pad[7]; }; } Msg; // USB/IP's, big-endian
static int fd = -1; static dispatch_queue_t q; static bool allowed, on, real; static NSMutableArray<NSArray *> *asked; // Linux's waiting requests for a picture: number, packets
static NSData *now, *next; static size_t at; static uint8_t turn; static NSDate *seen; // the picture being sent, the newest one, how far, and when the camera gave one
static dispatch_source_t clock_;

static bool all(struct iovec *v, int n) {
    while (n) { ssize_t r = writev(fd, v, n); if (r < 0 && errno == EINTR) continue; if (r <= 0) return false;
        while (n && (size_t)r >= v->iov_len) { r -= v->iov_len; v++; n--; } if (n) { v->iov_base = (char *)v->iov_base + r; v->iov_len -= r; } }
    return true;
}
static void answer(uint32_t seq, int status, const void *a, size_t n) {
    Msg m = {htonl(3), htonl(seq)}; m.status = htonl(status); m.got = htonl((uint32_t)n); struct iovec v[] = {{&m, sizeof m}, {(void *)a, n}}; if (!all(v, 2)) shutdown(fd, SHUT_RDWR);
}
typedef struct { uint32_t offset, len, got, status; } Packet; // big-endian too
static void feed(void) {
    while (asked.count) {
        if (!now) { if (!next) return; now = next; next = nil; at = 0; turn ^= 1; }
        uint32_t s = [asked[0][0] unsignedIntValue], n = [asked[0][1] unsignedIntValue], got = 0; [asked removeObjectAtIndex:0];
        Packet p[128]; uint8_t h[128][2]; struct iovec v[2 * 128 + 2]; int k = 1;
        for (uint32_t i = 0; i < n; i++) { size_t m = MIN(PACKET - 2, SIZE - at); p[i] = (Packet){htonl(i * PACKET), htonl(PACKET)}; if (!m) continue; // each packet: two bytes of its own, then the picture goes on
            h[i][0] = 2; h[i][1] = 0x80 | turn | (at + m == SIZE) << 1; v[k++] = (struct iovec){h[i], 2}; v[k++] = (struct iovec){(char *)now.bytes + at, m}; p[i].got = htonl(m + 2); got += m + 2; at += m; }
        Msg m = {htonl(3), htonl(s)}; m.got = htonl(got); m.count = htonl(n); v[0] = (struct iovec){&m, sizeof m}; v[k++] = (struct iovec){p, n * sizeof *p};
        if (!all(v, k)) shutdown(fd, SHUT_RDWR); if (at == SIZE) now = nil;
    }
}
static void show(NSData *d) { if (on) { next = d; feed(); } } // a newer picture replaces one that waits: never a queue

@interface Cam : NSObject <AVCaptureVideoDataOutputSampleBufferDelegate> @end
@implementation Cam
- (void)captureOutput:(AVCaptureOutput *)o didOutputSampleBuffer:(CMSampleBufferRef)s fromConnection:(AVCaptureConnection *)c {
    CVPixelBufferRef p = CMSampleBufferGetImageBuffer(s); if (!on || !p || CVPixelBufferGetWidth(p) != W || CVPixelBufferGetHeight(p) != H || CVPixelBufferGetPlaneCount(p) != 2) return;
    NSMutableData *d = [NSMutableData dataWithLength:SIZE]; char *to = d.mutableBytes; CVPixelBufferLockBaseAddress(p, kCVPixelBufferLock_ReadOnly);
    for (int k = 0; k < 2; k++) { char *from = CVPixelBufferGetBaseAddressOfPlane(p, k); size_t step = CVPixelBufferGetBytesPerRowOfPlane(p, k); for (int y = 0; y < H >> k; y++, to += W) memcpy(to, from + y * step, W); }
    CVPixelBufferUnlockBaseAddress(p, kCVPixelBufferLock_ReadOnly); seen = [NSDate date]; show(d);
}
@end
static AVCaptureSession *session; static Cam *cam;
static void open_(void) { // on q
    AVCaptureDevice *d = [AVCaptureDevice defaultDeviceWithMediaType:AVMediaTypeVideo]; AVCaptureDeviceInput *i = d ? [AVCaptureDeviceInput deviceInputWithDevice:d error:nil] : nil;
    if (!on || session || !i) { if (!i) fprintf(stderr, "camera: the Mac has none\n"); return; }
    AVCaptureVideoDataOutput *o = [AVCaptureVideoDataOutput new]; [o setSampleBufferDelegate:cam = cam ?: [Cam new] queue:q];
    o.videoSettings = @{(id)kCVPixelBufferPixelFormatTypeKey: @(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange), (id)kCVPixelBufferWidthKey: @(W), (id)kCVPixelBufferHeightKey: @(H), AVVideoScalingModeKey: AVVideoScalingModeResizeAspect};
    session = [AVCaptureSession new]; [session addInput:i]; if ([session canSetSessionPreset:AVCaptureSessionPreset1280x720]) session.sessionPreset = AVCaptureSessionPreset1280x720; [session addOutput:o]; [session startRunning];
}
static void refused(void) {
    fprintf(stderr, "camera: macOS does not allow it: Linux sees black\n"); static dispatch_once_t once;
    dispatch_once(&once, ^{ dispatch_async(dispatch_get_main_queue(), ^{ CFUserNotificationDisplayNotice(0, 0, NULL, NULL, NULL, CFSTR("Linux cannot see you"),
        CFSTR("A Linux program wants to use the camera, but macOS does not allow it. Turn it on in System Settings > Privacy & Security > Camera, then open this app again."), NULL); }); });
}
static void set(bool want) { // on q
    want = want && allowed; if (on == want) return;
    on = want; now = next = nil; seen = nil; fprintf(stderr, "camera: %s\n", on ? "on" : "off");
    if (clock_) dispatch_source_cancel(clock_); clock_ = nil; [session stopRunning]; session = nil;
    if (!on) { [asked removeAllObjects]; return; }
    // black while the Mac gives nothing (no permission, no answer yet, no camera), or a program in Linux would hang; or the test's picture: red, with the
    // number of the picture as 16 squares, white for 1, and the same upside down below
    __block unsigned n = 0; dispatch_source_t t = clock_ = dispatch_source_create(DISPATCH_SOURCE_TYPE_TIMER, 0, DISPATCH_TIMER_STRICT, q); dispatch_source_set_timer(t, DISPATCH_TIME_NOW, NSEC_PER_SEC / 30, NSEC_PER_MSEC);
    dispatch_source_set_event_handler(t, ^{ if (real && seen && -seen.timeIntervalSinceNow < 1) return;
        NSMutableData *d = [NSMutableData dataWithLength:SIZE]; uint8_t *y = d.mutableBytes; memset(y, real ? 16 : 81, W * H); for (int i = W * H; i < SIZE; i += 2) { y[i] = real ? 128 : 90; y[i + 1] = real ? 128 : 240; }
        if (!real) for (int r = 0; r < 160; r++) for (int b = 0; b < 16; b++) memset(y + r * W + b * 80, (n >> b & 1) ^ r / 80 ? 235 : 16, 80);
        n++; show(d); });
    dispatch_resume(t); if (!real) return;
    AVAuthorizationStatus s = [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeVideo];
    if (s == AVAuthorizationStatusAuthorized) open_(); else if (s != AVAuthorizationStatusNotDetermined) refused();
    else [AVCaptureDevice requestAccessForMediaType:AVMediaTypeVideo completionHandler:^(BOOL yes) { dispatch_async(q, ^{ if (yes) open_(); else refused(); }); }];
}
static void control(uint32_t seq, const uint8_t *s) { // on q. s: type, request, value, index, length
    uint16_t what = s[0] << 8 | s[1], v = s[2] | s[3] << 8, max = s[6] | s[7] << 8; const void *a = NULL; size_t n = 0; uint8_t b[64];
    if (what == 0x8006 && v == 0x100) a = device, n = sizeof device;
    else if (what == 0x8006 && v == 0x200) a = config, n = sizeof config;
    else if (what == 0x8006 && v == 0xf00) a = bos, n = sizeof bos;
    else if (what == 0x8006 && v >> 8 == 3 && (v & 255) < 3) { const char *t = (v & 255) == 1 ? "Gnomac" : "Mac Camera"; b[1] = 3; n = 2; // as UTF-16
        if (!(v & 255)) b[n++] = 9, b[n++] = 4; else for (; *t; t++) b[n++] = *t, b[n++] = 0; b[0] = n; a = b; }
    else if (what >> 8 == 0x80 || what >> 8 == 0x81 || what >> 8 == 0x82) { if ((what & 255) == 6) return answer(seq, STALL, NULL, 0); b[0] = b[1] = 0; a = b; n = (what & 255) == 0 ? 2 : 1; } // status, configuration, interface
    else if (what >> 8 == 0xa1 && s[4] == 1 && (v == 0x100 || v == 0x200)) { a = probe; n = sizeof probe; if (s[1] == 0x85) b[0] = n, b[1] = 0, a = b, n = 2; if (s[1] == 0x86) b[0] = 3, a = b, n = 1; } // length, "can be read and set"
    else if (what >> 8 == 0xa1) return answer(seq, STALL, NULL, 0);
    else if (what == 0x010b && s[4] == 1) set(v == 1); // a program starts, or stops
    if (a) answer(seq, 0, a, MIN(n, max)); else { Msg m = {htonl(3), htonl(seq)}; m.got = htonl(max); struct iovec o = {&m, sizeof m}; all(&o, 1); }
}
static bool take(void *to, size_t n) { while (n) { ssize_t r = recv(fd, to, n, MSG_WAITALL); if (r < 0 && errno == EINTR) continue; if (r <= 0) return false; to = (char *)to + r; n -= r; } return true; }
static void serve(void) {
    Msg m; uint8_t out[4096];
    while (take(&m, sizeof m)) {
        uint32_t seq = ntohl(m.seq), len = ntohl(m.len), old = ntohl(m.unlink), n = ntohl(m.packets); bool in = ntohl(m.in), pic = ntohl(m.ep) == 1; NSData *s = [NSData dataWithBytes:m.setup length:8];
        if (ntohl(m.cmd) == 1) { if ((!in && (len > sizeof out || !take(out, len))) || (pic && (!in || n > 128 || len < n * PACKET || !take(out, n * sizeof(Packet))))) break;
            dispatch_async(q, ^{ if (!pic) return control(seq, s.bytes); [asked addObject:@[@(seq), @(n)]]; feed(); }); }
        else if (ntohl(m.cmd) == 2) dispatch_async(q, ^{ NSUInteger i = [asked indexOfObjectPassingTest:^BOOL(NSArray *a, NSUInteger i, BOOL *stop) { return [a[0] unsignedIntValue] == old; }]; if (i != NSNotFound) [asked removeObjectAtIndex:i];
            Msg a = {htonl(4), htonl(seq)}; a.status = htonl(i == NSNotFound ? 0 : GONE); struct iovec o = {&a, sizeof a}; all(&o, 1); });
        else break;
    }
    dispatch_sync(q, ^{ set(false); [asked removeAllObjects]; close(fd); fd = -1; });
}
void camera_allow(bool yes) { // the switch in the app, at any time. Off: the Mac's camera closes and the webcam is unplugged from Linux; on again, Linux's side has to connect again
    dispatch_async(q, ^{ allowed = yes; if (!yes) { set(false); if (fd >= 0) shutdown(fd, SHUT_RDWR); } });
}
void camera_start(const char *path) { // before Linux: its side connects once, /opt/gnomac/camera.py
    const char *e = getenv("GNOMAC_CAMERA"); real = !e || !*e; e = getenv("CAMERA"); allowed = e && !strcmp(e, "1"); asked = [NSMutableArray new]; q = dispatch_queue_create("camera", dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL, QOS_CLASS_USER_INTERACTIVE, 0));
    struct sockaddr_un a = {.sun_family = AF_UNIX}; strlcpy(a.sun_path, path, sizeof a.sun_path); unlink(path); int l = socket(AF_UNIX, SOCK_STREAM, 0); mode_t was = umask(077);
    if (bind(l, (void *)&a, sizeof a) || listen(l, 1)) perror("camera"); umask(was);
    [NSThread detachNewThreadWithBlock:^{ for (;;) { int c = accept(l, NULL, NULL); if (c < 0) return; __block bool yes; dispatch_sync(q, ^{ if ((yes = allowed)) fd = c; }); if (!yes) close(c); else @autoreleasepool { serve(); } } }];
}
