#!/bin/bash
# app-check.sh: Gnomac Next.app names no folder of the Mac that built it; copied elsewhere and unable to read Homebrew or this folder, gets to KDE on the Mac's GPU, closes, and leaves nothing running
# GNOMAC_DATA=folder: a machine to try it on (vm/ in it, a copy of this folder's vm/ will do). Leaves vm/shot.png there
cd "$(dirname "$0")" || exit 1
! { LC_ALL=C grep -raoE "(/Users/[A-Za-z0-9]|$HOME|$(pwd -P))[^[:cntrl:]]{0,80}" "Gnomac Next.app" | sort -u | head -20; otool -l "Gnomac Next.app"/Contents/{MacOS,Frameworks}/* | grep -E '(name|path) (/opt/homebrew|/usr/local|@@|/private|/tmp)'; } | grep . || { echo "folders of this Mac in it: WRONG"; exit 1; }; echo "no folders of this Mac in it: ok"
[ -e "$GNOMAC_DATA/vm/disk.qcow2" ] || { sed -n 3p "$0"; exit 1; }; bad=0; is() { [ "$2" = 0 ] && echo "$1: ok" || { echo "$1: WRONG"; bad=1; }; }
export GNOMAC_DATA GNOMAC_PASTEBOARD=gnomac-krun-test$PWD; T=$(cd "$(mktemp -d)" && pwd -P); trap 'rm -rf "$T"' EXIT; cp -Rc "Gnomac Next.app" "$T/"; A="$T/Gnomac Next.app/Contents"; V=$GNOMAC_DATA/vm; rm -f "$V/win.log" "$V/shot.png"
no="(subpath \"/opt/homebrew\") (subpath \"/usr/local\") (subpath \"$(pwd -P)\") (subpath \"$HOME/src\")"
box() { cd "$T"; exec sandbox-exec -p "(version 1) (allow default) (deny file-read* $no)" "$@"; }
! (box cat "$PWD/ssh.sh" || box ls /opt/homebrew) >/dev/null 2>&1; is "Homebrew and this folder are unreadable" $?; (box "$A/MacOS/win") & w=$!
for i in $(seq 90); do grep -q '^picture 1:' "$V/win.log" 2>/dev/null && (cd "$GNOMAC_DATA" && "$A/Resources/ssh.sh" pgrep -x plasmashell >/dev/null) && break; kill -0 $w 2>/dev/null || break; sleep 1; done
grep '^picture 1:' "$V/win.log"; is "KDE on the GPU" $?; sleep 6; echo shot > "$V/ctl"; sleep 2; [ -s "$V/shot.png" ]; is "picture in $V/shot.png" $?
p=$w; for i in 1 2 3; do p=$(echo $p $(pgrep -P "$(echo $p | tr ' ' ,)") | tr ' ' '\n' | sort -u | tr '\n' ' '); done; ps -o pid=,comm= -p "$(echo $p | tr ' ' ,)"
echo "open files outside macOS:"; lsof -Fn -p "$(echo $p | tr ' ' ,)" 2>/dev/null | sed -n 's|^n/|/|p' | grep -vE '^/(System|usr/lib|usr/share|dev|bin|private/var/db|Library/Preferences)(/|$)|^/(vkr|proxy)-|/com.apple.' | sort -u | tee "$T/open"
! grep -qE "^(/opt/homebrew|/usr/local|$(pwd -P)|$HOME/src)" "$T/open"; is "none from Homebrew or here" $?
echo close > "$V/ctl"; for i in $(seq 80); do kill -0 $w 2>/dev/null || break; sleep 1; done; sleep 2; ps -o pid=,comm= -p "$(echo $p | tr ' ' ,)"; [ $? = 1 ] && ! pgrep -f "$T" >/dev/null; is "nothing left" $?; exit $bad
