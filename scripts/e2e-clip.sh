#!/bin/bash
# Clipboard between the Mac and Linux, both ways, with the open machine given. Uses a private pasteboard: the
# user's clipboard is neither read nor changed. Called by e2e.sh. Usage: scripts/e2e-clip.sh <machine>
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. scripts/e2e-lib.sh; M=$1
export GNOMAC_MACHINE=$M GNOMAC_DESKTOP=${GNOMAC_DESKTOP:-kde}
T=$(mktemp -d); trap '$T/pb clear; rm -rf "$T"' EXIT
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
sum() { shasum -a 256 | cut -c1-64; }
# wait up to 10 s until the command's output equals $1; prints the last output
until_is() { local want=$1 got; shift; for _ in $(seq 20); do got=$("$@"); [ "$got" = "$want" ] && break; sleep .5; done; echo "$got"; }
gsum() { guest "wl-paste -n -t '$1' 2>/dev/null | sha256sum | cut -c1-64"; }
msum() { "$T/pb" get "$1" | sum; }
gcopy() { guest "wl-copy -t '$1' >/dev/null 2>&1"; }  # data on stdin
TXT='text/plain;charset=utf-8'

"$T/pb" clear
"$BIN" set clipboard on; "$BIN" stop; ok "clipboard: on, Linux starts" "$BIN" start; ok "clipboard: its service runs" within 60 guest 'systemctl --user is-active -q mac-clip && [ -n "$WAYLAND_DISPLAY" ]'; sleep 5

U=$'Zażółć gęślą jaźń – 日本語 🦀\nsecond line\ttab'
W=$(printf %s "$U" | sum); printf %s "$U" | "$T/pb" text
is "clipboard: Mac -> Linux, Unicode and line breaks" "$W" "$(until_is "$W" gsum "$TXT")"
U2="von Plasma: größe ✓ 漢字"
W=$(printf %s "$U2" | sum); printf %s "$U2" | gcopy "$TXT"
is "clipboard: Linux -> Mac, Unicode" "$W" "$(until_is "$W" msum text)"

python3 -c "print('0123456789abcdé\n' * 131072, end='')" > "$T/big"; W=$(sum < "$T/big")   # over 2 MB
"$T/pb" text < "$T/big"; is "clipboard: Mac -> Linux, 2 MB of text" "$W" "$(until_is "$W" gsum "$TXT")"
python3 -c "print('fedcba9876543210ü\n' * 131072, end='')" > "$T/big2"; W=$(sum < "$T/big2")
gcopy "$TXT" < "$T/big2"; is "clipboard: Linux -> Mac, 2 MB of text" "$W" "$(until_is "$W" msum text)"

"$T/pb" tiff < assets/banner.png
for _ in $(seq 20); do S=$(guest "wl-paste -n -t image/png 2>/dev/null | head -c 24 | od -An -tx1 | tr -d ' \n'"); [ -n "$S" ] && break; sleep .5; done
D=$(sips -g pixelWidth -g pixelHeight assets/banner.png | awk '/pixel/{printf "%08x", $2}')
is "clipboard: Mac -> Linux, an image (TIFF arrives as PNG, same size)" "89504e470d0a1a0a0000000d49484452$D" "$S"
W=$(sum < assets/banner.png); gcopy image/png < assets/banner.png
is "clipboard: Linux -> Mac, a PNG" "$W" "$(until_is "$W" msum png)"

# --- what must not cross; after each, a copy that must (else a dead bridge would pass) ---
arrives() { local w; w=$(printf %s "$1" | sum); printf %s "$1" | "$T/pb" text; is "clipboard: $2" "$w" "$(until_is "$w" gsum "$TXT")"; }
W=$(printf before | sum); arrives before "an ordinary copy crosses"
for t in org.nspasteboard.ConcealedType org.nspasteboard.TransientType; do
  printf hunter2 | "$T/pb" secret $t; sleep 3; is "clipboard: a copy marked $t stays on the Mac" "$W" "$(gsum "$TXT")"
done
arrives after "and the next ordinary copy crosses again"
if [ $GNOMAC_DESKTOP = gnome ]; then skip 2 "clipboard: a copy marked secret in Linux (our wl-copy for GNOME cannot mark one)"; else
C=$("$T/pb" count)
guest "printf secret2 | wl-copy --sensitive >/dev/null 2>&1"; sleep 3
is "clipboard: a copy marked secret in Linux stays in Linux" "$C" "$("$T/pb" count)"
arrives after "the same text copied on the Mac again replaces that secret"
fi
W=$(printf 'from Linux' | sum); printf 'from Linux' | gcopy "$TXT"; is "clipboard: Linux -> Mac still works" "$W" "$(until_is "$W" msum text)"
printf hunter2 | "$T/pb" secret org.nspasteboard.ConcealedType; sleep 1; printf 'from Linux' | gcopy "$TXT"
is "clipboard: the same text copied in Linux again replaces the Mac's secret" "$W" "$(until_is "$W" msum text)"

arrives 'echo test' "one more copy"; C=$("$T/pb" count); sleep 5
is "clipboard: no echo: the Mac's clipboard is left alone afterwards" "$C" "$("$T/pb" count)"
printf 'echo test 2' | gcopy "$TXT"; W=$(printf 'echo test 2' | sum); is "clipboard: and the bridge is still alive" "$W" "$(until_is "$W" msum text)"

# --- the switch ---
"$BIN" set clipboard off; "$BIN" stop; "$BIN" start; within 60 desktop_up; sleep 5; printf 'switched off' | "$T/pb" text; sleep 3
is "clipboard: switched off, nothing crosses" 0 "$(guest 'timeout 5 wl-paste -n 2>/dev/null' | grep -c 'switched off')"; "$BIN" set clipboard on
L=$(guest "journalctl --user -u mac-clip -b --no-pager")
is "clipboard: nothing copied shows up in the logs" 0 "$( { cat "$DATA/$M/win.log"; echo "$L"; } | grep -cE 'hunter2|secret2|echo test|von Plasma|Zażółć')"
