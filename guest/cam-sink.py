#!/usr/bin/python3
# Guest side of the Mac camera bridge: MJPEG over TCP from Gnomac -> PipeWire Video/Source "Mac Camera".
# On demand: Gnomac keeps the Mac camera (and its green light) off until an app here links to "Mac Camera";
# this script tells it over the same connection, "1" in use / "0" idle. A black frame at start makes the camera
# exist (with a format) before the Mac sends anything, so apps can find and open it.
# No timestamps and sync=false: frames go out as they arrive (with timestamps the sink waits on a clock that
# only runs while frames flow: one frame every few seconds). A bounded, leaky appsrc never queues up latency.
# Usage: cam-sink.py [port]
import socket, subprocess, sys, threading, gi
gi.require_version('Gst', '1.0'); from gi.repository import Gst, GLib
Gst.init(None)
port = int(sys.argv[1]) if len(sys.argv) > 1 else 5600
NODE = 'mac-camera'

def in_use(node):  # any link from the node's output ports to a consumer
    out, cur = subprocess.run(['pw-link', '-l', '-o'], capture_output=True, text=True).stdout, ''
    for line in out.splitlines():
        if not line.startswith(' '): cur = line
        elif '|->' in line and cur.startswith(node + ':'): return True
    return False

p = Gst.parse_launch('appsrc name=src is-live=true format=time max-bytes=4000000 leaky-type=downstream caps=image/jpeg,framerate=30/1 ! jpegparse ! '
                     'jpegdec ! videoscale ! videoconvert ! video/x-raw,format=YUY2,width=1280,height=720 ! '
                     f'queue max-size-buffers=1 leaky=downstream ! pipewiresink name=pw mode=provide sync=false use-bufferpool=false client-name={NODE}')
p.get_by_name('pw').set_property('stream-properties', Gst.Structure.new_from_string(
    f'props,media.class=Video/Source,media.role=Camera,node.name={NODE},node.description="Mac Camera"'))
src = p.get_by_name('src')
b = Gst.parse_launch('videotestsrc pattern=black num-buffers=1 ! video/x-raw,width=1280,height=720 ! jpegenc ! appsink name=s')
b.set_state(Gst.State.PLAYING); black = b.get_by_name('s').emit('pull-sample').get_buffer(); b.set_state(Gst.State.NULL)

conn, demand = None, False
def tell():
    if conn:
        try: conn.sendall(b'1' if demand else b'0')
        except OSError: pass
def poll():
    global demand
    d = in_use(NODE)
    if d != demand:
        demand = d; print('cam-sink:', 'in use' if d else 'idle', flush=True); tell()
        if not d: src.emit('push-buffer', black.copy())  # an idle camera shows black, not the last frame
    return True
def serve():
    global conn
    srv = socket.create_server(('0.0.0.0', port), reuse_port=True)
    while True:
        c, _ = srv.accept(); c.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1); conn = c; tell()
        try:
            while (d := c.recv(65536)): src.emit('push-buffer', Gst.Buffer.new_wrapped(d))
        except OSError: pass  # reset when Gnomac quits
        conn = None; c.close()  # Gnomac stopped or reconnecting
threading.Thread(target=serve, daemon=True).start()
p.set_state(Gst.State.PLAYING); src.emit('push-buffer', black.copy())
GLib.timeout_add(500, poll)
loop = GLib.MainLoop()
def on_msg(bus, m):
    if m.type in (Gst.MessageType.EOS, Gst.MessageType.ERROR):
        print('cam-sink:', m.parse_error()[0].message if m.type == Gst.MessageType.ERROR else 'EOS', flush=True); loop.quit()
bus = p.get_bus(); bus.add_signal_watch(); bus.connect('message', on_msg)
loop.run(); p.set_state(Gst.State.NULL)
sys.exit(1)  # systemd restarts it
