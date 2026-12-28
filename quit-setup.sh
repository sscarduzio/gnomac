#!/bin/bash
# quit-setup.sh: puts quit.js into Linux; `gnomac-quit` there runs it
cd "$(dirname "$0")"; ./ssh.sh 'sudo install -Dm644 /dev/stdin /usr/local/share/gnomac/quit.js' < quit.js && ./ssh.sh 'sudo install -m755 /dev/stdin /usr/local/bin/gnomac-quit; sync' <<'S'
#!/bin/bash
export XDG_RUNTIME_DIR=/run/user/$(id -u); k() { busctl --user --timeout=5 call org.kde.KWin /Scripting"$@"; }
k "" org.kde.kwin.Scripting unloadScript s gnomac-quit >/dev/null
n=$(k "" org.kde.kwin.Scripting loadScript ss /usr/local/share/gnomac/quit.js gnomac-quit) && k "/Script${n#i }" org.kde.kwin.Script run
S
./ssh.sh 'sudo install -Dm644 /dev/stdin /etc/systemd/user/gnomac-off.service; systemctl --user daemon-reload; sync' <<'S'
[Service]
Type=oneshot
ExecStart=sudo poweroff
S
