#!/usr/bin/python3
# Guest side of the Mac mic bridge: 48 kHz mono s16le PCM over TCP (from Gnomac) -> pw-cat -> virtual
# PipeWire source "Mac Microphone" (null sink with media.class=Audio/Source/Virtual), made the default source.
# On demand: Gnomac keeps the Mac mic (and its indicator) off until an app here records from "Mac Microphone";
# this script tells it over the same connection, "1" in use / "0" idle.
# (Tried and dropped: GStreamer pipewiresink mode=provide loses ~90% of audio; module-pipe-source slipped a byte.)
# Authenticated by sinkauth.py. Usage: mic-sink.py <port>
import atexit, fcntl, os, signal, subprocess, sys, threading, time
import sinkauth
port = int(sys.argv[1])
pa = lambda *a: subprocess.run(['pactl', *a], capture_output=True, text=True, timeout=2).stdout
signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))  # so atexit runs on `systemctl stop`
ours = lambda: [l.split()[0] for l in pa('list', 'short', 'modules').splitlines() if 'sink_name=mac-mic' in l]
if not ours():
    pa('load-module', 'module-null-sink', 'sink_name=mac-mic', 'media.class=Audio/Source/Virtual', 'channels=1',
       'channel_map=mono', 'rate=48000', "sink_properties='device.description=\"Mac Microphone\" priority.session=3000'")
    pa('set-default-source', 'mac-mic')
atexit.register(lambda: [pa('unload-module', m) for m in ours()])
link, cat, last = None, None, False  # the Mac's connection; pw-cat, only while an app records: so nothing is left in it for the next one
def feed():
    # autoconnect off + explicit link: WirePlumber won't target a virtual source and would send this to the speakers
    p = subprocess.Popen(['pw-cat', '--playback', '--raw', '--format', 's16', '--rate', '48000', '--channels', '1',
                          '--channel-map', 'mono', '--latency', '20ms', '-P',
                          '{ node.autoconnect = false node.name = mac-mic-feed media.role = Communication }', '-'], stdin=subprocess.PIPE)
    fcntl.fcntl(p.stdin, fcntl.F_SETPIPE_SZ, 8192)  # 85 ms: what comes while it is full is dropped, or a delay would stay for good
    os.set_blocking(p.stdin.fileno(), False)
    for _ in range(100):
        if subprocess.run(['pw-link', 'mac-mic-feed:output_MONO', 'mac-mic:input_MONO'], capture_output=True, timeout=5).returncode == 0: return p
        time.sleep(.02)
    raise RuntimeError('pw-cat cannot be linked')
def used(d):
    global cat, last
    if d == last: return
    last = d; print('mic-sink:', 'in use' if d else 'idle', flush=True); tell()
    if d: cat = feed()
    else: p, cat = cat, None; p.kill(); p.wait()
def tell():
    if (c := link):
        try: c.sendall(b'1' if last else b'0')
        except OSError: pass
def serve(conn):
    global link
    sinkauth.ack(conn); link = conn; tell(); odd = b''
    try:
        while (d := conn.recv(4096)):
            d = odd + d; n = len(d) & ~1; odd = d[n:]  # whole samples only: after half of one, all others would be noise
            if (p := cat):
                try: os.write(p.stdin.fileno(), d[:n])
                except (BlockingIOError, BrokenPipeError): pass
    except OSError: pass  # reset when Gnomac quits, or replaced by a new connection
    if link is conn: link = None  # the Mac side stopped or is reconnecting: wait for the next connection
threading.Thread(target=sinkauth.watch, args=('mac-mic', used), daemon=True).start()
sinkauth.serve(port, 'mic-sink', serve)
