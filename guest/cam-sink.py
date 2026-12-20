#!/usr/bin/python3
# Guest side of the Mac camera bridge: MJPEG over TCP (from the Mac helper CamBridge) -> PipeWire Video/Source "Mac Camera".
# Usage: cam-sink.py [port] [src]   src defaults to the TCP listener; "test" uses a test pattern.
import sys, gi
gi.require_version('Gst', '1.0'); from gi.repository import Gst, GLib
Gst.init(None)
port = int(sys.argv[1]) if len(sys.argv) > 1 else 5600
src = (f'tcpserversrc host=0.0.0.0 port={port} ! image/jpeg,framerate=30/1 ! jpegparse ! jpegdec name=dec ! videoconvert ! video/x-raw,format=YUY2'
       if (sys.argv[2:] or ['tcp'])[0] != 'test' else
       'videotestsrc is-live=true ! video/x-raw,format=YUY2,width=1280,height=720,framerate=30/1')
p = Gst.parse_launch(src + ' ! queue max-size-buffers=1 leaky=downstream ! pipewiresink name=pw mode=provide client-name=mac-camera')
p.get_by_name('pw').set_property('stream-properties', Gst.Structure.new_from_string(
    'props,media.class=Video/Source,media.role=Camera,node.name=mac-camera,node.description="Mac Camera"'))
import os, time
if os.environ.get('CAM_LOG') and p.get_by_name('dec'):  # latency probe: "seq decoded_wall" per frame (pairs with the Mac's CAM_LOG)
    f, n = open(os.environ['CAM_LOG'], 'w', buffering=1), [0]
    def probe(pad, info):
        n[0] += 1; f.write('%d %.6f\n' % (n[0], time.time())); return Gst.PadProbeReturn.OK
    p.get_by_name('dec').get_static_pad('src').add_probe(Gst.PadProbeType.BUFFER, probe)
loop = GLib.MainLoop()
def on_msg(bus, m):
    if m.type in (Gst.MessageType.EOS, Gst.MessageType.ERROR):
        print('cam-sink:', m.parse_error()[0].message if m.type == Gst.MessageType.ERROR else 'EOS (Mac stopped)', flush=True)
        loop.quit()
b = p.get_bus(); b.add_signal_watch(); b.connect('message', on_msg)
p.set_state(Gst.State.PLAYING); loop.run(); p.set_state(Gst.State.NULL)
sys.exit(1)  # ponytail: exit on EOS/error; systemd restarts it and the listener is ready for the next stream
