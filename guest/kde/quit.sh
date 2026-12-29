#!/bin/bash
# /usr/local/bin/gnomac-quit: the engine runs it when the Mac window is closed. Programs ask about unsaved work, then Linux shuts down
XDG_RUNTIME_DIR=/run/user/$(id -u); export XDG_RUNTIME_DIR
k() { busctl --user --timeout=5 call org.kde.KWin "/Scripting$1" "${@:2}"; }
k "" org.kde.kwin.Scripting unloadScript s gnomac-quit >/dev/null
n=$(k "" org.kde.kwin.Scripting loadScript ss /opt/gnomac/kde/quit.js gnomac-quit) && k "/Script${n#i }" org.kde.kwin.Script run
