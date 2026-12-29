#!/bin/bash
# clip.sh: both clipboards, text and pictures, both ways, on a pasteboard of our own (GNOMAC_PASTEBOARD, the same as the machine was started with; go.sh's default, one for each copy of this folder)
cd "$(dirname "$0")"; export GNOMAC_PASTEBOARD=${GNOMAC_PASTEBOARD-gnomac-krun-test$PWD}; T=$(mktemp -d); trap 'rm -rf $T' EXIT; [ -x vm/pb ] || clang -fobjc-arc -o vm/pb -framework AppKit -x objective-c - <<'M' || exit 1
#import <AppKit/AppKit.h>
int main(int c, char **v) { @autoreleasepool { NSPasteboard *b = [NSPasteboard pasteboardWithName:@(getenv("GNOMAC_PASTEBOARD") ?: "gnomac-krun-test")]; NSString *t = @(v[2]); NSFileHandle *i = NSFileHandle.fileHandleWithStandardInput;
    if (*v[1] == 'g') { [NSFileHandle.fileHandleWithStandardOutput writeData:[b dataForType:t] ?: NSData.data]; return 0; }
    [b clearContents]; if (c > 3) [b setString:@"" forType:@(v[3])]; [b setData:[i readDataToEndOfFile] forType:t]; } }
M
S=public.utf8-plain-text; bad=0; L="export XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=${WL-wayland-1} PATH=${CLIPBIN-/usr/bin}:/usr/bin:/bin;"
is() { [ -s $T/a ] && cmp -s $T/a $T/b && echo "$1: ok" || { echo "$1: WRONG ($(wc -c <$T/a) and $(wc -c <$T/b) bytes)"; bad=1; }; }
printf 'Grüße, 안녕 🎄 %s\nline 2' $RANDOM > $T/a; vm/pb s $S < $T/a; sleep 1.5; ./ssh.sh "$L wl-paste -n" > $T/b; is "text to Linux"
printf 'Olé 日本 %s' $RANDOM > $T/a; ./ssh.sh "$L wl-copy >/dev/null 2>&1" < $T/a; sleep 1; vm/pb g $S > $T/b; is "text to the Mac"
vm/pb s $S org.nspasteboard.ConcealedType <<< secret; sleep 1.5; ./ssh.sh "$L wl-paste -n" > $T/b; is "a password stays on the Mac"
head -c 5000000 /dev/urandom | base64 | head -c 5000000 > $T/a; vm/pb s $S < $T/a; sleep 2.5; ./ssh.sh "$L wl-paste -n" > $T/b; is "5 MB of text"
sips -s format png -Z 300 "$(ls /System/Library/CoreServices/CoreTypes.bundle/Contents/Resources/*.icns | head -1)" --out $T/a >/dev/null; vm/pb s public.png < $T/a; sleep 1.5; ./ssh.sh "$L wl-paste -n -t image/png" > $T/b; is "picture to Linux"
echo x | vm/pb s $S; sleep 1.2; ./ssh.sh "$L wl-copy -t image/png >/dev/null 2>&1" < $T/a; sleep 1; vm/pb g public.png > $T/b; is "picture to the Mac"
# a copy on the Mac right after one in Linux wins on both sides, from 0.2 s on (Linux's needs about 0.1 s to arrive)
lost=0; for i in 2 2 3 3 4 5 6 7 8 9; do echo "linux $i $RANDOM" | ./ssh.sh "$L wl-copy >/dev/null 2>&1"; sleep 0.$i; echo "mac $i $RANDOM" > $T/a; vm/pb s $S < $T/a; sleep 1.6
    ./ssh.sh "$L wl-paste -n" > $T/b; vm/pb g $S > $T/c; cmp -s $T/a $T/b && cmp -s $T/a $T/c || { lost=$((lost + 1)); echo "  0.$i s after Linux's: Linux has $(head -c 20 $T/b), the Mac $(head -c 20 $T/c)"; }; done
[ $lost = 0 ] && echo "a copy right after Linux's: ok" || { echo "a copy right after Linux's: WRONG, $lost of 10 lost"; bad=1; }
exit $bad
