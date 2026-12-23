// The Mac's camera or microphone as a PipeWire device: mac-media camera|mic <host> <port>
// It dials the Mac (nothing listens in the machine), and what arrives there is the clock: each picture or piece of
// sound starts the sound system's next step, so there is no second clock to drift from and no reserve against it.
// Mac -> here: a header (struct head), then `len` bytes: NV12 picture as the camera made it, or s16 mono 48 kHz.
// Here -> Mac: the token line, then "1" (an app uses it) / "0" (none does).
// Build: cc -O2 -Wall mac-media.c -o mac-media $(pkg-config --cflags --libs libpipewire-0.3)
#include <errno.h>
#include <fcntl.h>
#include <netdb.h>
#include <netinet/tcp.h>
#include <pipewire/pipewire.h>
#include <signal.h>
#include <spa/param/audio/format-utils.h>
#include <spa/param/video/format-utils.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

#define RATE 48000
#define BLOCK 512               // frames per step: what CoreAudio delivers by default (10.7 ms)
#define RING (1 << 15)          // samples, a power of 2: 0.68 s
#define W 1280
#define H 720
#define NV12 (W * H * 3 / 2)

struct head { uint32_t len, reserved; uint64_t age; };  // age: ns between capture and sending

static struct {
	struct pw_main_loop *loop;
	struct pw_stream *stream;
	struct spa_source *io, *retry, *starved;
	struct spa_io_position *pos;
	const char *host, *port;
	char token[128];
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
	_Atomic bool fresh;         // a new app: nothing old for it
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
	if (m.fd >= 0)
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
	m.got = m.body = 0;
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
	m.owed = SPA_MIN(m.owed + n, 4 * quantum());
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
	uint32_t want = b->requested ? b->requested : quantum(), out = m.fresh ? m.in - SPA_MIN(m.in, quantum()) : m.out, have = m.in - out;
	m.fresh = false;
	want = SPA_MIN(want, a->maxsize / 2);
	if (have > want + 3 * quantum()) {  // never let a delay stay
		m.dropped += have - want - quantum();
		out += have - want - quantum();
		have = want + quantum();
	}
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

static void on_connected(void *d, int fd, uint32_t mask)
{
	int e = 0, on = 1;
	socklen_t l = sizeof e;
	getsockopt(fd, SOL_SOCKET, SO_ERROR, &e, &l);
	if (e)
		return hang_up();
	setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &on, sizeof on);
	if (send(fd, m.token, strlen(m.token), MSG_NOSIGNAL) < 0)
		return hang_up();
	pw_loop_destroy_source(loop(), m.io);
	m.io = pw_loop_add_io(loop(), fd, SPA_IO_IN | SPA_IO_HUP | SPA_IO_ERR, false, on_data, NULL);
	tell();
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
	m.fresh = true;
	m.owed = 0;
	m.busy = false;
	if (!on)
		m.frame = NULL;
	if (!m.camera)
		after(m.starved, on ? 200 * SPA_NSEC_PER_MSEC : 0);
	fprintf(stderr, "%s, leads: %d, block %u, steps %lu, dropped %lu, starved %lu\n", on ? "in use" : "idle", pw_stream_is_driving(m.stream), quantum(), m.steps, m.dropped, m.starves);
	tell();
}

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
	m.camera = !strcmp(argv[1], "camera");
	m.host = argv[2];
	m.port = argv[3];
	char path[512];
	snprintf(path, sizeof path, "%s/.config/gnomac/bridge.token", getenv("HOME"));
	FILE *f = fopen(path, "r");
	if (!f || !fgets(m.token, sizeof m.token - 1, f) || strlen(m.token) < 32)
		return fprintf(stderr, "no token\n"), 1;
	fclose(f);
	m.token[strcspn(m.token, "\n")] = 0;
	strcat(m.token, "\n");

	pw_init(NULL, NULL);
	m.loop = pw_main_loop_new(NULL);
	pw_loop_add_signal(loop(), SIGTERM, quit, NULL);
	pw_loop_add_signal(loop(), SIGINT, quit, NULL);
	m.retry = pw_loop_add_timer(loop(), dial, NULL);
	m.starved = pw_loop_add_timer(loop(), on_starved, NULL);

	struct pw_properties *p = m.camera
		? pw_properties_new(PW_KEY_MEDIA_CLASS, "Video/Source", PW_KEY_MEDIA_ROLE, "Camera", PW_KEY_NODE_NAME, "mac-camera",
				    PW_KEY_NODE_DESCRIPTION, "Mac Camera", NULL)
		: pw_properties_new(PW_KEY_MEDIA_CLASS, "Audio/Source", PW_KEY_NODE_NAME, "mac-mic", PW_KEY_NODE_DESCRIPTION, "Mac Microphone",
				    PW_KEY_PRIORITY_SESSION, "3000", PW_KEY_PRIORITY_DRIVER, "3000", PW_KEY_NODE_FORCE_QUANTUM, SPA_STRINGIFY(BLOCK),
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
	dial(NULL, 0);
	pw_main_loop_run(m.loop);
	pw_stream_destroy(m.stream);
	return 0;
}
