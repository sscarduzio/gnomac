#!/usr/bin/python3
# Guest side of the Mac mic bridge: 48 kHz mono s16le PCM over TCP (CamBridge.app mic mode) -> pw-cat -> virtual
# PipeWire source "Mac Microphone" (null sink with media.class=Audio/Source/Virtual), made the default source.
# (Tried and dropped: GStreamer pipewiresink mode=provide loses ~90% of audio; module-pipe-source slipped a byte.)
# Usage: mic-sink.py [port]
import atexit, signal, socket, subprocess, sys, time
port = int(sys.argv[1]) if len(sys.argv) > 1 else 5601
pa = lambda *a: subprocess.run(['pactl', *a], capture_output=True, text=True).stdout
signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))  # so atexit runs on `systemctl stop`
def ensure_source():  # (re)create it on every connection: a restarted PipeWire (GNOME restart) loses the module
    for line in pa('list', 'short', 'modules').splitlines():
        if 'sink_name=mac-mic' in line: return line.split()[0]
    m = pa('load-module', 'module-null-sink', 'sink_name=mac-mic', 'media.class=Audio/Source/Virtual', 'channels=1',
           'channel_map=mono', 'rate=48000', "sink_properties='device.description=\"Mac Microphone\" priority.session=3000'").strip()
    pa('set-default-source', 'mac-mic'); return m
atexit.register(lambda: [pa('unload-module', l.split()[0]) for l in pa('list', 'short', 'modules').splitlines() if 'sink_name=mac-mic' in l])
srv = socket.create_server(('0.0.0.0', port), reuse_port=True)
while True:
    conn, _ = srv.accept()
    ensure_source()
    conn.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    # autoconnect off + explicit link: WirePlumber won't target a virtual source and would send this to the speakers
    cat = subprocess.Popen(['pw-cat', '--playback', '--raw', '--format', 's16', '--rate', '48000', '--channels', '1',
                            '--channel-map', 'mono', '--latency', '20ms', '-P',
                            '{ node.autoconnect = false node.name = mac-mic-feed media.role = Communication }', '-'],
                           stdin=subprocess.PIPE)
    atexit.register(cat.kill)
    for _ in range(50):
        if subprocess.run(['pw-link', 'mac-mic-feed:output_MONO', 'mac-mic:input_MONO'], capture_output=True).returncode == 0: break
        time.sleep(0.1)
    try:
        while (d := conn.recv(4096)): cat.stdin.write(d); cat.stdin.flush()
    except BrokenPipeError: pass
    conn.close(); cat.kill(); cat.wait()  # Mac side stopped or reconnecting: wait for the next connection
