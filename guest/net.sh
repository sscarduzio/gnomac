#!/bin/bash
# net.sh: (in Linux, as root, again does no harm) .local and one-word names are asked of the Mac too; and the Mac may send 64 kB at once: 7 times as fast, for a fifth of the work,
# while the MTU stays 1500: a VPN in Linux derives its own from it, and the Mac sends no packets over 9 kB
set -e
if command -v authselect >/dev/null; then authselect current | grep -q with-mdns4 && authselect disable-feature with-mdns4 >/dev/null
else # Omarchy, whose omarchy-settings writes this file anew with each of its updates
  mkdir -p /etc/pacman.d/hooks; cat > /etc/pacman.d/hooks/zz-gnomac-names.hook <<'X'
[Trigger]
Operation = Install
Operation = Upgrade
Type = Package
Target = omarchy-settings
Target = omarchy-settings-dev
[Action]
Description = Gnomac: .local names are asked of the Mac
When = PostTransaction
Exec = /usr/bin/sed -i 's/ mdns[a-z0-9_]* \[NOTFOUND=return\]//' /etc/nsswitch.conf
X
  sh -c "$(sed -n 's/^Exec = //p' /etc/pacman.d/hooks/zz-gnomac-names.hook)"
fi
mkdir -p /etc/systemd/resolved.conf.d; printf '[Resolve]\nDNS=192.168.127.1\nDomains=~local\nResolveUnicastSingleLabel=yes\n' > /etc/systemd/resolved.conf.d/gnomac.conf
printf '[connection-gnomac]\nmatch-device=interface-name:eth0\nethernet.mtu=1500\n' > /etc/NetworkManager/conf.d/gnomac.conf
cat > /etc/NetworkManager/dispatcher.d/50-gnomac <<'X'
#!/bin/sh
# connectivity-change names no interface: once online, NetworkManager adds its routes again, without this
case $2 in up|dhcp4-change|reapply|connectivity-change) ip route show dev eth0 | sed 's/ advmss [0-9]*//' | while read -r r; do ip route replace $r dev eth0 advmss 65480; done;; esac
X
chmod 755 /etc/NetworkManager/dispatcher.d/50-gnomac; systemctl restart systemd-resolved; systemctl reload NetworkManager; nmcli -g NAME,DEVICE connection show --active | sed -n 's/:eth0$//p' | while read -r c; do nmcli connection up "$c" >/dev/null; done
