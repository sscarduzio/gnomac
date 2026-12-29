// SPDX-License-Identifier: GPL-2.0-or-later
// From the engine's video/ (gnomac-krun): change it there.
// VA-API driver for Linux: has the Mac's video chip decode, through libkrun's src/devices/src/virtio/gpu/video.rs
// A surface is a virtio-gpu blob (shared memory on the Mac): NV12, and in its last 16 bytes the number of the
// frame that was last written there and how it went.
#include <drm/drm.h>
#include <drm/drm_fourcc.h>
#include <drm/virtgpu_drm.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>
#include <va/va_backend.h>
#include <va/va_drmcommon.h>

enum { HELLO, DECODE, CLOSE };
enum { CONFIG = 1, SURFACE, CONTEXT, BUFFER, IMAGE };
#define VP9 0x76703039 // 'vp09'
#define H264 0x61766331 // 'avc1'
#define HEAD 48
#define MAGIC 0x44564d47 // "GMVD"
#define PAGE 16384 // the Mac's
#define BIGGEST 8192

typedef struct {
    int kind;
    VAProfile profile; // CONFIG, CONTEXT
    // SURFACE
    unsigned w, h, stride, chroma, size, bo, res, number;
    unsigned char *at;
    // CONTEXT
    VASurfaceID target;
    unsigned char *data;
    unsigned len, room;
    VAPictureParameterBufferH264 pic;
    VAIQMatrixBufferH264 scaling;
    VASliceParameterBufferH264 *slice; // 256 of them are most of a megabyte: never in here, one Obj lives on a small stack
    unsigned slices, pps, refs[2];
    int scaled, bad;
    // BUFFER; one of an image that was derived shows the surface's memory
    VABufferType type;
    unsigned bytes, elements;
    void *mem;
    int borrowed;
    // IMAGE
    VAImage image;
} Obj;

typedef struct {
    int fd;
    pthread_mutex_t lock;
    Obj *obj[8192];
    atomic_uint number;
} Driver;

#define D ((Driver *)c->pDriverData)
#define OK VA_STATUS_SUCCESS
#define GET(var, id, kind_, error) Obj *var = get(D, id, kind_); if (!var) return error

static Obj *get(Driver *d, unsigned id, int kind) {
    pthread_mutex_lock(&d->lock);
    Obj *o = id && id <= 8192 ? d->obj[id - 1] : 0;
    pthread_mutex_unlock(&d->lock);
    return o && o->kind == kind ? o : 0;
}
static Obj *add(Driver *d, int kind, unsigned *id) {
    Obj *o = calloc(1, sizeof *o);
    if (!o) return 0;
    o->kind = kind;
    pthread_mutex_lock(&d->lock);
    unsigned i = 0;
    while (i < 8192 && d->obj[i]) i++;
    if (i < 8192) d->obj[i] = o;
    pthread_mutex_unlock(&d->lock);
    if (i == 8192) { free(o); return 0; }
    *id = i + 1;
    return o;
}
static void drop(Driver *d, unsigned id) {
    pthread_mutex_lock(&d->lock);
    Obj *o = d->obj[id - 1];
    d->obj[id - 1] = 0;
    pthread_mutex_unlock(&d->lock);
    if (o->kind == SURFACE) {
        if (o->at) munmap(o->at, o->size);
        if (o->bo) ioctl(d->fd, DRM_IOCTL_GEM_CLOSE, &(struct drm_gem_close){.handle = o->bo});
    }
    if (o->kind == BUFFER && !o->borrowed) free(o->mem);
    free(o->data);
    free(o->slice);
    free(o);
}

static int submit(Driver *d, const void *p, unsigned n) {
    struct drm_virtgpu_execbuffer e = {.size = n, .command = (uintptr_t)p, .fence_fd = -1};
    int r;
    do r = ioctl(d->fd, DRM_IOCTL_VIRTGPU_EXECBUFFER, &e); while (r && errno == EINTR);
    return r;
}
static void header(unsigned *h, unsigned op, unsigned decoder, unsigned codec, const Obj *s, unsigned config) {
    unsigned v[HEAD / 4] = {MAGIC, op, decoder, codec, [10] = config};
    if (s) v[4] = s->res, v[5] = s->number, v[6] = s->w, v[7] = s->h, v[8] = s->stride, v[9] = s->chroma;
    memcpy(h, v, sizeof v);
}

// ponytail: looks five times per millisecond at most; a fence from libkrun if that ever shows in the power
static VAStatus wait_for(const Obj *s, uint64_t ns) {
    if (!s->number) return OK;
    atomic_uint *end = (atomic_uint *)(s->at + s->size - 16);
    struct timespec start, now, nap = {0, 200000};
    clock_gettime(CLOCK_MONOTONIC, &start);
    while (atomic_load_explicit(end, memory_order_acquire) != s->number) {
        clock_gettime(CLOCK_MONOTONIC, &now);
        if ((now.tv_sec - start.tv_sec) * 1000000000ull + now.tv_nsec - start.tv_nsec >= ns) return VA_STATUS_ERROR_TIMEDOUT;
        nanosleep(&nap, 0);
    }
    return atomic_load(end + 1) == 1 ? OK : VA_STATUS_ERROR_DECODING_ERROR;
}

static int blob(Driver *d, Obj *s, unsigned w, unsigned h) {
    s->w = w, s->h = h;
    s->stride = (w + 255) & ~255u;
    s->chroma = (s->stride * ((h + 1) & ~1u) + PAGE - 1) & ~(PAGE - 1u);
    s->size = (s->chroma + s->stride * ((h + 1) / 2) + 16 + PAGE - 1) & ~(PAGE - 1u);
    struct drm_virtgpu_resource_create_blob b = {.blob_mem = VIRTGPU_BLOB_MEM_HOST3D,
        .blob_flags = VIRTGPU_BLOB_FLAG_USE_MAPPABLE, .size = s->size};
    if (ioctl(d->fd, DRM_IOCTL_VIRTGPU_RESOURCE_CREATE_BLOB, &b)) return -1;
    s->bo = b.bo_handle, s->res = b.res_handle;
    struct drm_virtgpu_map m = {.handle = s->bo};
    if (ioctl(d->fd, DRM_IOCTL_VIRTGPU_MAP, &m)) return -1;
    s->at = mmap(0, s->size, PROT_READ | PROT_WRITE, MAP_SHARED, d->fd, m.offset);
    if (s->at == MAP_FAILED) { s->at = 0; return -1; }
    return 0;
}

static VAStatus no(void) { return VA_STATUS_ERROR_UNIMPLEMENTED; }
static VAStatus fine(void) { return OK; }

static VAStatus Terminate(VADriverContextP c) {
    for (unsigned i = 0; i < 8192; i++) if (D->obj[i]) drop(D, i + 1);
    close(D->fd);
    free(D);
    c->pDriverData = 0;
    return OK;
}
static const VAProfile profiles[] = {VAProfileVP9Profile0, VAProfileH264ConstrainedBaseline, VAProfileH264Main, VAProfileH264High};
static int known(VAProfile p) {
    for (int i = 0; i < 4; i++) if (profiles[i] == p) return 1;
    return 0;
}
static VAStatus Profiles(VADriverContextP c, VAProfile *p, int *n) { memcpy(p, profiles, sizeof profiles); *n = 4; return OK; }
static VAStatus Entrypoints(VADriverContextP c, VAProfile p, VAEntrypoint *e, int *n) {
    *n = 0;
    if (!known(p)) return VA_STATUS_ERROR_UNSUPPORTED_PROFILE;
    *e = VAEntrypointVLD; *n = 1;
    return OK;
}
static VAStatus Attributes(VADriverContextP c, VAProfile p, VAEntrypoint e, VAConfigAttrib *a, int n) {
    if (!known(p)) return VA_STATUS_ERROR_UNSUPPORTED_PROFILE;
    if (e != VAEntrypointVLD) return VA_STATUS_ERROR_UNSUPPORTED_ENTRYPOINT;
    for (int i = 0; i < n; i++)
        a[i].value = a[i].type == VAConfigAttribRTFormat ? VA_RT_FORMAT_YUV420
            : a[i].type == VAConfigAttribMaxPictureWidth || a[i].type == VAConfigAttribMaxPictureHeight ? BIGGEST
            : VA_ATTRIB_NOT_SUPPORTED;
    return OK;
}
static VAStatus CreateConfig(VADriverContextP c, VAProfile p, VAEntrypoint e, VAConfigAttrib *a, int n, VAConfigID *id) {
    if (!known(p)) return VA_STATUS_ERROR_UNSUPPORTED_PROFILE;
    if (e != VAEntrypointVLD) return VA_STATUS_ERROR_UNSUPPORTED_ENTRYPOINT;
    for (int i = 0; i < n; i++)
        if (a[i].type == VAConfigAttribRTFormat && !(a[i].value & VA_RT_FORMAT_YUV420)) return VA_STATUS_ERROR_UNSUPPORTED_RT_FORMAT;
    Obj *o = add(D, CONFIG, id);
    if (!o) return VA_STATUS_ERROR_ALLOCATION_FAILED;
    o->profile = p;
    return OK;
}
static VAStatus DestroyConfig(VADriverContextP c, VAConfigID id) {
    GET(o, id, CONFIG, VA_STATUS_ERROR_INVALID_CONFIG); (void)o;
    drop(D, id);
    return OK;
}
static VAStatus ConfigAttributes(VADriverContextP c, VAConfigID id, VAProfile *p, VAEntrypoint *e, VAConfigAttrib *a, int *n) {
    GET(o, id, CONFIG, VA_STATUS_ERROR_INVALID_CONFIG);
    *p = o->profile; *e = VAEntrypointVLD;
    a[0] = (VAConfigAttrib){VAConfigAttribRTFormat, VA_RT_FORMAT_YUV420}; *n = 1;
    return OK;
}

static VAStatus SurfaceAttributes(VADriverContextP c, VAConfigID id, VASurfaceAttrib *a, unsigned *n) {
    #define INT(t, f, v) {t, f, {VAGenericValueTypeInteger, {.i = v}}}
    const int g = VA_SURFACE_ATTRIB_GETTABLE, s = VA_SURFACE_ATTRIB_SETTABLE;
    VASurfaceAttrib all[] = {INT(VASurfaceAttribPixelFormat, g | s, VA_FOURCC_NV12), INT(VASurfaceAttribMinWidth, g, 16),
        INT(VASurfaceAttribMinHeight, g, 16), INT(VASurfaceAttribMaxWidth, g, BIGGEST), INT(VASurfaceAttribMaxHeight, g, BIGGEST),
        INT(VASurfaceAttribMemoryType, g | s, VA_SURFACE_ATTRIB_MEM_TYPE_VA)};
    unsigned have = sizeof all / sizeof *all, room = *n;
    *n = have;
    if (!a) return OK;
    if (room < have) return VA_STATUS_ERROR_MAX_NUM_EXCEEDED;
    memcpy(a, all, sizeof all);
    return OK;
}
static VAStatus DestroySurfaces(VADriverContextP c, VASurfaceID *ids, int n) {
    for (int i = 0; i < n; i++) {
        GET(s, ids[i], SURFACE, VA_STATUS_ERROR_INVALID_SURFACE); (void)s;
        drop(D, ids[i]);
    }
    return OK;
}
static VAStatus CreateSurfaces2(VADriverContextP c, unsigned format, unsigned w, unsigned h, VASurfaceID *ids, unsigned n, VASurfaceAttrib *a, unsigned na) {
    if (!(format & VA_RT_FORMAT_YUV420)) return VA_STATUS_ERROR_UNSUPPORTED_RT_FORMAT;
    if (!w || !h || w > BIGGEST || h > BIGGEST) return VA_STATUS_ERROR_RESOLUTION_NOT_SUPPORTED;
    for (unsigned i = 0; i < na; i++) {
        if (a[i].type == VASurfaceAttribPixelFormat && a[i].value.value.i != VA_FOURCC_NV12) return VA_STATUS_ERROR_INVALID_IMAGE_FORMAT;
        if (a[i].type == VASurfaceAttribMemoryType && a[i].value.value.i != VA_SURFACE_ATTRIB_MEM_TYPE_VA) return VA_STATUS_ERROR_UNSUPPORTED_MEMORY_TYPE;
    }
    for (unsigned i = 0; i < n; i++) {
        Obj *s = add(D, SURFACE, &ids[i]);
        if (!s || blob(D, s, w, h)) {
            DestroySurfaces(c, ids, s ? i + 1 : i);
            return VA_STATUS_ERROR_ALLOCATION_FAILED;
        }
    }
    return OK;
}
static VAStatus CreateSurfaces(VADriverContextP c, int w, int h, int format, int n, VASurfaceID *ids) {
    return CreateSurfaces2(c, format, w, h, ids, n, 0, 0);
}

static VAStatus CreateContext(VADriverContextP c, VAConfigID config, int w, int h, int flag, VASurfaceID *t, int n, VAContextID *id) {
    GET(o, config, CONFIG, VA_STATUS_ERROR_INVALID_CONFIG);
    Obj *x = add(D, CONTEXT, id);
    if (!x) return VA_STATUS_ERROR_ALLOCATION_FAILED;
    x->profile = o->profile;
    if (o->profile != VAProfileVP9Profile0 && !(x->slice = calloc(256, sizeof *x->slice))) { drop(D, *id); return VA_STATUS_ERROR_ALLOCATION_FAILED; }
    return OK;
}
static VAStatus DestroyContext(VADriverContextP c, VAContextID id) {
    GET(o, id, CONTEXT, VA_STATUS_ERROR_INVALID_CONTEXT); (void)o;
    unsigned h[HEAD / 4];
    header(h, CLOSE, id, 0, 0, 0);
    submit(D, h, sizeof h);
    drop(D, id);
    return OK;
}

static VAStatus CreateBuffer(VADriverContextP c, VAContextID ctx, VABufferType type, unsigned size, unsigned n, void *data, VABufferID *id) {
    unsigned bytes;
    if (__builtin_mul_overflow(size, n, &bytes) || !bytes) return VA_STATUS_ERROR_INVALID_PARAMETER;
    void *mem = calloc(1, bytes);
    Obj *b = mem ? add(D, BUFFER, id) : 0;
    if (!b) { free(mem); return VA_STATUS_ERROR_ALLOCATION_FAILED; }
    b->type = type, b->bytes = bytes, b->elements = n, b->mem = mem;
    if (data) memcpy(mem, data, bytes);
    return OK;
}
static VAStatus SetElements(VADriverContextP c, VABufferID id, unsigned n) {
    GET(b, id, BUFFER, VA_STATUS_ERROR_INVALID_BUFFER);
    if (n > b->elements) return VA_STATUS_ERROR_INVALID_PARAMETER;
    b->bytes = b->bytes / b->elements * n, b->elements = n;
    return OK;
}
static VAStatus Map(VADriverContextP c, VABufferID id, void **p) {
    GET(b, id, BUFFER, VA_STATUS_ERROR_INVALID_BUFFER);
    *p = b->mem;
    return OK;
}
static VAStatus Map2(VADriverContextP c, VABufferID id, void **p, uint32_t flags) { return Map(c, id, p); }
static VAStatus DestroyBuffer(VADriverContextP c, VABufferID id) {
    GET(b, id, BUFFER, VA_STATUS_ERROR_INVALID_BUFFER); (void)b;
    drop(D, id);
    return OK;
}

// Bits of a NAL unit, written with and read without its "emulation prevention" bytes.
typedef struct { unsigned char *at; unsigned n, bits, zeros, max; } Bits;
static void byte(Bits *b, unsigned v) {
    if (b->zeros >= 2 && v <= 3) { if (b->n < b->max) b->at[b->n++] = 3; b->zeros = 0; }
    if (b->n < b->max) b->at[b->n++] = v;
    b->zeros = v ? 0 : b->zeros + 1;
}
static void put(Bits *b, unsigned v, int n) {
    while (n--) {
        b->bits = b->bits << 1 | (v >> n & 1);
        if (b->bits & 256) { byte(b, b->bits & 255); b->bits = 1; }
    }
}
static void ue(Bits *b, unsigned v) {
    int n = 31 - __builtin_clz(v + 1);
    put(b, 0, n); put(b, v + 1, n + 1);
}
static void se(Bits *b, int v) { ue(b, v > 0 ? 2 * v - 1 : -2 * v); }
static void end_nal(Bits *b) { put(b, 1, 1); while (b->bits != 1) put(b, 0, 1); }

typedef struct { const unsigned char *at; unsigned n, i, bit, zeros; } Reader;
static unsigned take(Reader *r, int n) {
    unsigned v = 0;
    while (n--) {
        if (!r->bit) {
            if (r->i < r->n && r->zeros >= 2 && r->at[r->i] == 3) r->i++, r->zeros = 0;
            r->zeros = r->i < r->n && !r->at[r->i] ? r->zeros + 1 : 0;
        }
        v = v << 1 | (r->i < r->n ? r->at[r->i] >> (7 - r->bit) & 1 : 1);
        if (++r->bit == 8) r->bit = 0, r->i++;
    }
    return v;
}
static unsigned take_ue(Reader *r) {
    int n = 0;
    while (n < 32 && !take(r, 1)) n++;
    return n < 32 ? (1ull << n) - 1 + take(r, n) : 0;
}

// The interface passes H.264's settings in pieces; what it leaves out is in the slice's own header: the number of
// its picture settings, and, where the slice doesn't override them, the default reference counts.
static void look(Obj *x, const unsigned char *nal, unsigned n, const VASliceParameterBufferH264 *s) {
    const VAPictureParameterBufferH264 *p = &x->pic;
    Reader r = {nal, n};
    int idr = (take(&r, 8) & 31) == 5;
    take_ue(&r);
    unsigned type = take_ue(&r) % 5;
    x->pps = take_ue(&r);
    take(&r, p->seq_fields.bits.log2_max_frame_num_minus4 + 4);
    if (!p->seq_fields.bits.frame_mbs_only_flag) { x->bad = 1; return; } // the Mac's chip refuses interlaced video
    if (idr) take_ue(&r);
    if (p->seq_fields.bits.pic_order_cnt_type == 1) x->bad = 1; // its offsets aren't passed on
    if (p->seq_fields.bits.pic_order_cnt_type == 0) {
        take(&r, p->seq_fields.bits.log2_max_pic_order_cnt_lsb_minus4 + 4);
        if (p->pic_fields.bits.pic_order_present_flag) take_ue(&r);
    }
    if (p->pic_fields.bits.redundant_pic_cnt_present_flag) take_ue(&r);
    if (type == 1) take(&r, 1);
    if (type == 2 || type == 4 || take(&r, 1)) return;
    x->refs[0] = s->num_ref_idx_l0_active_minus1;
    if (type == 1) x->refs[1] = s->num_ref_idx_l1_active_minus1;
}

static void list(Bits *b, const unsigned char *v, int n) {
    static const unsigned char z4[16] = {0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 13, 10, 7, 11, 14, 15};
    static const unsigned char z8[64] = {0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28,
        35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63};
    put(b, 1, 1);
    for (int i = 0, last = 8; i < n; i++) {
        int now = v[n == 16 ? z4[i] : z8[i]];
        se(b, (signed char)(now - last));
        last = now;
    }
}
// writes an avcC (the settings as MP4 files keep them) and returns its length
static unsigned avcc(const Obj *x, unsigned char *out, unsigned max) {
    const VAPictureParameterBufferH264 *p = &x->pic;
    int high = x->profile == VAProfileH264High, mbs = p->seq_fields.bits.frame_mbs_only_flag;
    int idc = high ? 100 : x->profile == VAProfileH264Main ? 77 : 66;
    const unsigned char head[] = {1, idc, 0, 52, 255, 0xe1, 0, 0};
    memcpy(out, head, 8);
    Bits b = {out + 8, .bits = 1, .max = max - 16};
    put(&b, 0x67, 8); put(&b, idc, 8); put(&b, 0, 8); put(&b, 52, 8); ue(&b, 0);
    if (high) { ue(&b, 1); ue(&b, 0); ue(&b, 0); put(&b, 0, 2); }
    ue(&b, p->seq_fields.bits.log2_max_frame_num_minus4);
    ue(&b, p->seq_fields.bits.pic_order_cnt_type);
    if (!p->seq_fields.bits.pic_order_cnt_type) ue(&b, p->seq_fields.bits.log2_max_pic_order_cnt_lsb_minus4);
    ue(&b, p->num_ref_frames);
    put(&b, p->seq_fields.bits.gaps_in_frame_num_value_allowed_flag, 1);
    ue(&b, p->picture_width_in_mbs_minus1);
    ue(&b, (p->picture_height_in_mbs_minus1 + 1) / (2 - mbs) - 1);
    put(&b, mbs, 1);
    if (!mbs) put(&b, p->seq_fields.bits.mb_adaptive_frame_field_flag, 1);
    put(&b, p->seq_fields.bits.direct_8x8_inference_flag, 1);
    put(&b, 0, 2); // no cropping, no display hints
    end_nal(&b);
    out[6] = b.n >> 8, out[7] = b.n;
    unsigned char *q = b.at + b.n;
    b = (Bits){q + 3, .bits = 1, .max = max - (q - out) - 8};
    put(&b, 0x68, 8); ue(&b, x->pps); ue(&b, 0);
    put(&b, p->pic_fields.bits.entropy_coding_mode_flag, 1);
    put(&b, p->pic_fields.bits.pic_order_present_flag, 1);
    ue(&b, 0); ue(&b, x->refs[0]); ue(&b, x->refs[1]);
    put(&b, p->pic_fields.bits.weighted_pred_flag, 1);
    put(&b, p->pic_fields.bits.weighted_bipred_idc, 2);
    se(&b, p->pic_init_qp_minus26); se(&b, p->pic_init_qs_minus26); se(&b, p->chroma_qp_index_offset);
    put(&b, p->pic_fields.bits.deblocking_filter_control_present_flag, 1);
    put(&b, p->pic_fields.bits.constrained_intra_pred_flag, 1);
    put(&b, p->pic_fields.bits.redundant_pic_cnt_present_flag, 1);
    if (high) {
        int big = p->pic_fields.bits.transform_8x8_mode_flag;
        put(&b, big, 1);
        put(&b, x->scaled, 1);
        if (x->scaled) {
            for (int i = 0; i < 6; i++) list(&b, x->scaling.ScalingList4x4[i], 16);
            for (int i = 0; i < 2 * big; i++) list(&b, x->scaling.ScalingList8x8[i], 64);
        }
        se(&b, p->second_chroma_qp_index_offset);
    }
    end_nal(&b);
    q[0] = 1, q[1] = b.n >> 8, q[2] = b.n;
    q = b.at + b.n;
    if (high) { memcpy(q, (unsigned char[]){0xfd, 0xf8, 0xf8, 0}, 4); q += 4; }
    return q - out;
}

static unsigned char *room(Obj *x, unsigned n) {
    unsigned need;
    if (__builtin_add_overflow(x->len, n, &need) || need > 1u << 30) return 0;
    if (need > x->room) {
        void *p = realloc(x->data, need * 2);
        if (!p) return 0;
        x->data = p, x->room = need * 2;
    }
    x->len = need;
    return x->data + need - n;
}

static VAStatus Begin(VADriverContextP c, VAContextID ctx, VASurfaceID target) {
    GET(x, ctx, CONTEXT, VA_STATUS_ERROR_INVALID_CONTEXT);
    GET(s, target, SURFACE, VA_STATUS_ERROR_INVALID_SURFACE); (void)s;
    x->target = target, x->len = HEAD, x->slices = 0, x->bad = 0;
    return OK;
}
static VAStatus Render(VADriverContextP c, VAContextID ctx, VABufferID *ids, int n) {
    GET(x, ctx, CONTEXT, VA_STATUS_ERROR_INVALID_CONTEXT);
    int vp9 = x->profile == VAProfileVP9Profile0;
    for (int i = 0; i < n; i++) {
        GET(b, ids[i], BUFFER, VA_STATUS_ERROR_INVALID_BUFFER);
        if (b->type == VASliceDataBufferType && vp9) { // the chip reads the frame's own header
            unsigned char *to = room(x, b->bytes);
            if (!to) return VA_STATUS_ERROR_ALLOCATION_FAILED;
            memcpy(to, b->mem, b->bytes);
        } else if (b->type == VASliceDataBufferType) {
            for (unsigned j = 0; j < x->slices; j++) {
                unsigned at = x->slice[j].slice_data_offset, size = x->slice[j].slice_data_size;
                if (!size || at > b->bytes || size > b->bytes - at) return VA_STATUS_ERROR_INVALID_BUFFER;
                look(x, (unsigned char *)b->mem + at, size, &x->slice[j]);
                unsigned char *to = room(x, size + 4);
                if (!to) return VA_STATUS_ERROR_ALLOCATION_FAILED;
                memcpy(to, &(unsigned){__builtin_bswap32(size)}, 4);
                memcpy(to + 4, (char *)b->mem + at, size);
            }
            x->slices = 0;
        } else if (vp9) {
            continue;
        } else if (b->type == VAPictureParameterBufferType && b->bytes >= sizeof x->pic) {
            memcpy(&x->pic, b->mem, sizeof x->pic);
            x->scaled = 0;
        } else if (b->type == VAIQMatrixBufferType && b->bytes >= sizeof x->scaling) {
            memcpy(&x->scaling, b->mem, sizeof x->scaling);
            const unsigned char *v = (void *)&x->scaling;
            for (unsigned j = 0; j < 6 * 16 + 2 * 64; j++) x->scaled |= v[j] != 16;
            for (unsigned j = 0; j < 6 * 16 + 2 * 64; j++) if (!v[j]) x->scaled = 0; // never filled in
        } else if (b->type == VASliceParameterBufferType) {
            unsigned step = b->bytes / b->elements;
            if (step < sizeof *x->slice || x->slices + b->elements > 256) return VA_STATUS_ERROR_INVALID_BUFFER;
            for (unsigned j = 0; j < b->elements; j++) memcpy(&x->slice[x->slices++], (char *)b->mem + j * step, sizeof *x->slice);
        }
    }
    return OK;
}
static VAStatus End(VADriverContextP c, VAContextID ctx) {
    GET(x, ctx, CONTEXT, VA_STATUS_ERROR_INVALID_CONTEXT);
    GET(s, x->target, SURFACE, VA_STATUS_ERROR_INVALID_SURFACE);
    if (x->len <= HEAD) return VA_STATUS_ERROR_INVALID_PARAMETER;
    if (x->bad) return VA_STATUS_ERROR_DECODING_ERROR;
    unsigned config = 0, codec = VP9;
    if (x->profile != VAProfileVP9Profile0) { // the settings go last: the slices had to be seen first
        unsigned char *to = room(x, 1024);
        if (!to) return VA_STATUS_ERROR_ALLOCATION_FAILED;
        config = avcc(x, to, 1024), codec = H264;
        x->len -= 1024 - config;
    }
    do s->number = atomic_fetch_add(&D->number, 1) + 1; while (!s->number);
    header((unsigned *)x->data, DECODE, ctx, codec, s, config);
    return submit(D, x->data, x->len) ? VA_STATUS_ERROR_DECODING_ERROR : OK;
}

static VAStatus Sync2(VADriverContextP c, VASurfaceID id, uint64_t ns) {
    GET(s, id, SURFACE, VA_STATUS_ERROR_INVALID_SURFACE);
    return wait_for(s, ns);
}
static VAStatus Sync(VADriverContextP c, VASurfaceID id) { return Sync2(c, id, 2000000000); }
static VAStatus Status(VADriverContextP c, VASurfaceID id, VASurfaceStatus *st) {
    GET(s, id, SURFACE, VA_STATUS_ERROR_INVALID_SURFACE);
    *st = wait_for(s, 0) == VA_STATUS_ERROR_TIMEDOUT ? VASurfaceRendering : VASurfaceReady;
    return OK;
}

static VAStatus Export(VADriverContextP c, VASurfaceID id, uint32_t type, uint32_t flags, void *out) {
    GET(s, id, SURFACE, VA_STATUS_ERROR_INVALID_SURFACE);
    if (type != VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2) return VA_STATUS_ERROR_UNSUPPORTED_MEMORY_TYPE;
    struct drm_prime_handle p = {.handle = s->bo, .flags = DRM_CLOEXEC | DRM_RDWR};
    if (ioctl(D->fd, DRM_IOCTL_PRIME_HANDLE_TO_FD, &p)) return VA_STATUS_ERROR_OPERATION_FAILED;
    VADRMPRIMESurfaceDescriptor *d = out;
    memset(d, 0, sizeof *d);
    d->fourcc = VA_FOURCC_NV12, d->width = s->w, d->height = s->h;
    d->num_objects = 1;
    d->objects[0].fd = p.fd, d->objects[0].size = s->size, d->objects[0].drm_format_modifier = DRM_FORMAT_MOD_LINEAR;
    int split = !!(flags & VA_EXPORT_SURFACE_SEPARATE_LAYERS);
    d->num_layers = 1 + split;
    d->layers[0].drm_format = split ? DRM_FORMAT_R8 : DRM_FORMAT_NV12;
    d->layers[0].num_planes = 2 - split;
    d->layers[1].drm_format = split ? DRM_FORMAT_GR88 : 0;
    d->layers[1].num_planes = split;
    for (int i = 0; i < 2; i++) {
        int layer = split ? i : 0, plane = split ? 0 : i;
        d->layers[layer].offset[plane] = i ? s->chroma : 0;
        d->layers[layer].pitch[plane] = s->stride;
    }
    return OK;
}

static const VAImageFormat nv12 = {.fourcc = VA_FOURCC_NV12, .byte_order = VA_LSB_FIRST, .bits_per_pixel = 12};
static VAStatus ImageFormats(VADriverContextP c, VAImageFormat *f, int *n) { *f = nv12; *n = 1; return OK; }
static VAStatus image(VADriverContextP c, unsigned w, unsigned h, const Obj *s, VAImage *out) {
    unsigned stride = s ? s->stride : (w + 15) & ~15u, chroma = s ? s->chroma : stride * ((h + 1) & ~1u);
    unsigned size = s ? s->size : chroma + stride * ((h + 1) / 2);
    VAImage i = {.format = nv12, .width = w, .height = h, .data_size = size, .num_planes = 2,
        .pitches = {stride, stride}, .offsets = {0, chroma}};
    Obj *o = add(D, IMAGE, &i.image_id);
    if (!o) return VA_STATUS_ERROR_ALLOCATION_FAILED;
    void *mem = s ? s->at : calloc(1, size);
    Obj *b = mem ? add(D, BUFFER, &i.buf) : 0;
    if (!b) { if (!s) free(mem); drop(D, i.image_id); return VA_STATUS_ERROR_ALLOCATION_FAILED; }
    b->type = VAImageBufferType, b->bytes = size, b->elements = 1, b->mem = mem, b->borrowed = !!s;
    *out = o->image = i;
    return OK;
}
static VAStatus CreateImage(VADriverContextP c, VAImageFormat *f, int w, int h, VAImage *out) {
    if (f->fourcc != VA_FOURCC_NV12) return VA_STATUS_ERROR_INVALID_IMAGE_FORMAT;
    if (w < 1 || h < 1 || w > BIGGEST || h > BIGGEST) return VA_STATUS_ERROR_INVALID_PARAMETER;
    return image(c, w, h, 0, out);
}
static VAStatus DeriveImage(VADriverContextP c, VASurfaceID id, VAImage *out) {
    GET(s, id, SURFACE, VA_STATUS_ERROR_INVALID_SURFACE);
    return image(c, s->w, s->h, s, out);
}
static VAStatus DestroyImage(VADriverContextP c, VAImageID id) {
    GET(o, id, IMAGE, VA_STATUS_ERROR_INVALID_IMAGE);
    DestroyBuffer(c, o->image.buf);
    drop(D, id);
    return OK;
}
static VAStatus GetImage(VADriverContextP c, VASurfaceID id, int x, int y, unsigned w, unsigned h, VAImageID im) {
    GET(s, id, SURFACE, VA_STATUS_ERROR_INVALID_SURFACE);
    GET(o, im, IMAGE, VA_STATUS_ERROR_INVALID_IMAGE);
    GET(b, o->image.buf, BUFFER, VA_STATUS_ERROR_INVALID_BUFFER);
    if (x || y || w > s->w || h > s->h || w > o->image.width || h > o->image.height) return VA_STATUS_ERROR_INVALID_PARAMETER;
    VAStatus st = Sync(c, id);
    if (st) return st;
    for (int p = 0; p < 2; p++)
        for (unsigned r = 0; r < (p ? (h + 1) / 2 : h); r++)
            memcpy((char *)b->mem + o->image.offsets[p] + r * o->image.pitches[p], s->at + (p ? s->chroma : 0) + r * s->stride, (w + 1) & ~1u);
    return OK;
}
static VAStatus None(VADriverContextP c, void *list, int *n) { *n = 0; return OK; }
static VAStatus NoSubpictures(VADriverContextP c, VAImageFormat *f, unsigned *flags, unsigned *n) { *n = 0; return OK; }

__attribute__((visibility("default"))) VAStatus __vaDriverInit_1_0(VADriverContextP c) {
    Driver *d = calloc(1, sizeof *d);
    if (!d) return VA_STATUS_ERROR_ALLOCATION_FAILED;
    pthread_mutex_init(&d->lock, 0);
    // our own way to the device: the program's may already be in use for drawing
    d->fd = open("/dev/dri/renderD128", O_RDWR | O_CLOEXEC);
    // blobs that are plain memory on the Mac come with a Venus context
    struct drm_virtgpu_context_set_param p[] = {{VIRTGPU_CONTEXT_PARAM_CAPSET_ID, 4}};
    struct drm_virtgpu_context_init init = {.num_params = 1, .ctx_set_params = (uintptr_t)p};
    Obj hello = {.kind = SURFACE};
    unsigned h[HEAD / 4];
    int ok = d->fd >= 0 && !ioctl(d->fd, DRM_IOCTL_VIRTGPU_CONTEXT_INIT, &init) && !blob(d, &hello, 16, 16);
    if (ok) {
        hello.number = 1;
        header(h, HELLO, 0, VP9, &hello, 0);
        ok = !submit(d, h, sizeof h) && !wait_for(&hello, 1000000000);
        munmap(hello.at, hello.size);
        ioctl(d->fd, DRM_IOCTL_GEM_CLOSE, &(struct drm_gem_close){.handle = hello.bo});
    }
    if (!ok) { // another virtual machine, or a Mac without the decoder
        if (d->fd >= 0) close(d->fd);
        free(d);
        return VA_STATUS_ERROR_UNKNOWN;
    }
    c->pDriverData = d;
    c->version_major = VA_MAJOR_VERSION, c->version_minor = 0;
    c->max_profiles = 4, c->max_entrypoints = c->max_attributes = c->max_image_formats = c->max_subpic_formats = c->max_display_attributes = 1;
    c->str_vendor = "Gnomac: the Mac's video chip";
    struct VADriverVTable *t = c->vtable;
    #define NO(f) t->f = (void *)no
    NO(vaSetImagePalette); NO(vaPutImage); NO(vaPutSurface); NO(vaCreateSubpicture); NO(vaDestroySubpicture); NO(vaSetSubpictureImage);
    NO(vaSetSubpictureChromakey); NO(vaSetSubpictureGlobalAlpha); NO(vaAssociateSubpicture); NO(vaDeassociateSubpicture);
    NO(vaGetDisplayAttributes); NO(vaSetDisplayAttributes); NO(vaQuerySurfaceError); NO(vaBufferInfo); NO(vaLockSurface); NO(vaUnlockSurface);
    t->vaTerminate = Terminate, t->vaQueryConfigProfiles = Profiles, t->vaQueryConfigEntrypoints = Entrypoints;
    t->vaGetConfigAttributes = Attributes, t->vaCreateConfig = CreateConfig, t->vaDestroyConfig = DestroyConfig;
    t->vaQueryConfigAttributes = ConfigAttributes, t->vaQuerySurfaceAttributes = SurfaceAttributes;
    t->vaCreateSurfaces = CreateSurfaces, t->vaCreateSurfaces2 = CreateSurfaces2, t->vaDestroySurfaces = DestroySurfaces;
    t->vaCreateContext = CreateContext, t->vaDestroyContext = DestroyContext;
    t->vaCreateBuffer = CreateBuffer, t->vaBufferSetNumElements = SetElements, t->vaDestroyBuffer = DestroyBuffer;
    t->vaMapBuffer = Map, t->vaMapBuffer2 = Map2, t->vaUnmapBuffer = (void *)fine;
    t->vaBeginPicture = Begin, t->vaRenderPicture = Render, t->vaEndPicture = End;
    t->vaSyncSurface = Sync, t->vaSyncSurface2 = Sync2, t->vaQuerySurfaceStatus = Status, t->vaExportSurfaceHandle = Export;
    t->vaQueryImageFormats = ImageFormats, t->vaCreateImage = CreateImage, t->vaDeriveImage = DeriveImage;
    t->vaDestroyImage = DestroyImage, t->vaGetImage = GetImage;
    t->vaQuerySubpictureFormats = NoSubpictures, t->vaQueryDisplayAttributes = (void *)None;
    return OK;
}

_Static_assert(sizeof(Obj) < 4096, "an Obj lives on the stack in __vaDriverInit_1_0");
