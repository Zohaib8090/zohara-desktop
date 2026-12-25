#!/bin/bash
# second.sh   makes the second test VM: a copy of the first in $ZVM_DIR-2, on its own port. The first must be off.
# On btrfs the copy takes no room until it changes. Run again to start it afresh from the first.
set -e
A="${ZVM_DIR:-$HOME/zohara-vm/touch-test}"; B="$A-2"
here=$(cd "$(dirname "$0")" && pwd)
for d in "$A" "$B"; do
    pgrep -f "^qemu.*unix:$d/qmp.sock" >/dev/null && { echo "$d is running; stop it first" >&2; exit 1; }
done
mkdir -p "$B"
for f in disk.qcow2 OVMF_VARS.fd vmkey password; do cp --reflink=auto -p "$A/$f" "$B/$f"; done
echo 2224 >"$B/port"
sed -e 's/hostfwd=tcp:127.0.0.1:2223-/hostfwd=tcp:127.0.0.1:2224-/' -e 's/-name zohara-touch-test /-name zohara-touch-test-2 /' -e 's/-m 3072 /-m 2560 /' "$A/run.sh" >"$B/run.sh"
chmod 700 "$B/run.sh"
grep -q ':2224-' "$B/run.sh" || { echo "the port in $A/run.sh was not found" >&2; exit 1; }
echo "$B is ready"
