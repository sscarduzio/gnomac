#!/bin/bash
# app-check.sh: Gnomac Next.app names no folder of the Mac that built it; copied elsewhere and, by wall.sb, unable to read Homebrew or this folder, gets to KDE on the Mac's GPU, closes, and leaves nothing running
# GNOMAC_DATA=folder: a machine to try it on (vm/ in it, a copy of this folder's vm/ will do). Leaves vm/shot.png there
# After a change to wall.sb or a new macOS, the whole of it, with ./vm a link to that vm/: KRUN_SND_MIC=tone GNOMAC_CAMERA=fake CAMERA=1 MIC=1 MORE="clip mic-check camera-check video-check sound-check" ./app-check.sh
cd "$(dirname "$0")" || exit 1
! { LC_ALL=C grep -raoE "(/Users/[A-Za-z0-9]|$HOME|$(pwd -P))[^[:cntrl:]]{0,80}" "Gnomac Next.app" | sort -u | head -20; otool -l "Gnomac Next.app"/Contents/{MacOS,Frameworks}/* | grep -E '(name|path) (/opt/homebrew|/usr/local|@@|/private|/tmp)'; } | grep . || { echo "folders of this Mac in it: WRONG"; exit 1; }; echo "no folders of this Mac in it: ok"
[ -e "$GNOMAC_DATA/vm/disk.qcow2" ] || [ -e "$GNOMAC_DATA/vm/disk.img" ] || { sed -n 3p "$0"; exit 1; }; bad=0; is() { [ "$2" = 0 ] && echo "$1: ok" || { echo "$1: WRONG"; bad=1; }; }
export GNOMAC_DATA GNOMAC_PASTEBOARD=gnomac-krun-test$PWD; T=$(cd "$(mktemp -d)" && pwd -P); trap 'rm -rf "$T"' EXIT; cp -Rc "Gnomac Next.app" "$T/"; A="$T/Gnomac Next.app/Contents"; V=$GNOMAC_DATA/vm; rm -f "$V/win.log" "$V/shot.png"
/usr/bin/log stream --level debug --style compact --predicate 'sender == "Sandbox" AND eventMessage CONTAINS "deny("' > "$T/refused" & l=$!; sleep 2; (cd "$T"; exec "$A/MacOS/win") & w=$! # wall.sb keeps Homebrew and this folder from it; macOS allows no sandbox around a sandbox
for i in $(seq 90); do grep -q '^picture 1:' "$V/win.log" 2>/dev/null && (cd "$GNOMAC_DATA" && "$A/Resources/ssh.sh" pgrep -x plasmashell >/dev/null) && break; kill -0 $w 2>/dev/null || break; sleep 1; done
grep '^picture 1:' "$V/win.log"; is "KDE on the GPU" $?; sleep 6; echo about > "$V/ctl"; echo shot > "$V/ctl"; sleep 2; [ -s "$V/shot.png" ]; is "picture in $V/shot.png" $?; [ $bad = 0 ] && for t in $MORE; do ./$t.sh; is $t $?; done
p=$w; for i in 1 2 3; do p=$(echo $p $(pgrep -P "$(echo $p | tr ' ' ,)") | tr ' ' '\n' | sort -u | tr '\n' ' '); done; ps -o pid=,comm= -p "$(echo $p | tr ' ' ,)"
echo "open files outside macOS:"; lsof -Fn -p "$(echo $p | tr ' ' ,)" 2>/dev/null | sed -n 's|^n/|/|p' | grep -vE '^/(System|usr/lib|usr/share|dev|bin|private/var/db|Library/Preferences)(/|$)|^/(vkr|proxy)-|/com.apple.' | sort -u | tee "$T/open"
! grep -qE "^(/opt/homebrew|/usr/local|$(pwd -P)|$HOME/src)" "$T/open"; is "none from Homebrew or here" $?
echo close > "$V/ctl"; for i in $(seq 80); do kill -0 $w 2>/dev/null || break; sleep 1; done; sleep 2; ps -o pid=,comm= -p "$(echo $p | tr ' ' ,)"; [ $? = 1 ] && ! pgrep -f "$T" >/dev/null; is "nothing left" $?
# What we know that macOS refuses, and why it may. Anything else is new, with this macOS or with what we changed: see wall.sb
#ok mach-lookup com\.apple\.spotlight\.IndexAgent  search: it would lead to the user's files
#ok mach-lookup com\.apple\.SetStoreUpdateService  search too, by its place in Apple's appsandbox-common.sb
#ok mach-lookup com\.apple\.lsd\.modifydb  changes which app opens what
#ok mach-lookup com\.apple\.coreservices\.quarantine-resolver  asked for with the About panel, seen once
#ok mach-lookup com\.apple\.hiservices-xpcservice  what for is unknown; asked for at every start, and no test misses it
#ok mach-lookup com\.apple\.powerlog\.plxpclogger\.xpc  statistics
#ok mach-lookup com\.apple\.inputanalyticsd  statistics
#ok mach-lookup com\.apple\.audio\.SandboxHelper  asked for with sound, which plays without it
#ok mach-lookup com\.apple\.pbs\.fetch_services  the Services menu: other programs' offers
#ok user-preference-read pbs  the same
#ok mach-lookup com\.apple\.naturallanguaged  languages of a text, and we have none to edit
#ok mach-lookup .*_OpenStep$  a spell checker: the same
#ok /Library/Spelling$  the user's own words for it
#ok /TemporaryItems$  a folder for temporary files, seen once
#ok file-read-data /Users$  wall.c itself, to see that the wall stands
#ok file-read-data .*/com\.apple\.iconservices/  icons that all the user's programs share
#ok /vulkan/explicit_layer\.d$  the Vulkan loader looks for layers in Homebrew
known=$(sed -n 's/^#ok //p' "${0##*/}" | sed 's/  .*//' | paste -sd '|' -)
kill $l; grep -q "Sandbox: " "$T/refused" && ! sed -nE 's/^.*Sandbox: (win|virgl_render_server|gvproxy|ssh)\([0-9]+\) deny\([0-9]+\) /\1 refused: /p' "$T/refused" | grep -vE "$known" | sort | uniq -c | grep .; is "macOS refused nothing new" $?; exit $bad
