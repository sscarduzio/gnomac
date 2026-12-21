#!/bin/bash
# Clipboard between the Mac and Plasma, both ways, with the open KDE machine given. Uses a private pasteboard: the
# user's clipboard is neither read nor changed. Called by e2e.sh. Usage: BIN=<gnomac> scripts/e2e-clip.sh <machine>
set -uo pipefail
M=$1; ORB=${ORB:-/Applications/OrbStack.app/Contents/MacOS/bin/orbctl}
export GNOMAC_MACHINE=$M GNOMAC_DESKTOP=kde GNOMAC_PASTEBOARD=gnomac-e2e-$$
T=$(mktemp -d); trap 'kill $PID 2>/dev/null; $T/pb clear; rm -rf "$T"' EXIT
cat > "$T/pb.swift" <<'S'
import AppKit
let b = NSPasteboard(name: .init(ProcessInfo.processInfo.environment["GNOMAC_PASTEBOARD"]!)), a = CommandLine.arguments
func input() -> Data { FileHandle.standardInput.readDataToEndOfFile() }
switch a[1] {
case "text": b.clearContents(); b.setData(input(), forType: .string)
case "secret": b.clearContents(); b.setData(input(), forType: .string); b.setString("", forType: .init(a[2]))
case "tiff": b.clearContents(); b.setData(NSBitmapImageRep(data: input())!.tiffRepresentation!, forType: .tiff)
case "get": FileHandle.standardOutput.write(b.data(forType: a[2] == "png" ? .png : .string) ?? Data())
case "count": print(b.changeCount)
default: b.clearContents()
}
S
swiftc -o "$T/pb" "$T/pb.swift" || exit 1
ok() { if [ "$2" = "$3" ]; then echo "PASS clipboard: $1"; else echo "FAIL clipboard: $1 (want ${2:0:60}, got ${3:0:60})"; fi; }
guest() { $ORB run -m "$M" bash -c "export XDG_RUNTIME_DIR=/run/user/\$(id -u) DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/\$(id -u)/bus; export \$(systemctl --user show-environment | grep ^WAYLAND_DISPLAY=); $1"; }
sum() { shasum -a 256 | cut -c1-64; }
# wait up to 10 s until the command's output equals $1; prints the last output
until_is() { local want=$1 got; shift; for _ in $(seq 20); do got=$("$@"); [ "$got" = "$want" ] && break; sleep .5; done; echo "$got"; }
gsum() { guest "wl-paste -n -t '$1' 2>/dev/null | sha256sum | cut -c1-64"; }
msum() { "$T/pb" get "$1" | sum; }
gcopy() { guest "wl-copy -t '$1' >/dev/null 2>&1"; }  # data on stdin
TXT='text/plain;charset=utf-8'

"$T/pb" clear
"$BIN" clipboard 2>"$T/log" & PID=$!
for _ in $(seq 20); do grep -q "clipboard: connected" "$T/log" && break; sleep .5; done
ok "bridge connected" yes "$(grep -q 'clipboard: connected' "$T/log" && echo yes)"

U=$'Zażółć gęślą jaźń – 日本語 🦀\nsecond line\ttab'
W=$(printf %s "$U" | sum); printf %s "$U" | "$T/pb" text
ok "Mac -> Plasma, Unicode and line breaks" "$W" "$(until_is "$W" gsum "$TXT")"
U2="von Plasma: größe ✓ 漢字"
W=$(printf %s "$U2" | sum); printf %s "$U2" | gcopy "$TXT"
ok "Plasma -> Mac, Unicode" "$W" "$(until_is "$W" msum text)"

python3 -c "print('0123456789abcdé\n' * 131072, end='')" > "$T/big"; W=$(sum < "$T/big")   # over 2 MB
"$T/pb" text < "$T/big"; ok "Mac -> Plasma, 2 MB of text" "$W" "$(until_is "$W" gsum "$TXT")"
python3 -c "print('fedcba9876543210ü\n' * 131072, end='')" > "$T/big2"; W=$(sum < "$T/big2")
gcopy "$TXT" < "$T/big2"; ok "Plasma -> Mac, 2 MB of text" "$W" "$(until_is "$W" msum text)"

"$T/pb" tiff < assets/banner.png
for _ in $(seq 20); do S=$(guest "wl-paste -n -t image/png 2>/dev/null | head -c 24 | od -An -tx1 | tr -d ' \n'"); [ -n "$S" ] && break; sleep .5; done
D=$(sips -g pixelWidth -g pixelHeight assets/banner.png | awk '/pixel/{printf "%08x", $2}')
ok "Mac -> Plasma, an image (TIFF arrives as PNG, same size)" "89504e470d0a1a0a0000000d49484452$D" "$S"
W=$(sum < assets/banner.png); gcopy image/png < assets/banner.png
ok "Plasma -> Mac, a PNG" "$W" "$(until_is "$W" msum png)"

W=$(printf before | sum); printf before | "$T/pb" text; until_is "$W" gsum "$TXT" >/dev/null
for t in org.nspasteboard.ConcealedType org.nspasteboard.TransientType; do
  printf hunter2 | "$T/pb" secret $t; sleep 3; ok "a copy marked $t stays on the Mac" "$W" "$(gsum "$TXT")"
done
C=$("$T/pb" count)
guest "printf secret2 | wl-copy --sensitive >/dev/null 2>&1"; sleep 3
ok "a copy marked secret in Plasma stays in Linux" "$C" "$("$T/pb" count)"

printf 'echo test' | "$T/pb" text; W=$(printf 'echo test' | sum); until_is "$W" gsum "$TXT" >/dev/null
C=$("$T/pb" count); sleep 5; ok "no echo: the Mac's clipboard is left alone afterwards" "$C" "$("$T/pb" count)"
ok "nothing copied shows up in the logs" 0 "$( { cat "$T/log"; guest "journalctl --user -u mac-clip -b --no-pager"; } | grep -cE 'hunter2|secret2|echo test|Zażółć')"
