#!/bin/bash
# licences.sh: collects the licence texts of all that is inside the app into licences/ (kept in git; run it again after an update of libkrun, Mesa, virglrenderer or a brew upgrade)
cd "$(dirname "$0")" || exit 1; set -e; B=$(brew --prefix); O=$PWD/licences; mkdir -p "$O"; rm -f "$O"/*
for l in libkrun:dep/libkrun/LICENSE virglrenderer:dep/virglrenderer/COPYING mesa:dep/mesa/licenses/MIT gvproxy:$B/opt/gvproxy/LICENSE krunkit:$B/opt/krunkit/LICENSE libepoxy:$B/opt/libepoxy/COPYING spirv-tools:$B/opt/spirv-tools/LICENSE vulkan-loader:$B/opt/vulkan-loader/LICENSE.txt; do cp "${l#*:}" "$O/${l%%:*}.txt"; done; cp LICENSE "$O/gnomac.txt"
curl -fsSL https://www.gnu.org/licenses/gpl-3.0.txt > "$O/gnomac-gpl-3.txt"
curl -fsSL https://raw.githubusercontent.com/tianocore/edk2/master/License.txt > "$O/edk2-firmware.txt"
say() { echo; echo "==== $1"; shift; cat "$@"; }
texts() { find "$1" -maxdepth 1 -type f \( -iname 'licen[sc]e*' -o -iname 'copying*' -o -iname 'notice*' \) | sort; }
(cd dep/libkrun; cargo tree -p libkrun --features blk,net,gpu-virglrenderer,input,ffi -e normal --prefix none -f '{p}|{l}' --target aarch64-apple-darwin | sed 's/ (\*)$//' | grep -v "($PWD" | sort -u) | while IFS='|' read -r p l; do n=${p%% *} v=$(echo "$p" | awk '{print $2}'); d=$(ls -d ~/.cargo/registry/src/*/"$n-${v#v}" 2>/dev/null | head -1)
    t=$([ -n "$d" ] && texts "$d"); if [ -n "$t" ]; then echo "$t" | tr '\n' '\0' | xargs -0 cat | (echo; echo "==== $n $v ($l)"; cat); else echo; echo "==== $n $v ($l): the package has no text of its own; Apache-2.0 is in libkrun.txt, MIT in mesa.txt"; echo "MISSING $n $v $l" >&2; fi; done > "$O/libkrun-crates.txt"
T=$(mktemp -d); trap 'chmod -R u+w "$T"; rm -rf "$T"' EXIT
go version -m "$B/bin/gvproxy" | awk '$1=="dep"{print $2"@"$3}' | while read -r m; do d=$(cd "$T"; GOFLAGS=-modcacherw GOMODCACHE=$T/c go mod download -json "$m" | sed -n 's/.*"Dir": "\(.*\)".*/\1/p'); t=$(texts "$d"); [ -n "$t" ] && (echo; echo "==== $m"; echo "$t" | tr '\n' '\0' | xargs -0 cat) || echo "MISSING $m" >&2; done > "$O/gvproxy-modules.txt"
cp "$B/opt/go/LICENSE" "$O/go.txt"; cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT" "$O/rust.txt" 2>/dev/null || cp "$B/opt/rust/COPYRIGHT" "$O/rust.txt"
grep -c '^====' "$O"/*-*.txt
