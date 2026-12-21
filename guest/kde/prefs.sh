# shellcheck shell=bash
# KDE Plasma variant of prefs.sh (it hands over here on KDE machines). Live while Plasma runs (user bus).
# Vars: P_FULLSCREEN P_DARK P_XKB ("" = leave the layout alone, else "layout" or "layout+variant") P_LARGE_TEXT P_AUTOSTART
set -uo pipefail
mkdir -p ~/.config/gnomac
# KWin's window (read by its drop-in at the next open). P_FULLSCREEN here = Immersive Mode without the Mac's
# Accessibility permission: with it, Gnomac switches the window to real macOS full screen itself
printf 'KWIN_ARGS=%s\n' "$([ "$P_FULLSCREEN" = 1 ] && echo "--fullscreen 1")" > ~/.config/gnomac/prefs.env
export DBUS_SESSION_BUS_ADDRESS=unix:path=$XDG_RUNTIME_DIR/bus
running() { systemctl --user is-active -q plasma-plasmashell; }
# Dark: Breeze Dark; Light: Breeze Light. The tool writes every color and tells running apps (offscreen: it is a GUI
# program, and Plasma may not be open).
want=$([ "$P_DARK" = 1 ] && echo BreezeDark || echo BreezeLight)
[ "$(kreadconfig6 --group General --key ColorScheme)" = "$want" ] || QT_QPA_PLATFORM=offscreen plasma-apply-colorscheme "$want" >/dev/null
# Large text: every Plasma font 25% bigger (10 pt -> 12.5 pt; KDE's defaults are 10 pt, 8 pt for the smallest)
fonts() {
  local s=$1 small=$2
  kwriteconfig6 --group General --key font "Noto Sans,$s,-1,5,400,0,0,0,0,0,0,0,0,0,0,1"
  kwriteconfig6 --group General --key menuFont "Noto Sans,$s,-1,5,400,0,0,0,0,0,0,0,0,0,0,1"
  kwriteconfig6 --group General --key toolBarFont "Noto Sans,$s,-1,5,400,0,0,0,0,0,0,0,0,0,0,1"
  kwriteconfig6 --group General --key smallestReadableFont "Noto Sans,$small,-1,5,400,0,0,0,0,0,0,0,0,0,0,1"
  kwriteconfig6 --group General --key fixed "Noto Sans Mono,$s,-1,5,400,0,0,0,0,0,0,0,0,0,0,1"
  kwriteconfig6 --group WM --key activeFont "Noto Sans,$s,-1,5,400,0,0,0,0,0,0,0,0,0,0,1"
}
if [ "$P_LARGE_TEXT" = 1 ]; then fonts 12.5 10; else fonts 10 8; fi
# KGlobalSettings FontChanged (1): running Qt/KDE apps reload their fonts
running && dbus-send --session --type=signal /KGlobalSettings org.kde.KGlobalSettings.notifyChange int32:1 int32:0
# Keyboard layout of the Mac (Mac variant). --notify: KWin reloads it at once
if [ -n "$P_XKB" ]; then
  kwriteconfig6 --notify --file kxkbrc --group Layout --key Use true
  kwriteconfig6 --notify --file kxkbrc --group Layout --key LayoutList "${P_XKB%%+*}"
  kwriteconfig6 --notify --file kxkbrc --group Layout --key VariantList "$([ "${P_XKB#*+}" != "$P_XKB" ] && echo "${P_XKB#*+}")"
fi
if [ "$P_AUTOSTART" = 1 ]; then systemctl --user enable -q gnomac-session; else systemctl --user disable -q gnomac-session; fi
echo prefs applied
