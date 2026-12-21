#!/usr/bin/python3
# Guest side of the Mac mic bridge: 48 kHz mono s16le PCM over TCP (from Gnomac) -> pw-cat -> virtual
# PipeWire source "Mac Microphone" (null sink with media.class=Audio/Source/Virtual), made the default source.
# On demand: Gnomac keeps the Mac mic (and its indicator) off until an app here records from "Mac Microphone";
# this script tells it over the same connection, "1" in use / "0" idle.
# (Tried and dropped: GStreamer pipewiresink mode=provide loses ~90% of audio; module-pipe-source slipped a byte.)
# Authenticated by sinkauth.py. Usage: mic-sink.py <port>
import atexit, signal, subprocess, sys, threading, time
import sinkauth
port = int(sys.argv[1])
pa = lambda *a: subprocess.run(['pactl', *a], capture_output=True, text=True).stdout
signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))  # so atexit runs on `systemctl stop`
def ensure_source():  # (re)create it on every connection: a restarted PipeWire (GNOME restart) loses the module
    for line in pa('list', 'short', 'modules').splitlines():
        if 'sink_name=mac-mic' in line: return line.split()[0]
    m = pa('load-module', 'module-null-sink', 'sink_name=mac-mic', 'media.class=Audio/Source/Virtual', 'channels=1',
           'channel_map=mono', 'rate=48000', "sink_properties='device.description=\"Mac Microphone\" priority.session=3000'").strip()
    pa('set-default-source', 'mac-mic'); return m
atexit.register(lambda: [pa('unload-module', l.split()[0]) for l in pa('list', 'short', 'modules').splitlines() if 'sink_name=mac-mic' in l])
def in_use(node):  # any link from the node's output ports to a consumer
    out, cur = subprocess.run(['pw-link', '-l', '-o'], capture_output=True, text=True).stdout, ''
    for line in out.splitlines():
        if not line.startswith(' '): cur = line
        elif '|->' in line and cur.startswith(node + ':'): return True
    return False
def tell_demand(conn):  # until the connection ends
    last = None
    while True:
        d = in_use('mac-mic')
        if d != last:
            try: conn.sendall(b'1' if d else b'0')
            except OSError: return
            print('mic-sink:', 'in use' if d else 'idle', flush=True); last = d
        time.sleep(0.5)
one = threading.Lock()  # one feed at a time: a replacing client waits for the old one to clean up
def serve(conn):
    with one:
        ensure_source()
        # autoconnect off + explicit link: WirePlumber won't target a virtual source and would send this to the speakers
        cat = subprocess.Popen(['pw-cat', '--playback', '--raw', '--format', 's16', '--rate', '48000', '--channels', '1',
                                '--channel-map', 'mono', '--latency', '20ms', '-P',
                                '{ node.autoconnect = false node.name = mac-mic-feed media.role = Communication }', '-'],
                               stdin=subprocess.PIPE)
        atexit.register(cat.kill)
        for _ in range(50):
            if subprocess.run(['pw-link', 'mac-mic-feed:output_MONO', 'mac-mic:input_MONO'], capture_output=True).returncode == 0: break
            time.sleep(0.1)
        sinkauth.ack(conn)
        threading.Thread(target=tell_demand, args=(conn,), daemon=True).start()
        try:
            while (d := conn.recv(4096)): cat.stdin.write(d); cat.stdin.flush()
        except OSError: pass  # broken pipe, reset when Gnomac quits, or replaced by a new connection
        cat.kill(); cat.wait()  # Mac side stopped or reconnecting: wait for the next connection
sinkauth.serve(port, 'mic-sink', serve)
