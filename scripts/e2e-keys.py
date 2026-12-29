# In Linux, as root's helper and the user's window: types the lines of e2e-keys.swift on a keyboard of its own (/dev/uinput) into a GTK
# text field, and compares. e2e-keys.py LIST; needs the desktop's WAYLAND_DISPLAY
import fcntl, os, struct, subprocess, sys, time
if sys.argv[1] == "type":  # root
    u = open("/dev/uinput", "wb", buffering=0)
    fcntl.ioctl(u, 0x40045564, 1)
    for k in range(1, 249): fcntl.ioctl(u, 0x40045565, k)
    u.write(struct.pack("80sHHHHi1024x", b"gnomac test keyboard", 3, 1, 1, 1, 0)); fcntl.ioctl(u, 0x5501); time.sleep(2)
    def ev(t, c, v): u.write(struct.pack("llHHi", 0, 0, t, c, v))
    def key(c, v): ev(1, c, v); ev(0, 0, 0); time.sleep(0.015)
    for line in sys.stdin.read().split("\n")[:-1]:
        for chord in line.split(" ") + ["28"]:
            keys = [{"S": 42, "R": 100}.get(k) or int(k) for k in chord.split("+")]
            for k in keys: key(k, 1)
            for k in reversed(keys): key(k, 0)
    time.sleep(1); sys.exit()
import gi; gi.require_version("Gtk", "3.0"); from gi.repository import Gtk, GLib
want = [l.split("\t") for l in open(sys.argv[1]).read().split("\n")[:-1]]
loop, view = GLib.MainLoop(), Gtk.TextView()
win = Gtk.Window(title="keys", default_width=600, default_height=400); win.add(view); win.show_all(); win.present(); view.grab_focus()
def second():  # Omarchy with Russian: a keyboard that is plugged in starts with the first layout, U.S.
    f = os.path.expanduser("~/.config/omarchy/keyboard-layouts")
    if os.path.exists(f) and "=us,mac" in open(f).read(): subprocess.run(["hyprctl", "-i", "0", "switchxkblayout", "all", "1"])
def type_(lines):
    GLib.timeout_add(1200, second)
    p = subprocess.Popen(["sudo", "-n", "python3", __file__, "type"], stdin=subprocess.PIPE)
    p.stdin.write("".join(k + "\n" for k in lines).encode()); p.stdin.close()
    GLib.child_watch_add(GLib.PRIORITY_DEFAULT, p.pid, lambda *a: loop.quit()); t = GLib.timeout_add_seconds(150, loop.quit); loop.run()
    b = view.get_buffer(); return b.get_text(b.get_start_iter(), b.get_end_iter(), True)
def front():
    if win.is_active(): loop.quit()
    return not win.is_active()
GLib.timeout_add(500, front); loop.run()
got = type_([k for k, _ in want]).split("\n")[:-1]
open("/tmp/keys-got.txt", "w").write("\n".join(got)); a = next((k for k, w in want if w == "a"), "30")
print("Ctrl+A works:", type_([f"29+{a} 14"]) == "\n")  # all selected and deleted, then Enter
# Dead key and Space: X11's tables have ' " ^ ~ where the Mac has ´ ¨ ˆ ˜. And Apple's Polish mixes up its own old code pages after dead keys: Č for â
def fine(k, w, g):
    return w == g or k.endswith(" 57") and w + g in ("´'", '¨"', "ˆ^", "˜~") or w.encode("mac_latin2", "replace") == g.encode("mac_roman", "ignore") != b""
bad = [(k, w, g) for (k, w), g in zip(want, got) if not fine(k, w, g)]
for k, w, g in bad: print(f"  {k}: the Mac types {w!r}, Linux {g!r}")
print(f"{len(want) - len(bad)} of {len(want)} the same" if len(got) == len(want) else f"typed {len(want)} lines, {len(got)} came")
