// The Mac's camera or microphone as a PipeWire device: mac-media camera|mic <host> <port>
// It dials the Mac (nothing listens in the machine), and what arrives there is the clock: each picture or piece of
// sound starts the sound system's next step, so there is no second clock to drift from and no reserve against it. An app that
// joins the microphone to the speaker gets both at the speaker's pace, 2048 samples (50-gnomac-volume.conf): OrbStack's sound card
// has gaps when it doesn't lead.
// Mac -> here: a header (struct head), then `len` bytes: NV12 picture as the camera made it, or s16 mono 48 kHz.
// Here -> Mac: "1" (an app uses it) / "0" (none does).
// Before that, both prove that they know the machine's bridge token, and neither ever sends it: something else may
// listen on that port of the Mac, and every OrbStack machine and container can reach it.
//   here: <what> <machine> <nonce>    Mac: <nonce> <proof("mac")>    here: <proof("linux")>
// Build: cc -O2 -Wall mac-media.c -o mac-media $(pkg-config --cflags --libs libpipewire-0.3 glib-2.0) -lm
#include <errno.h>
#include <fcntl.h>
#include <glib.h>
#include <netdb.h>
#include <netinet/tcp.h>
#include <pipewire/pipewire.h>
#include <signal.h>
#include <spa/param/audio/format-utils.h>
#include <spa/param/video/format-utils.h>
#include <spa/utils/dll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/random.h>
#include <sys/socket.h>
#include <unistd.h>

#define RATE 48000
#define BLOCK 512               // frames per step: what CoreAudio delivers by default (10.7 ms)
#define LATE 16                 // blocks: 170 ms
#define RING (1 << 15)          // samples, a power of 2: 0.68 s
#define W 1280
#define H 720
#define NV12 (W * H * 3 / 2)

struct head { uint32_t len, reserved; uint64_t age; };  // age: ns between capture and sending

static struct {
	struct pw_main_loop *loop;
	struct pw_stream *stream;
	struct spa_source *io, *retry, *starved, *check;
	struct spa_hook core;
	bool asked;                 // PipeWire, whether it still answers
	struct spa_io_position *pos;
	const char *what, *host, *port;
	char token[128], machine[128], nonce[33], line[256];  // line: the Mac's answer, as it comes
	bool trusted;
	bool camera, streaming, silent, quitting;
	int fd;
	// what is being read
	struct head head;
	size_t got;                 // of head, then of the body
	bool body;
	uint64_t captured;
	struct pw_buffer *frame;    // the app's own buffer, filled straight from the socket
	uint8_t scratch[65536];
	// microphone: `in` belongs to the main thread, `out` to PipeWire's sound thread
	int16_t ring[RING];
	_Atomic uint32_t in, out;
	_Atomic bool fresh;         // a new app: nothing old for it, its sound begins at `start`
	_Atomic uint32_t start;
	struct spa_dll dll;         // only when the speaker leads
	bool gather;
	uint32_t owed;              // samples not yet asked for by a step
	bool busy;                  // a step runs: the next waits, or its sound would stay queued as delay
	unsigned long steps, dropped, starves;
} m = { .fd = -1 };

static uint64_t now(void)
{
	struct timespec t;
	clock_gettime(CLOCK_MONOTONIC, &t);
	return SPA_TIMESPEC_TO_NSEC(&t);
}

static struct pw_loop *loop(void) { return pw_main_loop_get_loop(m.loop); }

static void after(struct spa_source *timer, uint64_t ns)  // 0: never
{
	struct timespec t = { ns / SPA_NSEC_PER_SEC, ns % SPA_NSEC_PER_SEC };
	pw_loop_update_timer(loop(), timer, &t, NULL, false);
}

static void tell(void)
{
	if (m.trusted)
		(void)!send(m.fd, m.streaming ? "1" : "0", 1, MSG_NOSIGNAL | MSG_DONTWAIT);
}

static void hang_up(void)
{
	if (m.io)
		pw_loop_destroy_source(loop(), m.io);
	m.io = NULL;
	if (m.fd >= 0)
		close(m.fd);
	m.fd = -1;
	m.got = m.body = m.trusted = false;
	after(m.retry, SPA_NSEC_PER_SEC);
}

// One step of the graph, if this device leads it. If something else does (an app that joined the microphone to the
// speaker), on_process is called at that one's pace and follows it.
static void step(uint32_t frames)
{
	if (!m.streaming)
		return;
	if (m.pos && pw_stream_is_driving(m.stream)) {
		struct spa_io_clock *c = &m.pos->clock;
		c->nsec = now();
		c->rate = c->target_rate;
		c->position += c->duration;
		c->duration = c->target_duration;
		c->delay = 0;
		c->rate_diff = 1.0;
		c->next_nsec = c->nsec + (uint64_t)frames * SPA_NSEC_PER_SEC / RATE;
	}
	m.steps++;
	pw_stream_trigger_process(m.stream);
}

// ---- microphone

static uint32_t quantum(void) { return m.pos && m.pos->clock.target_duration ? m.pos->clock.target_duration : BLOCK; }

static void go_on(void)
{
	if (m.busy || m.owed < quantum() || !m.streaming || !pw_stream_is_driving(m.stream))
		return;
	m.owed -= quantum();
	m.busy = true;
	step(quantum());
}

static void on_done(void *d)
{
	m.busy = false;
	if (!m.camera)
		go_on();
}

static void sound(const int16_t *s, uint32_t n)
{
	uint32_t in = m.in;
	for (uint32_t i = 0; i < n; i++)
		m.ring[in++ % RING] = s[i];
	m.in = in;
	m.silent = false;
	if (!pw_stream_is_driving(m.stream))
		return;
	m.owed = SPA_MIN(m.owed + n, LATE * quantum());
	if (m.owed == LATE * quantum())
		m.busy = false;  // that step never ended: PipeWire recovers from the next one
	go_on();
	after(m.starved, 200 * SPA_NSEC_PER_MSEC);
}

static void on_starved(void *d, uint64_t n)  // the Mac went quiet: apps still get sound, silence, or they would hang
{
	if (!m.streaming || !pw_stream_is_driving(m.stream))
		return;
	if (!m.silent)
		m.starves++;
	m.silent = true;
	m.owed = 0;
	m.busy = true;
	step(quantum());
	after(m.starved, (uint64_t)quantum() * SPA_NSEC_PER_SEC / RATE);
}

static void on_process(void *d)
{
	struct pw_buffer *b;
	if (m.camera || !(b = pw_stream_dequeue_buffer(m.stream)))
		return;
	struct spa_data *a = &b->buffer->datas[0];
	bool leads = pw_stream_is_driving(m.stream), fresh = m.fresh;
	uint32_t q = quantum(), want = SPA_MIN(b->requested ? b->requested : q, a->maxsize / 2);
	uint32_t in = m.in, out = !fresh ? m.out : leads ? m.start : in, have = in - out;
	m.fresh = false;
	// Never let a delay stay. Leading, the steps owed catch up by themselves after a stall of up to LATE blocks
	if (have > want + (leads ? LATE * BLOCK : 2 * q)) {
		m.dropped += have - want - q / 2;
		out += have - want - q / 2;
		have = want + q / 2;
	}
	if (!leads) {  // two clocks: keep half a step in reserve, by making the sound a hair faster or slower
		if (fresh) {
			spa_dll_init(&m.dll);
			spa_dll_set_bw(&m.dll, SPA_DLL_BW_MIN, q, RATE);
		}
		if (have < want + (m.gather ? q / 2 : 0)) {
			have = 0;  // silence until the reserve is there
			m.gather = true;
		} else {
			m.gather = false;
			pw_stream_set_rate(m.stream, 1.0 / spa_dll_update(&m.dll, SPA_CLAMPD((double)want + q / 2 - have, -256.0, 256.0)));
		}
	} else if (fresh)
		pw_stream_set_rate(m.stream, 0);
	int16_t *o = a->data;
	for (uint32_t i = 0; i < want; i++)
		o[i] = i < have ? m.ring[out++ % RING] : 0;
	m.out = out;
	a->chunk->offset = 0;
	a->chunk->stride = 2;
	a->chunk->size = want * 2;
	pw_stream_queue_buffer(m.stream, b);
}

// ---- camera

static void show(struct pw_buffer *b)
{
	struct spa_data *a = &b->buffer->datas[0];
	struct spa_meta_header *h = spa_buffer_find_meta_data(b->buffer, SPA_META_Header, sizeof *h);
	a->chunk->offset = 0;
	a->chunk->stride = W;
	a->chunk->size = NV12;
	if (h)
		*h = (struct spa_meta_header){ .pts = m.captured, .seq = m.steps };
	m.steps++;
	pw_stream_queue_buffer(m.stream, b);  // for a device that leads, this is the step
}

// ---- the Mac

static uint8_t *place(size_t *room)  // where the next bytes go
{
	if (!m.body) {
		*room = sizeof m.head - m.got;
		return (uint8_t *)&m.head + m.got;
	}
	*room = m.head.len - m.got;
	if (m.camera && m.frame)
		return (uint8_t *)m.frame->buffer->datas[0].data + m.got;
	size_t at = m.camera ? 0 : m.got;  // a picture nobody takes is read and forgotten
	*room = SPA_MIN(*room, sizeof m.scratch - at);
	return m.scratch + at;
}

static void on_data(void *d, int fd, uint32_t mask)
{
	for (;;) {
		size_t room;
		uint8_t *to = place(&room);
		ssize_t n = recv(fd, to, room, MSG_DONTWAIT);
		if (n < 0 && errno == EINTR)
			continue;
		if (n < 0 && errno == EAGAIN)
			return;
		if (n <= 0)
			return hang_up();
		m.got += n;
		if (!m.body && m.got == sizeof m.head) {
			// trust nothing about the size: it decides where bytes are written
			if (m.camera ? m.head.len != NV12 : (m.head.len % 2 || !m.head.len || m.head.len > sizeof m.scratch))
				return hang_up();
			m.body = true;
			m.got = 0;
			m.captured = now() - SPA_MIN(m.head.age, SPA_NSEC_PER_SEC);
			if (m.camera && m.streaming && !m.frame) {
				m.frame = pw_stream_dequeue_buffer(m.stream);
				if (m.frame && (!m.frame->buffer->datas[0].data || m.frame->buffer->datas[0].maxsize < NV12)) {
					pw_stream_queue_buffer(m.stream, m.frame);
					m.frame = NULL;
				}
				if (!m.frame)
					m.dropped++;
			}
		} else if (m.body && m.got == m.head.len) {
			m.body = false;
			m.got = 0;
			if (!m.camera && m.streaming)
				sound((int16_t *)m.scratch, m.head.len / 2);
			else if (m.camera && m.frame) {
				struct pw_buffer *b = m.frame;
				m.frame = NULL;
				show(b);
			}
		}
	}
}

static char *proof(const char *who, const char *theirs)
{
	char *text = g_strdup_printf("%s %s %s %s %s", who, m.what, m.machine, m.nonce, theirs);
	char *p = g_compute_hmac_for_string(G_CHECKSUM_SHA256, (guchar *)m.token, strlen(m.token), text, -1);
	g_free(text);
	return p;
}

static void on_answer(void *d, int fd, uint32_t mask)
{
	char c;
	ssize_t n;
	while ((n = recv(fd, &c, 1, MSG_DONTWAIT)) == 1 && c != '\n') {
		if (m.got == sizeof m.line - 1)
			return hang_up();
		m.line[m.got++] = c;
	}
	if (n < 0 && errno == EAGAIN)
		return;
	if (n != 1)
		return hang_up();  // Gnomac isn't bridging this machine now
	m.line[m.got] = 0;
	m.got = 0;
	char *said = strchr(m.line, ' ');
	if (!said)
		return hang_up();
	*said++ = 0;
	g_autofree char *want = proof("mac", m.line), *ours = proof("linux", m.line);
	if (strcmp(said, want)) {  // of a nonce of ours, used once: nothing to learn from how long this takes
		fprintf(stderr, "that is not this machine's Gnomac\n");
		return hang_up();
	}
	if (dprintf(fd, "%s\n", ours) < 0)
		return hang_up();
	m.trusted = true;
	pw_loop_destroy_source(loop(), m.io);
	m.io = pw_loop_add_io(loop(), fd, SPA_IO_IN | SPA_IO_HUP | SPA_IO_ERR, false, on_data, NULL);
	fprintf(stderr, "connected\n");
	tell();
}

static void on_connected(void *d, int fd, uint32_t mask)
{
	int e = 0, on = 1;
	socklen_t l = sizeof e;
	uint64_t r[2];
	getsockopt(fd, SOL_SOCKET, SO_ERROR, &e, &l);
	if (e || getrandom(r, sizeof r, 0) != sizeof r)
		return hang_up();
	setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &on, sizeof on);
	snprintf(m.nonce, sizeof m.nonce, "%016lx%016lx", r[0], r[1]);
	if (dprintf(fd, "%s %s %s\n", m.what, m.machine, m.nonce) < 0)
		return hang_up();
	pw_loop_destroy_source(loop(), m.io);
	m.io = pw_loop_add_io(loop(), fd, SPA_IO_IN | SPA_IO_HUP | SPA_IO_ERR, false, on_answer, NULL);
}

static void dial(void *d, uint64_t n)
{
	struct addrinfo hint = { .ai_socktype = SOCK_STREAM }, *a;
	if (getaddrinfo(m.host, m.port, &hint, &a))
		return after(m.retry, SPA_NSEC_PER_SEC);
	m.fd = socket(a->ai_family, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, 0);
	int r = connect(m.fd, a->ai_addr, a->ai_addrlen);
	freeaddrinfo(a);
	if (r < 0 && errno != EINPROGRESS)
		return hang_up();
	m.io = pw_loop_add_io(loop(), m.fd, SPA_IO_OUT, false, on_connected, NULL);
}

// ---- PipeWire

static void on_state(void *d, enum pw_stream_state old, enum pw_stream_state s, const char *error)
{
	if (m.quitting)
		return;
	if (s == PW_STREAM_STATE_ERROR || (s == PW_STREAM_STATE_UNCONNECTED && old != s)) {
		fprintf(stderr, "sound system gone: %s\n", error ? error : "");
		exit(1);  // systemd starts it again
	}
	bool on = s == PW_STREAM_STATE_STREAMING;
	if (on == m.streaming)
		return;
	m.streaming = on;
	m.start = m.in;
	m.fresh = true;
	m.owed = 0;
	m.busy = false;
	if (!on)
		m.frame = NULL;
	m.asked = false;
	after(m.check, on ? 3 * SPA_NSEC_PER_SEC : 0);
	if (!m.camera)
		after(m.starved, on ? 200 * SPA_NSEC_PER_MSEC : 0);
	fprintf(stderr, "%s, leads: %d, block %u, steps %lu, dropped %lu, starved %lu\n", on ? "in use" : "idle", pw_stream_is_driving(m.stream), quantum(), m.steps, m.dropped, m.starves);
	tell();
}

// While an app uses the device, PipeWire must answer: hung, it would not say that the app has gone, and the Mac's
// microphone or camera would stay on. This process ends then, and with it the connection.
static void on_check(void *d, uint64_t n)
{
	if (!m.streaming)
		return;
	if (m.asked) {
		fprintf(stderr, "the sound system gives no answer\n");
		_exit(1);
	}
	m.asked = true;
	pw_core_sync(pw_stream_get_core(m.stream), PW_ID_CORE, 0);
	after(m.check, 3 * SPA_NSEC_PER_SEC);
}

static void on_answered(void *d, uint32_t id, int seq) { m.asked = false; }

static const struct pw_core_events core_events = { PW_VERSION_CORE_EVENTS, .done = on_answered };

static void on_param(void *d, uint32_t id, const struct spa_pod *p)
{
	if (!m.camera || !p || id != SPA_PARAM_Format)
		return;
	uint8_t mem[512];
	struct spa_pod_builder b = SPA_POD_BUILDER_INIT(mem, sizeof mem);
	const struct spa_pod *q[] = {
		// one block for both planes: Chrome looks at the first only
		spa_pod_builder_add_object(&b, SPA_TYPE_OBJECT_ParamBuffers, SPA_PARAM_Buffers,
			SPA_PARAM_BUFFERS_buffers, SPA_POD_CHOICE_RANGE_Int(4, 2, 8),
			SPA_PARAM_BUFFERS_blocks, SPA_POD_Int(1),
			SPA_PARAM_BUFFERS_size, SPA_POD_Int(NV12),
			SPA_PARAM_BUFFERS_stride, SPA_POD_Int(W),
			SPA_PARAM_BUFFERS_dataType, SPA_POD_CHOICE_FLAGS_Int(1 << SPA_DATA_MemFd)),
		spa_pod_builder_add_object(&b, SPA_TYPE_OBJECT_ParamMeta, SPA_PARAM_Meta,
			SPA_PARAM_META_type, SPA_POD_Id(SPA_META_Header),
			SPA_PARAM_META_size, SPA_POD_Int(sizeof(struct spa_meta_header))),
	};
	pw_stream_update_params(m.stream, q, 2);
}

static void on_io(void *d, uint32_t id, void *area, uint32_t size)
{
	if (id == SPA_IO_Position)
		m.pos = area;
}

static void on_remove(void *d, struct pw_buffer *b)
{
	if (b == m.frame)
		m.frame = NULL;
}

static const struct pw_stream_events events = {
	PW_VERSION_STREAM_EVENTS, .state_changed = on_state, .param_changed = on_param, .io_changed = on_io,
	.remove_buffer = on_remove, .process = on_process, .trigger_done = on_done,
};

static void quit(void *d, int sig) { m.quitting = true; pw_main_loop_quit(m.loop); }

int main(int argc, char **argv)
{
	if (argc != 4)
		return fprintf(stderr, "usage: mac-media camera|mic <host> <port>\n"), 2;
	m.what = argv[1];
	m.camera = !strcmp(m.what, "camera");
	m.host = argv[2];
	m.port = argv[3];
	char path[512];
	snprintf(path, sizeof path, "%s/.config/gnomac/bridge.token", getenv("HOME"));
	FILE *f = fopen(path, "r");
	if (!f || !fgets(m.token, sizeof m.token - 1, f) || strlen(m.token) < 32)
		return fprintf(stderr, "no token\n"), 1;
	fclose(f);
	m.token[strcspn(m.token, "\n")] = 0;
	gethostname(m.machine, sizeof m.machine - 1);
	signal(SIGPIPE, SIG_IGN);

	pw_init(NULL, NULL);
	m.loop = pw_main_loop_new(NULL);
	pw_loop_add_signal(loop(), SIGTERM, quit, NULL);
	pw_loop_add_signal(loop(), SIGINT, quit, NULL);
	m.retry = pw_loop_add_timer(loop(), dial, NULL);
	m.starved = pw_loop_add_timer(loop(), on_starved, NULL);
	m.check = pw_loop_add_timer(loop(), on_check, NULL);

	struct pw_properties *p = m.camera
		? pw_properties_new(PW_KEY_MEDIA_CLASS, "Video/Source", PW_KEY_MEDIA_ROLE, "Camera", PW_KEY_NODE_NAME, "mac-camera",
				    PW_KEY_NODE_DESCRIPTION, "Mac Camera", NULL)
		: pw_properties_new(PW_KEY_MEDIA_CLASS, "Audio/Source", PW_KEY_NODE_NAME, "mac-mic", PW_KEY_NODE_DESCRIPTION, "Mac Microphone",
				    PW_KEY_PRIORITY_SESSION, "3000", PW_KEY_PRIORITY_DRIVER, "100", PW_KEY_NODE_LATENCY, SPA_STRINGIFY(BLOCK) "/" SPA_STRINGIFY(RATE),
				    PW_KEY_NODE_FORCE_RATE, SPA_STRINGIFY(RATE), NULL);
	m.stream = pw_stream_new_simple(loop(), "mac-media", p, &events, NULL);

	uint8_t mem[1024];
	struct spa_pod_builder b = SPA_POD_BUILDER_INIT(mem, sizeof mem);
	const struct spa_pod *fmt = m.camera
		? spa_pod_builder_add_object(&b, SPA_TYPE_OBJECT_Format, SPA_PARAM_EnumFormat,
			SPA_FORMAT_mediaType, SPA_POD_Id(SPA_MEDIA_TYPE_video), SPA_FORMAT_mediaSubtype, SPA_POD_Id(SPA_MEDIA_SUBTYPE_raw),
			SPA_FORMAT_VIDEO_format, SPA_POD_Id(SPA_VIDEO_FORMAT_NV12),
			SPA_FORMAT_VIDEO_size, SPA_POD_Rectangle(&SPA_RECTANGLE(W, H)),
			SPA_FORMAT_VIDEO_framerate, SPA_POD_Fraction(&SPA_FRACTION(30, 1)))
		: spa_format_audio_raw_build(&b, SPA_PARAM_EnumFormat,
			&SPA_AUDIO_INFO_RAW_INIT(.format = SPA_AUDIO_FORMAT_S16_LE, .channels = 1, .rate = RATE, .position = { SPA_AUDIO_CHANNEL_MONO }));
	if (!m.stream || pw_stream_connect(m.stream, PW_DIRECTION_OUTPUT, PW_ID_ANY, PW_STREAM_FLAG_DRIVER | PW_STREAM_FLAG_MAP_BUFFERS |
			(m.camera ? 0 : PW_STREAM_FLAG_RT_PROCESS), &fmt, 1) < 0)
		return fprintf(stderr, "no sound system\n"), 1;
	pw_core_add_listener(pw_stream_get_core(m.stream), &m.core, &core_events, NULL);
	dial(NULL, 0);
	pw_main_loop_run(m.loop);
	pw_stream_destroy(m.stream);
	return 0;
}
