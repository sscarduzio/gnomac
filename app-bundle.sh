#!/bin/bash
# app-bundle.sh: makes "Gnomac Next.app" here: double-click it and Linux starts, with KDE and the Mac's clipboard.
# ponytail: it uses this folder's vm/ and dep/, so it only works on this Mac; put them inside to give it to others
cd "$(dirname "$0")" || exit 1; make >/tmp/gk-win.log 2>&1 || { tail -20 /tmp/gk-win.log; exit 1; }
A="Gnomac Next.app"; rm -rf "$A"; mkdir -p "$A/Contents/MacOS" "$A/Contents/Resources"; cp win "$A/Contents/MacOS/win"
T=$(mktemp -d); mkdir $T/i.iconset; for s in 16 32 128 256 512; do for k in 1 2; do n=$((s*k)); [ $k = 1 ] && x= || x=@2x; sips -s format png -z $n $n art/icon.png --out $T/i.iconset/icon_${s}x$s$x.png >/dev/null; done; done; iconutil -c icns -o "$A/Contents/Resources/icon.icns" $T/i.iconset; rm -rf $T
cat > "$A/Contents/MacOS/start" <<S
#!/bin/bash
cd "$PWD" || exit 1
pgrep -f '^./win vm/' >/dev/null && { osascript -e 'display alert "Linux is already running" message "Close its window first."'; exit 1; }
S=/tmp/gnomac-krun.sock; rm -f \$S; $(which gvproxy) -mtu 1500 -ssh-port 2244 -listen-vfkit unixgram://\$S -pid-file vm/gv.pid >vm/gv.log 2>&1 & g=\$!
for i in \$(seq 50); do [ -S \$S ] && break; sleep 0.1; done
exec 9> >(cat >/dev/null; kill \$g) # the window holds the other end: when it is gone, so is the network
(exec 9>&-; for i in \$(seq 120); do ./ssh.sh "sudo timedatectl set-timezone \$(readlink /etc/localtime | sed 's|.*zoneinfo/||'); sudo systemctl start desk" && break; sleep 0.3; done) >/dev/null 2>&1 &
export VK_DRIVER_FILES=\$PWD/dep/pfx/share/vulkan/icd.d/kosmickrisp_mesa_icd.aarch64.json DYLD_FALLBACK_LIBRARY_PATH=/opt/homebrew/lib SERIAL=vm/serial.log CPUS=\${CPUS-$(($(sysctl -n hw.ncpu)-1))}
exec -a ./win "\$(dirname "\$0")/win" vm/disk.qcow2 vm/seed.iso \$S 2880 1800 >vm/win.log 2>&1
S
chmod +x "$A/Contents/MacOS/start"
cat > "$A/Contents/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>CFBundleExecutable</key><string>start</string><key>CFBundleIdentifier</key><string>io.github.sscarduzio.gnomac.next</string><key>CFBundleName</key><string>Gnomac Next</string><key>CFBundlePackageType</key><string>APPL</string><key>CFBundleIconFile</key><string>icon</string><key>NSHighResolutionCapable</key><true/></dict></plist>
P
codesign -f -s - "$A" 2>&1 | grep -v replacing; echo "$PWD/$A"
