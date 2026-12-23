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
for a in $CLIS $APPS; do "$BIN" remove "$a" >/dev/null; done
was=$(guest "$SHELL_FILES")
echo "== 1. a copy the user put there"
guest 'mkdir -p ~/.local/bin; printf "#!/bin/sh\necho mine 9.9\n" > ~/.local/bin/agy; chmod +x ~/.local/bin/agy'
ok "is not installed over" fails agy "leaves your own copy alone"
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
} 2>&1 | clean | tee "$OUT/$M-agents.txt"
finish "$OUT/$M-agents.txt" 64
