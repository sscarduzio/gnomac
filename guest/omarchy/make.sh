# shellcheck shell=bash
# Installs Omarchy (the stable channel, unchanged) on the empty second disk, with the steps and in the order of Omarchy's own installer: the
# orchestrator of omacom/omarchy-iso at Omarchy 4.6.3. Two things differ: nothing is encrypted (the Mac's disk is), and nobody
# is asked anything. Run as root in Fedora's image, which the app starts for this alone and then throws away: it only lends pacman, its
# ssh keys, its user and its name (from seed.iso) to the new Linux. The app puts OMARCHY_KEY and ALARM_KEY before this text.
set -euo pipefail
trap 'kill ${loading:-} 2>/dev/null || true; echo "make.sh: failed at line $LINENO: $BASH_COMMAND" >&2' ERR
U=$(id -nu 1000) DISK=/dev/vdc T=/mnt CHANNEL=stable OPT=noatime,compress=zstd:1
OMA_FPR=40DFB630FF42BCFFB047046CF0134EE680CAC571 ALARM_FPR=68B3537F39A313B3E574D06777193F152BDBE6A6
progress() { echo "GNOMAC_PROGRESS $1"; }
retry() { for i in 1 2 3; do "$@" && return; sleep $((i * 5)); done; return 1; }

# Only ever a disk with nothing on it
[ "$(lsblk -dno TYPE $DISK)" = disk ] && [ "$(lsblk -no NAME $DISK | wc -l)" = 1 ] && [ -z "$(blkid -p $DISK)" ] && cmp -s -n 16777216 $DISK /dev/zero ||
  { echo "the disk for Omarchy is not empty: nothing was changed"; exit 1; }
setenforce 0 2>/dev/null || true  # Fedora's rules are not for another Linux's files

retry dnf install -y -q pacman arch-install-scripts dosfstools zstd >/dev/null
progress 5
# Who may sign: Omarchy's packages and Arch Linux ARM's, nobody else
pacman-key --init 2>/dev/null
for k in "$OMA_FPR $OMARCHY_KEY" "$ALARM_FPR $ALARM_KEY"; do
  echo "${k#* }" >/root/key.asc
  [ "$(gpg --homedir "$(mktemp -d)" --show-keys --with-colons /root/key.asc 2>/dev/null | awk -F: '$1 == "fpr" {print $10; exit}')" = "${k%% *}" ]
  pacman-key --add /root/key.asc 2>/dev/null; pacman-key --lsign-key "${k%% *}" 2>/dev/null
done
# default/pacman/aarch64/pacman-stable.conf and mirrorlist-stable
cat >/root/pacman.conf <<X
[options]
HoldPkg = pacman glibc
Architecture = aarch64
ParallelDownloads = 5
SigLevel = Required DatabaseOptional
LocalFileSigLevel = Optional
[omarchy]
Server = https://pkgs.omarchy.org/$CHANNEL/\$arch
X
for r in core extra alarm; do printf '[%s]\nServer = https://arm-%s-mirror.omarchy.org/$arch/$repo\n' $r $CHANNEL; done >>/root/pacman.conf

# The disk: 2 GB for what starts Linux, the rest for Omarchy's btrfs
sfdisk -q $DISK <<'X'
label: gpt
size=2GiB, type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B, name="OMARCHY_EFI"
type=B921B045-1DF0-41C3-AF44-4C6F280D3FAE, name="omarchy-root"
X
udevadm settle
mkfs.vfat -F 32 -n OMARCHY_EFI ${DISK}1 >/dev/null
mkfs.btrfs -q -L omarchy ${DISK}2
mount -o noatime ${DISK}2 $T
for v in @ @home @log @pkg; do btrfs -q subvolume create $T/$v; done
umount $T
fstab=
for v in "@ /" "@home /home" "@log /var/log" "@pkg /var/cache/pacman/pkg"; do
  mount --mkdir -o "$OPT,subvol=/${v% *}" ${DISK}2 "$T${v#* }"
  # growfs: the disk can be made larger in the app (with repart.d, below)
  fstab+="UUID=$(blkid -s UUID -o value ${DISK}2) ${v#* } btrfs rw,$OPT,subvol=/${v% *}$([ "${v% *}" != @ ] || echo ,x-systemd.growfs) 0 0"$'\n'
done
mount --mkdir -o umask=0077 ${DISK}1 $T/boot
fstab+="UUID=$(blkid -s UUID -o value ${DISK}1) /boot vfat rw,noatime,fmask=0077,dmask=0077,utf8,errors=remount-ro 0 2"

# Packages. What starts Linux is made once, at the end (before that, Omarchy's own hook for it fails: there is no kernel command line yet)
mkdir -p /etc/pacman.d/hooks
ln -sfn /dev/null /etc/pacman.d/hooks/60-mkinitcpio-remove.hook; ln -sfn /dev/null /etc/pacman.d/hooks/90-mkinitcpio-install.hook; ln -sfn /dev/null /etc/pacman.d/hooks/91-omarchy-initcpio-rebuild.hook
# Omarchy's list of apps for this kind of computer is in its package. All go in together: what one needs, another may be the only right one for
omarchy_pacman() { pacman --config /root/pacman.conf --dbpath /root/db --cachedir /root/cache --noconfirm "$@"; }
mkdir -p /root/db /root/cache /root/oma
retry omarchy_pacman -Sywdd omarchy >/dev/null
tar -C /root/oma -xf /root/cache/omarchy-[0-9]*.pkg.tar.*[!g]
# (as far as its servers have them for ARM: its installer leaves the others out too)
apps=$(OMARCHY_PATH=/root/oma/usr/share/omarchy bash /root/oma/usr/bin/omarchy-pkg-defaults aarch64 | sort -u | comm -12 - <(omarchy_pacman -Slq | sort -u))
[ "$(wc -l <<<"$apps")" -gt 100 ]
# how far the download is, of some 3 GB
# (pacman renames files while du counts: du fails then, but its number is good; none at all is no news)
count() { local p was=5; while sleep 3; do p=$((5 + $({ du -sm $T/var/cache/pacman/pkg 2>/dev/null || true; } | awk '{s = $1} END {print s + 0}') / 75)); [ $p -le $was ] || [ $p -gt 45 ] || progress $((was = p)); done; }
count & loading=$!
# shellcheck disable=SC2086
retry pacstrap -C /root/pacman.conf -K -M $T --needed base sudo mkinitcpio btrfs-progs dosfstools zram-generator linux-omarchy linux-omarchy-headers \
  mesa vulkan-virtio vulkan-icd-loader pipewire pipewire-alsa pipewire-jack pipewire-pulse gst-plugin-pipewire libpulse wireplumber \
  base-devel git efibootmgr systemd-ukify omarchy-keyring archlinuxarm-keyring lua51 luarocks neovim omarchy-settings omarchy-nvim omarchy omarchy-boot-systemd openssh $apps 2>&1 |
  awk '/^Packages \([0-9]+\)/ {gsub(/[^0-9]/, "", $2); n = $2}
    /^installing / {i++; p = int(45 + 40 * (n && i < n ? i / n : 1)); if (p > was) {print "GNOMAC_PROGRESS " (was = p); fflush()}; next}
    /^\( *[0-9]+\/[0-9]+\)/ {hook = $0}
    /^error: command failed/ {print "in " hook}
    /^(error|::|==> ERROR)/ || / conflict/ {print; fflush()}'
kill $loading 2>/dev/null || true

# This computer
echo "$fstab" >>$T/etc/fstab
systemd-machine-id-setup --root=$T 2>/dev/null
install -m 644 /etc/hostname $T/etc/hostname
sed -i 's/^#\(en_US.UTF-8 UTF-8\)/\1/' $T/etc/locale.gen; arch-chroot $T locale-gen >/dev/null
echo LANG=en_US.UTF-8 >$T/etc/locale.conf
printf 'KEYMAP=us\nXKBLAYOUT=us\n' >$T/etc/vconsole.conf
ln -sfn /usr/share/zoneinfo/UTC $T/etc/localtime  # the engine sets the Mac's
install -d $T/etc/kernel $T/etc/cmdline.d $T/etc/repart.d
echo "root=PARTUUID=$(blkid -s PARTUUID -o value ${DISK}2) zswap.enabled=0 rootflags=subvol=@ rw rootfstype=btrfs" >$T/etc/kernel/cmdline
echo 'console=tty0 acpi=nospcr' >$T/etc/cmdline.d/00-omarchy-console.conf
echo 'plymouth.enable=0 net.ifnames=0' >$T/etc/cmdline.d/90-gnomac.conf  # the Mac's window has a splash of its own; eth0, as net.sh has it
printf '[Partition]\nType=root\n' >$T/etc/repart.d/50-gnomac-root.conf
cp /root/pacman.conf $T/etc/pacman.conf  # until Omarchy puts its own there

# The user, without a password as on Gnomac's other desktops, and the way in for the Mac. The rule for ssh comes before the firewall is on
arch-chroot $T useradd -m -u 1000 -G wheel,video,render -s /bin/bash "$U"
arch-chroot $T passwd -q -l root
install -m 440 /dev/stdin $T/etc/sudoers.d/90-gnomac <<<"$U ALL=(ALL) NOPASSWD:ALL"
install -d -m 700 $T/home/"$U"/.ssh; install -m 600 /home/"$U"/.ssh/authorized_keys $T/home/"$U"/.ssh/; chown -R 1000:1000 $T/home/"$U"/.ssh
cp -p /etc/ssh/ssh_host_ed25519_key{,.pub} $T/etc/ssh/; chown root:root $T/etc/ssh/ssh_host_*; chmod 600 $T/etc/ssh/ssh_host_ed25519_key
arch-chroot $T systemctl enable -q sshd
arch-chroot $T ufw allow from 192.168.127.1 comment 'the Mac' >/dev/null || true
grep -q '192.168.127.1' $T/etc/ufw/user.rules

# Omarchy's setup of the system, then of the user
in_omarchy() { arch-chroot "$@" >>/root/setup.log 2>&1 || { tail -30 /root/setup.log; return 1; }; }
env=(env --unset=XDG_RUNTIME_DIR OMARCHY_PATH=/usr/share/omarchy OMARCHY_INSTALL=/usr/share/omarchy/install OMARCHY_INSTALL_USER="$U" OMARCHY_MIRROR="$CHANNEL"
  OMARCHY_RUNTIME_PACKAGE=omarchy OMARCHY_SETTINGS_PACKAGE=omarchy-settings OMARCHY_NVIM_PACKAGE=omarchy-nvim
  OMARCHY_INSTALL_LOG_FILE=/var/log/omarchy-install.log OMARCHY_LOG_TO_STDOUT=1 MISE_OFFLINE=1 MISE_LOG_LEVEL=error LANG=en_US.UTF-8)
install -m 666 /dev/null $T/var/log/omarchy-install.log
in_omarchy $T "${env[@]}" omarchy-apply-system --install-user "$U" --first-install
progress 90
arch-chroot $T systemctl disable -q greetd  # the engine starts the desktop
in_omarchy -u "$U" $T "${env[@]}" HOME=/home/"$U" USER="$U" LOGNAME="$U" omarchy-provision-user --force --first-install
chmod 644 $T/var/log/omarchy-install.log
in_omarchy $T env OMARCHY_BOOT_ESP=/boot omarchy-boot-switch install --no-efi-register
[ -s $T/boot/EFI/BOOT/BOOTAA64.EFI ] && ls $T/boot/EFI/Linux/omarchy-*.efi >/dev/null && grep -q /var/lib/omarchy/boot $T/etc/fstab && [ -f $T/home/"$U"/.local/state/omarchy/done/finalize-user ]
progress 97

rm -rf ${T:?}/var/cache/pacman/pkg/*
rm -f $T/etc/resolv.conf; ln -s ../run/systemd/resolve/stub-resolv.conf $T/etc/resolv.conf
arch-chroot $T /usr/lib/systemd/systemd-update-done
# Omarchy's copy of the system as it was installed, for its factory reset
gpgconf --homedir $T/etc/pacman.d/gnupg --kill all || true
mount --mkdir -o subvolid=5 ${DISK}2 /root/top
btrfs -q subvolume snapshot -r /root/top/@ /root/top/@factory
fstrim $T; fstrim $T/boot
umount /root/top; umount -R $T; sync
echo "Omarchy is installed"
