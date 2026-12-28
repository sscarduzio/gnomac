// Can VideoToolbox decode VP9 one frame at a time, as VA-API asks for it, hidden frames included?
// vt FILE.ivf [show]   prints the md5 of each picture (NV12); `show` asks for each hidden frame's picture afterwards
#import <Foundation/Foundation.h>
#import <VideoToolbox/VideoToolbox.h>
#import <CommonCrypto/CommonDigest.h>
static int W, H, got;
static char what[32];
static void out(void *c, void *f, OSStatus st, VTDecodeInfoFlags fl, CVImageBufferRef b, CMTime a, CMTime d) {
    if (st || !b) { printf("%s none status %d flags %u\n", what, (int)st, (unsigned)fl); return; }
    got = 1;
    if (getenv("COPY")) { // what a driver does: one copy of the picture
        static char *to; if (!to) to = malloc(W * H * 3 / 2);
        CVPixelBufferLockBaseAddress(b, 1);
        for (int p = 0; p < 2; p++) for (int y = 0; y < (p ? H / 2 : H); y++)
            memcpy(to + W * (p * H + y), (char *)CVPixelBufferGetBaseAddressOfPlane(b, p) + y * CVPixelBufferGetBytesPerRowOfPlane(b, p), W);
        CVPixelBufferUnlockBaseAddress(b, 1);
        return;
    }
    CC_MD5_CTX m; CC_MD5_Init(&m); unsigned char h[16];
    CVPixelBufferLockBaseAddress(b, 1);
    for (int p = 0; p < 2; p++) for (int y = 0; y < (p ? H / 2 : H); y++)
        CC_MD5_Update(&m, (char *)CVPixelBufferGetBaseAddressOfPlane(b, p) + y * CVPixelBufferGetBytesPerRowOfPlane(b, p), W);
    CVPixelBufferUnlockBaseAddress(b, 1);
    CC_MD5_Final(h, &m);
    printf("%s ", what); for (int i = 0; i < 16; i++) printf("%02x", h[i]); puts("");
}
static VTDecompressionSessionRef s; static CMVideoFormatDescriptionRef fmt;
static void decode(const uint8_t *p, size_t n, const char *name) {
    static int64_t t; strcpy(what, name); got = 0;
    CMBlockBufferRef bb; CMSampleBufferRef sb;
    CMBlockBufferCreateWithMemoryBlock(0, 0, n, 0, 0, 0, n, kCMBlockBufferAssureMemoryNowFlag, &bb);
    CMBlockBufferReplaceDataBytes(p, bb, 0, n);
    CMSampleTimingInfo ti = {CMTimeMake(1, 60), CMTimeMake(t++, 60), kCMTimeInvalid};
    CMSampleBufferCreateReady(0, bb, fmt, 1, 1, &ti, 1, &n, &sb);
    OSStatus st = VTDecompressionSessionDecodeFrame(s, sb, 0, 0, 0); // synchronous
    if (st) printf("%s refused %d\n", name, (int)st);
    else if (!got) printf("%s no-picture\n", name);
    CFRelease(sb); CFRelease(bb);
}
int main(int argc, char **argv) {
    NSData *f = [NSData dataWithContentsOfFile:@(argv[1])]; const uint8_t *d = f.bytes, *end = d + f.length;
    int show = argc > 2; W = d[12] | d[13] << 8; H = d[14] | d[15] << 8;
    VTRegisterSupplementalVideoDecoderIfAvailable(kCMVideoCodecType_VP9);
    uint8_t vpcc[] = {1, 0, 0, 0, 0, 51, 8 << 4 | 1 << 1, 1, 1, 1, 0, 0}; // version, flags, profile, level, depth and 4:2:0, colours
    NSDictionary *ext = @{(id)kCMFormatDescriptionExtension_SampleDescriptionExtensionAtoms : @{@"vpcC" : [NSData dataWithBytes:vpcc length:12]}};
    CMVideoFormatDescriptionCreate(0, kCMVideoCodecType_VP9, W, H, (__bridge void *)ext, &fmt);
    VTDecompressionOutputCallbackRecord cb = {out, 0};
    OSStatus st = VTDecompressionSessionCreate(0, fmt, (__bridge void *)@{(id)kVTVideoDecoderSpecification_RequireHardwareAcceleratedVideoDecoder : @YES},
        (__bridge void *)@{(id)kCVPixelBufferPixelFormatTypeKey : @(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange)}, &cb, &s);
    if (st) { printf("no session %d\n", (int)st); return 1; }
    double t0 = CFAbsoluteTimeGetCurrent(); int frames = 0;
    for (const uint8_t *p = d + 32; p + 12 < end;) {
        size_t n = *(uint32_t *)p; p += 12; const uint8_t *q = p; p += n;
        uint8_t m = q[n - 1]; int k = 1, mag = 0; size_t ix = 2 + 0;
        if ((m & 0xe0) == 0xc0) { k = (m & 7) + 1; mag = (m >> 3 & 3) + 1; ix = 2 + mag * k; if (q[n - ix] != m) k = 1, mag = 0; }
        for (int i = 0; i < k; i++) {
            size_t len = mag ? 0 : n;
            for (int j = 0; j < mag; j++) len |= (size_t)p[-(ptrdiff_t)ix + 1 + i * mag + j] << 8 * j;
            int existing = q[0] >> 3 & 1, visible = existing || (q[0] >> 1 & 1);
            decode(q, len, existing ? "existing" : visible ? "shown" : "hidden"); frames++;
            if (!visible && show) { // which slot it went to: refresh_frame_flags follow error_res(1) intra_only(1) reset(2) for an inter frame
                int bit = 7; unsigned flags = 0; // after the first byte
                #define B() (q[1 + (7 - bit) / 8] >> (7 - (7 - bit) % 8) & 1)
                int intra = B(); bit--; if (!(q[0] & 1)) bit -= 2;
                if (intra) { printf("hidden intra-only: not handled\n"); }
                for (int j = 0; j < 8; j++) { flags = flags << 1 | B(); bit--; }
                int slot = __builtin_ctz(flags | 256); uint8_t again[2] = {0x88 | slot, 0}; // marker 10, profile 0, existing 1, slot
                decode(again, 2, "asked");
            }
            q += len;
        }
    }
    fprintf(stderr, "%d frames, %.2f ms each\n", frames, (CFAbsoluteTimeGetCurrent() - t0) * 1000 / frames);
}
