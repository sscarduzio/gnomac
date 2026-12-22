#!/bin/bash
# Every import and every optional app, on a machine that is set up (its data and apps are changed: a throwaway one).
#   scripts/e2e-import.sh <machine>     (GNOMAC_DESKTOP=kde for a KDE one)
# The Mac's side is made up (e2e-mac-profile.py): a home folder of its own, no real Chrome profile, key or sign-in.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. scripts/e2e-lib.sh
M=$1; [[ $M == *e2e* ]] || { echo "'$M' would lose data: use a name with e2e in it" >&2; exit 1; }
export GNOMAC_MACHINE=$M GNOMAC_DESKTOP=${GNOMAC_DESKTOP:-gnome}
MAC=$PWD/target/e2e/machome-$M
mac() { HOME=$MAC GNOMAC_CHROME_SAFE_STORAGE=mock_password GNOMAC_GH_TOKEN=${TOKEN:-gho_madeup} "$BIN" "$@" 2>&1; }  # Gnomac, on that Mac
inside() { $ORB run -m "$M" python3 "$PWD/scripts/e2e-guest.py" "$@" 2>&1; }
says() { # what, text the import must say, seconds it may take, the import
  local what=$1 want=$2 most=$3 s o; shift 3; s=$(date +%s); o=$(mac "$@"); s=$(($(date +%s) - s))
  if [[ $o == *"$want"* ]] && [ $s -le "$most" ] && [[ $o != *Traceback* ]]; then echo "PASS $what (${s} s): $o"; else echo "FAIL $what (${s} s, want '$want' within $most s): $o"; fi
}
quit() { guest "pkill -xu \$(id -u) '$1'; for i in \$(seq 20); do pgrep -xu \$(id -u) '$1' >/dev/null || exit 0; sleep 1; done; pkill -9 -xu \$(id -u) '$1'"; sleep 1; }
# Opening a desktop takes the keyboard: with E2E_IDLE=60 it waits until nobody has used the Mac for that long, half an hour at most.
# A window without the machine's name could be taken for the user's own: closed at once.
opens() {
  local i=0; opened || for ((i = 0; i < 360; i++)); do
    [ "$(($(ioreg -c IOHIDSystem -d 4 | sed -n 's/.*"HIDIdleTime" = //p' | head -1) / 1000000000))" -ge "${E2E_IDLE:-0}" ] && break; sleep 5
  done
  [ $i -lt 360 ] || { echo "FAIL the Mac was in use for half an hour: not opened"; return 1; }
  t "$BIN" open; ok "$1" within 30 opened; sleep 3
  [[ $($ORB apps list --format json) == *" — $M\""* ]] && { echo "PASS its window is named after the machine"; return; }
  "$BIN" close; echo "FAIL its window is not named after the machine: closed again"; return 1
}
starts() { ok "$1 starts from its launcher, shows its window and stays" inside launch "$2" "$3"; }
CHROME=google-chrome.desktop WA=chrome-web.whatsapp.com__-Default.desktop T3=t3code-appimage.desktop
APPIMAGE='$HOME/Applications/t3code/T3-Code-arm64.AppImage'
{
about "imports and apps: $GNOMAC_DESKTOP on '$M'"
rm -rf "$MAC"; mkdir -p "$MAC"; python3 scripts/e2e-mac-profile.py "$MAC" || exit 1
for a in chrome telegram whatsapp t3code; do "$BIN" install $a >/dev/null || echo "FAIL install $a"; done
guest "[ ! -e /tmp/t3.real ] || mv /tmp/t3.real $APPIMAGE"   # a run that was stopped left its stand-in
guest 'pkill -fx "sleep 600"'
# All that takes the keyboard comes first: opening, closing, opening again
echo "== 0. the desktop closed"; "$BIN" close
says "T3 Code's import" "Open the desktop first" 20 t3-import
says "Chrome's needs no desktop" "imported 2 cookies" 60 chrome-import Default
guest 'rm -rf ~/.config/google-chrome ~/.t3 ~/.config/T3* ~/.config/t3* ~/.ssh ~/.config/gh; mkdir -p ~/.config/google-chrome; touch ~/.config/google-chrome/First\ Run'  # no first-start questions
opens open || exit 1; t "$BIN" close; ok "closed" within 30 closed; opens "opens again" || exit 1; echo "== the Mac is free again"; sleep 5
echo "== 1. the apps, before any import"
starts Chrome $CHROME google-chrome
says "importing while Chrome is open in Linux" "Chrome is open in Linux" 20 chrome-import Default
quit chrome
starts WhatsApp $WA web.whatsapp.com; quit chrome
starts Telegram org.telegram.desktop.desktop org.telegram.desktop; guest 'flatpak kill org.telegram.desktop'
starts "T3 Code" $T3 t3code
says "importing while T3 Code is open in Linux" "T3 Code is open in Linux" 20 t3-import
quit t3code
echo "== 2. Chrome's profile"
says "the import" "imported 2 cookies, 3 passwords, bookmarks, history" 60 chrome-import Default
READ='{"bookmarks": ["https://account-bookmark.e2e.example/", "https://bookmark.e2e.example/"], "cookies": {"other": "ünïcode", "session": "made-up-cookie"}, "history": true, "logins": {"account.e2e.example": "pw-own", "both.e2e.example": "pw-both", "own.e2e.example": "pw-own"}}'
is "Linux Chrome has all of it, but no Google sign-in" "$READ" "$(inside chrome | tail -1)"
inside google "$MAC/linux-cookie"   # the user signs in to Google in Linux
says "a second import" "imported 2 cookies, 3 passwords" 60 chrome-import Default
WITH='{"bookmarks": ["https://account-bookmark.e2e.example/", "https://bookmark.e2e.example/"], "cookies": {"SID": "google-in-linux", "other": "ünïcode", "session": "made-up-cookie"}, "history": true, "logins": {"account.e2e.example": "pw-own", "both.e2e.example": "pw-both", "own.e2e.example": "pw-own"}}'
is "and Linux's own Google sign-in is still there" "$WITH" "$(inside chrome | tail -1)"
starts "Chrome with the import" $CHROME google-chrome; quit chrome; starts "WhatsApp with the import" $WA web.whatsapp.com; quit chrome
says "a profile that isn't there" "no Chrome profile 'Nobody'" 20 chrome-import Nobody
echo "== 3. T3 Code's settings"
says "the import" "imported 1 T3 settings and 2 saved items (2 stored)" 90 t3-import
READ='{"labs": true, "mic": null, "storage": {"t3code:cloud-auth": null, "t3code:prompt-stash:v2": "[\"ünïcode 🧙\"]", "t3code:theme": "dark"}}'
is "T3 Code has them after a new start" "$READ" "$(inside t3 | tail -1)"
says "a second import" "2 stored" 90 t3-import
is "and has them still" "$READ" "$(inside t3 | tail -1)"
starts "T3 Code with the import" $T3 t3code; quit t3code
guest "mv $APPIMAGE /tmp/t3.real; printf '#!/bin/sh\nexit 1\n' > $APPIMAGE; chmod +x $APPIMAGE"
says "T3 Code dying at once" "closed right after it started" 20 t3-import
guest "printf '#!/bin/sh\nexec sleep 600\n' > $APPIMAGE"; says "T3 Code starting but never answering" "did not start within" 125 t3-import
ok "and nothing of it is left running" guest '! pgrep -fx "sleep 600"'
guest "rm $APPIMAGE"; says "T3 Code not installed" "isn't installed in Linux" 20 t3-import
guest "mv /tmp/t3.real $APPIMAGE"
echo "== 4. SSH and GitHub"
guest 'mkdir -m 700 -p ~/.ssh; echo linux-only > ~/.ssh/config'
says "SSH" "imported 3 SSH files" 20 ssh-import
is "Linux reads the Mac's config, Apple's words in it included" "127.0.0.1 e2e-user" "$(guest 'ssh -G e2e-host 2>&1 | sed -nE "s/^(hostname|user) //p" | sort | xargs')"
is "and its key" "$(cut -d' ' -f2 "$MAC/.ssh/id_e2e.pub")" "$(guest 'ssh-keygen -y -f ~/.ssh/id_e2e' | cut -d' ' -f2)"
says "SSH again" "imported 3 SSH files" 20 ssh-import
is "Linux's own file is kept" linux-only "$(guest 'cat ~/.ssh/config.before-import')"
mv "$MAC/.ssh" "$MAC/.ssh.off"; sleep 5; says "a Mac without ~/.ssh" "no ~/.ssh folder" 20 ssh-import
guest "cd $MAC
  sudo -n cp c /etc/pki/ca-trust/source/anchors/e2e-github.pem; sudo -n update-ca-trust; grep -q api.github.com /etc/hosts || echo 127.0.0.1 api.github.com | sudo -n tee -a /etc/hosts >/dev/null
  sudo -n systemd-run --quiet --unit e2e-github python3 $PWD/scripts/e2e-github.py $MAC"
says "GitHub, with a stand-in for its server" "signed in as e2e-user" 200 gh-import
is "gh in Linux is signed in, with the Mac's settings" "e2e-user ssh pr list" "$(guest 'echo $(gh api user -q .login) $(gh config get git_protocol) $(gh alias list | sed "s/^e2e: //")')"
TOKEN=wrong says "GitHub refusing the sign-in" "gh auth login failed" 30 gh-import
guest 'sudo -n systemctl stop e2e-github; sudo -n rm /etc/pki/ca-trust/source/anchors/e2e-github.pem; sudo -n update-ca-trust; grep -v api.github.com /etc/hosts > /tmp/hosts; sudo -n cp /tmp/hosts /etc/hosts'
"$BIN" close
} 2>&1 | clean | tee "$OUT/$M-import.txt"
rm -rf "$MAC"
finish "$OUT/$M-import.txt" 38
