#!/bin/bash
# setup.sh [build|disk]: from a fresh clone to KDE in a window. Safe to repeat: skips what is there, never touches an existing disk
# Needs an Apple silicon Mac, Xcode's command line tools and Homebrew; about 15 GB
cd "$(dirname "$0")" || exit 1; set -e; W=$PWD
need="bison flex go libclc libepoxy llvm meson ninja pkgconf qemu rust spirv-llvm-translator spirv-tools slp/krun/krunkit"
miss=; for f in $need; do [ -e "$(brew --prefix)/opt/${f##*/}" ] || miss="$miss $f"; done
[ -z "$miss" ] || { echo "first: brew install$miss"; exit 1; }
export PATH=$W/dep/venv/bin:/opt/homebrew/opt/bison/bin:/opt/homebrew/opt/flex/bin:/opt/homebrew/opt/llvm/bin:$PATH
say() { echo "$(date +%T) $*"; }

build() {
    export MACOSX_DEPLOYMENT_TARGET=26.0 # as in the Makefile
    mkdir -p dep; [ -x dep/venv/bin/mako-render ] || { python3 -m venv dep/venv; dep/venv/bin/pip -q install mako==1.4.3 markupsafe==3.0.4 pyyaml==6.0.5 packaging==26.4; }
    for d in libkrun virglrenderer mesa gvproxy; do
        [ -e dep/$d ] && continue
        say "$d: sources and patches"; read -r url base < patches/$d/BASE; rm -rf dep/$d.new; git init -q dep/$d.new; git -C dep/$d.new remote add origin "$url"
        git -C dep/$d.new fetch -q --depth 1 origin "$base"; git -C dep/$d.new checkout -q -b open-base FETCH_HEAD
        git -C dep/$d.new -c user.name=gnomac -c user.email=gnomac@localhost am -q --keep-cr --committer-date-is-author-date "$W"/patches/$d/*.patch; mv dep/$d.new dep/$d
    done
    [ -e dep/virglrenderer/build/build.ninja ] || meson setup dep/virglrenderer/build dep/virglrenderer --prefix="$W/dep/pfx" -Dbuildtype=release -Dvenus=true -Drender-server-worker=thread >/dev/null
    [ -e dep/mesa/build/build.ninja ] || meson setup dep/mesa/build dep/mesa --prefix="$W/dep/pfx" --buildtype=debugoptimized -Db_ndebug=true -Dplatforms=macos -Dvulkan-drivers=kosmickrisp -Dgallium-drivers= -Dopengl=false -Dzstd=disabled --prefer-static >/dev/null
    for d in virglrenderer mesa; do say "$d: build"; ninja -C dep/$d/build install >dep/$d.log 2>&1 || { tail -30 dep/$d.log; exit 1; }; done
    say "gvproxy: build"; (cd dep/gvproxy && go build -trimpath -buildvcs=false -ldflags "-s -w" -o ../pfx/bin/gvproxy ./cmd/gvproxy) >dep/gvproxy.log 2>&1 || { tail -30 dep/gvproxy.log; exit 1; }
    say "libkrun and the window: build"; make >dep/win.log 2>&1 || { tail -30 dep/win.log; exit 1; }
}

disk() {
    [ -e vm/disk.qcow2 ] && { echo "vm/disk.qcow2 is there already: left alone"; return; }
    mkdir -p vm dep/img; u=https://dl.fedoraproject.org/pub/fedora/linux/releases/45/Cloud/aarch64/images i=Fedora-Cloud-Base-Generic-45-1.4.aarch64.qcow2
    say "Fedora 45: download"; curl -fsSL -C - -o dep/img/$i $u/$i || [ -s dep/img/$i ]; curl -fsSL -o dep/img/sum $u/Fedora-Cloud-45-1.4-aarch64-CHECKSUM
    (cd dep/img && grep "^SHA256 ($i)" sum | sed -E 's/.*\((.*)\) = (.*)/\2  \1/' | shasum -a 256 -c -) || { echo "wrong checksum: delete dep/img/$i"; exit 1; }
    [ -f vm/key ] || ssh-keygen -q -t ed25519 -N '' -C gnomac-krun -f vm/key
    mkdir -p dep/seed; printf 'instance-id: k1\nlocal-hostname: krun\n' > dep/seed/meta-data
    # to Linux the whole Mac is one address: without the exemption four wrong keys, from any program, lock us out for 20 s
    printf "#cloud-config\nusers: [{name: t, sudo: 'ALL=(ALL) NOPASSWD:ALL', groups: [wheel, video, render], shell: /bin/bash, ssh_authorized_keys: ['%s']}]\nwrite_files: [{path: /etc/ssh/sshd_config.d/10-gnomac.conf, content: \"PerSourcePenaltyExemptList 192.168.127.1\"}]\n" "$(cat vm/key.pub)" > dep/seed/user-data
    rm -f vm/seed.iso; hdiutil makehybrid -quiet -iso -joliet -default-volume-name cidata -o vm/seed.iso dep/seed
    # "new" until everything is in it, so that a broken setup starts over
    cp dep/img/$i vm/new.qcow2; qemu-img resize -q vm/new.qcow2 20G; DISK=vm/new.qcow2 SERIAL=vm/serial.log nohup ./run.sh 1600 1000 >/dev/null 2>&1 &
    say "Linux: first start"; for n in $(seq 90); do ./ssh.sh true && break; [ $n = 90 ] && { echo "Linux does not answer: vm/serial.log"; exit 1; }; sleep 1; done
    ./ssh.sh 'cloud-init status --wait >/dev/null' || true
    say "Linux: KDE, Firefox, sound"; ./ssh.sh 'cat > /tmp/kde-setup.sh' < kde-setup.sh; ./ssh.sh 'bash /tmp/kde-setup.sh </dev/null'
    say "Linux: picture timing, video, clipboard"; ./ssh.sh 'sudo dnf install -yq gcc gcc-c++ pkgconf qt6-qtbase-devel libva-devel </dev/null'; ./hold.sh; ./video/install.sh; ./clip-setup.sh; ./camera-setup.sh; ./net-setup.sh; ./quit-setup.sh
    ./ssh.sh 'sync; sudo poweroff' || true; for n in $(seq 60); do pgrep -f '^./win vm/new' >/dev/null || break; sleep 0.5; done; pgrep -f '^./win vm/new' >/dev/null && { echo "Linux does not shut down"; exit 1; }
    mv vm/new.qcow2 vm/disk.qcow2
}

case "$1" in build) build;; disk) disk;; *) build; disk;; esac
say "done. ./go.sh starts it, ./stop.sh stops it"
