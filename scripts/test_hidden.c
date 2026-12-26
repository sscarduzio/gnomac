// guest/kde/hidden.c between a KWin and a host that are made up, in every order of the host's answers, with AddressSanitizer:
//   scripts/test_hidden.sh
// KWin as in 6.8.4's wayland_output.cpp: two frames under way at most, every answer is taken for the oldest's.
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
struct wl_proxy { const char *class; void *l, *data; int serial; };
#define _GNU_SOURCE
#include <dlfcn.h>
#define dlsym(h, n) ((void *)free)
static long long mono = 21600000000000, ahead;  // Linux's clock, ns, and how far its raw one is ahead
static int clock_made_up(clockid_t c, struct timespec *t) {
    long long v = mono + (c == CLOCK_MONOTONIC_RAW ? ahead : 0);
    t->tv_sec = v / 1000000000; t->tv_nsec = v % 1000000000; return 0;
}
#define clock_gettime clock_made_up
#include "../guest/kde/hidden.c"
#undef dlsym
const char *wl_proxy_get_class(struct wl_proxy *p) { return p->class; }

static long long heard;  // when KWin was told that its last frame was shown
typedef struct { struct wl_proxy *answer, *next; } Frame;
typedef struct { Frame f[8]; int n; } Kwin;
static void pop(Kwin *k) {
    assert(k->n);
    Frame was = k->f[0];
    memmove(k->f, k->f + 1, --k->n * sizeof was);
    wl_proxy_destroy(was.answer); wl_proxy_destroy(was.next);
}
static void k_sync(void *d, struct wl_proxy *p, void *o) { (void)d; (void)p; (void)o; }
static void k_presented(void *d, struct wl_proxy *p, uint32_t a, uint32_t b, uint32_t c, uint32_t r, uint32_t e, uint32_t f, uint32_t g) {
    heard = (long long)((uint64_t)a << 32 | b) * 1000000000 + c; (void)p; (void)r; (void)e; (void)f; (void)g; pop(d);
}
static void k_discarded(void *d, struct wl_proxy *p) { (void)p; pop(d); }
static void k_done(void *d, struct wl_proxy *p, uint32_t t) { (void)d; (void)p; (void)t; }
static fn k_feedback[] = { (fn)k_sync, (fn)k_presented, (fn)k_discarded }, k_callback[] = { (fn)k_done };

static struct wl_proxy *proxy(const char *class, fn *l, void *data) {
    static int serial;
    struct wl_proxy *p = malloc(sizeof *p);
    *p = (struct wl_proxy){ class, 0, data, ++serial };
    p->l = hidden_wrap(p, l, data);
    return p;
}
static int one(Kwin *k) {  // the next frame, if it may: that comes a refresh later, after the host's answer to the last
    if (k->n == 2) return 0;
    k->f[k->n++] = (Frame){ proxy("wp_presentation_feedback", k_feedback, k), proxy("wl_callback", k_callback, k) };
    return k->f[k->n - 1].answer->serial;
}
static int held(void) { int c = 0; for (int i = 0; i < n; i++) c += f[i].held; return c; }
static int draw(Kwin *k) { int c = 0; while (one(k)) c++; return c; }
// The host's side: an event only reaches what still exists, as in libwayland
static Frame *find(Kwin *k, int serial) { for (int i = 0; i < k->n; i++) if (k->f[i].answer->serial == serial) return &k->f[i]; return 0; }
static void discarded(Kwin *k, int s) { Frame *f = find(k, s); if (f) ((void (*)(void *, struct wl_proxy *))((fn *)f->answer->l)[2])(k, f->answer); }
static void shown(Kwin *k, int s, uint64_t t, uint32_t every) { Frame *f = find(k, s); if (f) ((void (*)(void *, struct wl_proxy *, uint32_t, uint32_t, uint32_t, uint32_t, uint32_t, uint32_t, uint32_t))((fn *)f->answer->l)[1])(k, f->answer, t / 1000000000 >> 32, t / 1000000000, t % 1000000000, every, 0, 0, 0); }
static void presented(Kwin *k, int s) { shown(k, s, 0, 0); }
static void done(Kwin *k, int s) { Frame *f = find(k, s); if (f && f->next->l) { fn *l = f->next->l; f->next->l = 0; ((void (*)(void *, struct wl_proxy *, uint32_t))l[0])(k, f->next, 0); } }
static void closed(Kwin *k) { while (k->n) pop(k); assert(!n); }

int main(void) {
    Kwin *k = calloc(1, sizeof *k);
    int a, b;
    // another host's display: all is left alone
    draw(k); assert(!n && k->f[0].answer->l == k_feedback); closed(k);
    orbstack = 1;
    #define BOTH_HELD (a = one(k), discarded(k, a), b = one(k), discarded(k, b), assert(k->n == 2 && held() == 2 && !one(k)))
    // hidden: each answered at once, and no more is drawn after two
    BOTH_HELD;
    // seen again: the callback of the latest, and it draws on
    done(k, b); assert(!k->n && !n);
    // the mouse does it too
    BOTH_HELD; hidden_release(); assert(!k->n);
    // the first held, the second shown before any callback: this crashed the first version
    a = one(k); discarded(k, a); b = one(k); presented(k, b); assert(!k->n && !n);
    // the first's callback only
    a = one(k); discarded(k, a); b = one(k); done(k, a); assert(k->n == 1); discarded(k, b); done(k, b); assert(!k->n);
    // callbacks before the answers: nothing is held
    a = one(k); done(k, a); discarded(k, a); assert(!k->n);
    // hidden, and each answered only when the next replaces it, as OrbStack does
    a = one(k); b = one(k); discarded(k, a); assert(k->n == 2 && held() == 1 && !one(k)); done(k, b); assert(k->n == 1); discarded(k, b); assert(!k->n);
    // seen, and replaced by a newer frame whose callback waits for the next: KWin may draw that. This froze the first version for good
    a = one(k); done(k, a); b = one(k); discarded(k, a); assert(k->n == 1 && !held() && one(k));
    closed(k);
    // the newer one was seen already: nothing more may come to wait for
    a = one(k); b = one(k); done(k, b); discarded(k, a); assert(k->n == 1 && !held()); closed(k);
    // the window goes with both held, and then the mouse moves
    BOTH_HELD; closed(k); hidden_release();
    // a second window is left alone
    Kwin *k2 = calloc(1, sizeof *k2); draw(k2); assert(k2->f[0].answer->l == k_feedback && k2->f[0].next->l == k_callback); while (k2->n) pop(k2); free(k2);

    // the moment a frame was shown: left alone while it can be right, and once it is told by the raw clock, set right from then on
    a = one(k); shown(k, a, mono + 13000000, 16666667); assert(heard == mono + 13000000);
    ahead = 79000000; a = one(k); shown(k, a, mono + ahead + 13000000, 16666667); assert(heard == mono + 13000000);
    ahead = 1000000; a = one(k); shown(k, a, mono + ahead + 5000000, 16666667); assert(heard == mono + 5000000);
    ahead = -79000000; a = one(k); shown(k, a, mono + ahead + 5000000, 0); assert(heard == mono + 5000000);

    // any order, answers in the order of the frames as a host gives them, callbacks and shown or hidden at random
    srand(1);
    for (int i = 0; i < 200000; i++) {
        if (!k->n || rand() % 2) one(k);
        assert(n == k->n);
        int s = k->f[rand() % k->n].answer->serial, h = held(), first = k->f[h < k->n ? h : 0].answer->serial;
        switch (rand() % 6) {
            case 0: case 1: if (h < k->n) discarded(k, first); break;
            case 2: if (h < k->n) presented(k, first); break;
            case 3: done(k, s); break;
            case 4: hidden_release(); break;
            case 5: if (!(rand() % 50)) closed(k); break;
        }
        // never stuck: seen again, all callbacks come, and what is still unanswered is shown
        if (!(rand() % 20)) {
            int left[2], c = k->n; for (int j = 0; j < c; j++) left[j] = k->f[j].answer->serial;
            for (int j = 0; j < c; j++) done(k, left[j]);
            assert(!held()); for (int j = 0; j < c; j++) presented(k, left[j]);
            assert(!k->n && draw(k) == 2);
        }
    }
    closed(k); free(k);
    puts("hidden: ok");
}
