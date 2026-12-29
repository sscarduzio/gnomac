#!/bin/bash
# /usr/local/bin/gnomac-quit: the engine runs it when the Mac window is closed. Programs ask about unsaved work, then Linux shuts down (gnome-ext/)
XDG_RUNTIME_DIR=/run/user/$(id -u) exec busctl --user --timeout=5 call dev.gnomac.Shell /dev/gnomac/Shell dev.gnomac.Shell Quit
