#!/bin/bash
# Usage: fetch-srpm.sh <name> <version-release>. Leaves <name>-<v-r>.src.rpm in the current folder, signed by a key this
# machine trusts (else it fails). From Fedora's repos, or, since those keep only a release's first and newest builds,
# from Koji (Fedora's build system), which keeps every build. Koji drops the signed copy of a superseded build after a
# while but keeps the signature: it is put back into the unsigned copy, as Koji itself does.
set -euo pipefail
N=$1 VR=$2 F="$1-$2.src.rpm"
KOJI=${GNOMAC_KOJI:-https://kojipkgs.fedoraproject.org/packages}/$N/${VR%-*}/${VR##*-}
get() { curl -fsSL --retry 2 --connect-timeout 10 --max-time 300 -o "$2" "$1"; }
signed() { grep -q 'signatures OK$' <<<"$(rpmkeys -K "$F" 2>/dev/null)"; }  # an unsigned package says only "digests OK"
repo() { dnf download -q --source "$N-$VR" && signed; }
koji() {
  local k
  for k in $(rpm -q gpg-pubkey --qf '%{VERSION}\n' | sed 's/.*\(.\{8\}\)$/\1/' | sort -u); do
    get "$KOJI/data/signed/$k/src/$F" "$F" 2>/dev/null && signed && return
    get "$KOJI/data/sigcache/$k/src/$F.sig" sig 2>/dev/null && get "$KOJI/src/$F" plain || continue
    # an RPM: 96-byte lead, signature header (16 bytes, 16 per entry, data; padded to 8), then the rest
    python3 - "$F" <<'PY'
import struct, sys
d, sig = open('plain', 'rb').read(), open('sig', 'rb').read()
n, size = struct.unpack('>II', d[104:112])
end = 96 + (16 + 16 * n + size + 7) // 8 * 8
open(sys.argv[1], 'wb').write(d[:96] + sig + d[end:])
PY
    signed && return
  done
  return 1
}
for i in 1 2 3; do  # flaky mirrors
  rm -f -- *.src.rpm sig plain
  { [ -z "${GNOMAC_KOJI_ONLY:-}" ] && repo; } || koji && exit 0
  [ $i = 3 ] || sleep 5
done
rm -f -- *.src.rpm
echo "fetch-srpm.sh: no signed $F in Fedora's repositories or on Koji" >&2; exit 1
