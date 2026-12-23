#!/bin/bash
# The coding agents and their desktop apps on a machine that is set up, its desktop closed (its apps are changed: a throwaway one).
#   scripts/e2e-agents.sh <machine>     (GNOMAC_DESKTOP=kde for a KDE one)
# Opens nothing on the Mac: the desktop runs on a screen nobody sees. Signs in nowhere.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. scripts/e2e-lib.sh
M=$1; [[ $M == *e2e* ]] || { echo "'$M' would lose data: use a name with e2e in it" >&2; exit 1; }
export GNOMAC_MACHINE=$M GNOMAC_DESKTOP=${GNOMAC_DESKTOP:-gnome}
CLIS="claude codex opencode omp agy" APPS="codexapp opencodeapp agyapp"
quiet() { "$@" >/dev/null 2>&1; }
apps() { "$BIN" status | sed -n 's/^apps: //p' | tr -d , | sed 's/t3code *//'; }
version() { guest "bash -lc '$1 --version </dev/null 2>&1' | head -1"; }
runs() { [[ $(version "$1") == *[0-9].[0-9]* ]]; }
gone() { guest "! bash -lc 'type -P $1' && [ ! -L /usr/local/bin/$1 ]"; }
fails() { local out; out=$("$BIN" install "$1" 2>&1) && return 1; [[ $out == *"$2"* ]] || { echo "$out"; return 1; }; }
SHELL_FILES='cat ~/.bashrc ~/.bash_profile ~/.profile ~/.zshrc 2>/dev/null | sha256sum'
KEEP='.claude/settings.json .codex/config.toml .config/opencode/opencode.json .omp/settings.json .gemini/settings.json .config/ChatGPT/e2e .opencode/agent/e2e.md'
{
about "coding agents: $GNOMAC_DESKTOP on '$M'"
# shellcheck disable=SC2086 # several names
"$BIN" remove chrome telegram t3code $CLIS $APPS >/dev/null; guest 'rm -f ~/.local/bin/{agy,codex}'
was=$(guest "$SHELL_FILES")
echo "== 1. a copy the user put there"
guest 'mkdir -p ~/.local/bin; printf "#!/bin/sh\necho mine 9.9\n" > ~/.local/bin/agy; chmod +x ~/.local/bin/agy'
ok "is not installed over" fails agy "which Gnomac leaves alone"
"$BIN" remove agy >/dev/null; is "nor removed" "mine 9.9" "$(version agy)"
guest 'rm ~/.local/bin/agy'
echo "== 2. no network"   # (the IPv6 route comes back by itself)
guest 'ip route | grep ^default > /tmp/route; sudo -n ip route del default; sudo -n ip -6 route del default 2>/dev/null; :'
for a in $CLIS $APPS; do ok "$a can't be installed, and nothing of it stays" eval "fails $a '' && [ -z \"\$(apps)\" ] && { [[ '$APPS' == *$a* ]] || gone $a; }"; done
guest 'sudo -n ip route add $(cat /tmp/route); :'
echo "== 3. installed"
for a in $CLIS $APPS; do t "$BIN" install "$a" >/dev/null; done; "$BIN" install t3code >/dev/null
is "all are there" "$CLIS $APPS" "$(apps)"
for a in $CLIS; do ok "$a runs in a new login shell" runs "$a"; ok "and with the desktop's own PATH" guest "env -i HOME=\$HOME PATH=/usr/local/bin:/usr/bin $a --version </dev/null >/dev/null"; done
is "the user's shell files are as they were" "$was" "$(guest "$SHELL_FILES")"
echo "== 4. in the desktop"
$ORB run -m "$M" bash -c 'rpm -q sway >/dev/null || sudo -n dnf install -yq sway >/dev/null 2>&1; timeout 500 python3 "$0/scripts/e2e-agents.py"' "$PWD"
echo "== 5. setup again, and Update System"
v=$(for a in $CLIS; do version "$a"; done)
ok "setup runs again" quiet "$BIN" setup; is "and leaves them" "$v" "$(for a in $CLIS; do version "$a"; done)"
ok "Update System" quiet "$BIN" update; is "and all are still there" "$CLIS $APPS" "$(apps)"
for a in $CLIS; do ok "$a still runs" runs "$a"; done
echo "== 6. removed"
guest "for f in $KEEP; do mkdir -p ~/\$(dirname \$f); [ -e ~/\$f ] || case \$f in *.json) echo '{}';; *) echo '# e2e';; esac > ~/\$f; done"
kept=$(guest "cd; sha256sum $KEEP")
for a in $CLIS $APPS; do "$BIN" remove "$a" >/dev/null; done
is "none is left" "" "$(apps)"
for a in $CLIS; do ok "$a is gone" gone "$a"; done
is "settings and sign-ins stay" "$kept" "$(guest "cd; sha256sum $KEEP")"
ok "no launcher or package stays" guest 'for f in ~/.local/share/applications/gnomac-{opencode,antigravity}.desktop ~/Applications/{opencode,antigravity} ~/.codex/packages/standalone /etc/yum.repos.d/{claude-code,chatgpt}.repo; do [ ! -e $f ] || exit 1; done; ! rpm -q chatgpt >/dev/null && ! rpm -q claude-code >/dev/null'
echo "== 7. installed again, then removed inside Linux"
for a in $CLIS $APPS; do "$BIN" install "$a" >/dev/null; done
is "all are back" "$CLIS $APPS" "$(apps)"; for a in $CLIS; do ok "$a runs again" runs "$a"; done
is "with their settings" "$kept" "$(guest "cd; sha256sum $KEEP")"
guest 'sudo -n dnf remove -yq claude-code chatgpt; rm -rf ~/.local/bin/{codex,omp,agy} ~/.opencode/bin ~/Applications/{opencode,antigravity}/*.AppImage' >/dev/null 2>&1
is "Gnomac sees it" "" "$(apps)"
"$BIN" setup >/dev/null; is "and setup doesn't bring them back" "" "$(apps)"
for a in $CLIS; do ok "$a stays away" gone "$a"; done
echo "== 8. the Apps page (its own boxes and buttons, without a window): install and remove with one click, one failing in the middle"
page() { GNOMAC_PAGE=1 GNOMAC_PICTURE=$OUT/shots/$M-$1.png GNOMAC_CLICK=$2 "$BIN" 2>&1; }
line() { grep "^\[.\] $1:" <<<"$text"; }
has() { grep -q "^apps:.*\b$1\b" <<<"$("$BIN" status)"; }
"$BIN" remove chrome >/dev/null; guest 'printf "#!/bin/sh\necho mine 9.9\n" > ~/.local/bin/codex; chmod +x ~/.local/bin/codex'
marks=whatsapp,claude,codex,omp,opencodeapp,t3code
text=$(page undo "say,$marks,say,undo,say")
is "the button says what it does, and is off when that is nothing" "[Install] off [Install 6, Remove 1] [Install] off" "$(grep -oE '^\[(Install|Remove)[^]]*\]( off)?' <<<"$text" | xargs)"
ok "WhatsApp's box ticks Chrome's" grep -q '^\[x\] chrome: Will Install' <<<"$text"
is "Undo goes back to what is installed" "[x] t3code: Installed [ ] claude: " "$(for a in t3code claude; do line $a | tail -1 | cut -d'|' -f1; done | xargs) "
text=$(page cancel "$marks,no,install,say")
ok "a cancelled question changes nothing, and keeps the marks" eval 'grep -q "^? Remove from Linux?" <<<"$text" && grep -q "^.Install 6, Remove 1. Nothing" <<<"$text" && has t3code && [ -z "$(apps)" ]'
page run "$marks,yes,install,2,say,$OUT/shots/$M-running.png,wait,say,$OUT/shots/$M-failed.png,20,install,wait,say" > "$OUT/$M-page.txt" & p=$!
within 900 grep -q "Codex terminal command failed" "$OUT/$M-page.txt"; is "the others are installed" "chrome whatsapp claude omp opencodeapp" "$(apps)"
ok "and the one to remove is gone" not has t3code
guest 'rm ~/.local/bin/codex'; wait $p; text=$(cat "$OUT/$M-page.txt")
ok "while it runs: one is at work, others wait" eval 'grep -qE "(Installing|Removing)…" <<<"$text" && grep -q "Waiting…" <<<"$text"'
is "one line sums it up" 1 "$(grep -c '^\[Install 1\] ⚠️ 1 removed, 5 installed, Codex terminal command failed: you have a copy of your own' <<<"$text")"
ok "the failed one stays marked, and says why" grep -q '\[x\] codex: Failed .*which Gnomac leaves alone' <<<"$text"
ok "a second click tries only that one" grep -q '^\[Install\] off 1 installed\.' <<<"$text"
ok "codex runs" runs codex
text=$(page left "agy,2,say"); quiet "$BIN" setup
ok "what is marked but not clicked is not installed by a setup" eval '[[ "$(line agy)" == "[x]"* ]] && gone agy'
echo "== 9. several in a terminal"
is "remove" "3 removed." "$("$BIN" remove claude codex omp 2>&1 | tail -1)"
guest 'printf "#!/bin/sh\necho mine 9.9\n" > ~/.local/bin/codex; chmod +x ~/.local/bin/codex'
out=$("$BIN" install claude codex omp 2>&1); rc=$?
is "install: an exit code, and one line that sums it up" "1 error: 2 installed, Codex terminal command failed" "$rc $(tail -1 <<<"$out" | cut -d: -f1,2)"
guest 'rm ~/.local/bin/codex'; for a in claude omp; do ok "$a runs" runs $a; done
ok "an unknown name installs nothing" eval '! "$BIN" install agy nonsense >/dev/null 2>&1 && gone agy'
echo "== 10. an agent's command and its desktop app, each by itself"
windows() { $ORB run -m "$M" timeout 300 python3 "$PWD/scripts/e2e-agents.py" ChatGPT OpenCode Antigravity; }
quiet "$BIN" install codex opencode agy codexapp opencodeapp agyapp
text=$(page apps-off "codexapp,opencodeapp,agyapp,yes,install,wait,say")
ok "the question names each part, and what stays" eval 'grep -qx "OpenCode: desktop app" <<<"$text" && grep -qx "OpenCode stays in the terminal." <<<"$text" && ! grep -q "^OpenCode: terminal command" <<<"$text"'
is "only the desktop apps are gone" "codex opencode agy" "$(apps | tr ' ' '\n' | grep -E '^(codex|opencode|agy)' | xargs)"
for a in codex opencode agy; do ok "$a still runs without its desktop app" runs $a; done
text=$(page swap "codexapp,opencodeapp,agyapp,codex,opencode,agy,say,yes,install,wait,say")
ok "the other way round, with one click" eval 'grep -q "^.Install 3, Remove 3. " <<<"$text" && grep -q "3 removed, 3 installed\." <<<"$text" && grep -qx "The Codex desktop app stays." <<<"$text"'
for a in codex opencode agy; do ok "$a is gone" gone $a; done
windows
quiet "$BIN" install codex opencode agy; text=$(page both "codex,codexapp,opencode,opencodeapp,agy,agyapp,yes,install,wait,say")
ok "both with one click" eval 'grep -q "6 removed\." <<<"$text" && ! grep -qE "^(The )?(Codex|OpenCode|Antigravity).* stays" <<<"$text" && [[ " $(apps) " != *" codex"* && " $(apps) " != *" opencode"* && " $(apps) " != *" agy"* ]]'
} 2>&1 | clean | tee "$OUT/$M-agents.txt"
finish "$OUT/$M-agents.txt" 94
