#!/bin/sh
# Builds, starts both VMs, runs every check on the two at once and shuts them down again. The second VM is made once by
# second.sh. With ZVM_ONE=1 everything runs on the first VM alone, in order.
set -e
cd "$(dirname "$0")"
A="${ZVM_DIR:-$HOME/zohara-vm/touch-test}"
./build.sh >/dev/null
# from a fresh boot: some tests read the journal since then
./vm.sh stop >/dev/null
if [ -n "$ZVM_ONE" ]; then
    trap './vm.sh stop >/dev/null' EXIT
    ./vm.sh start >/dev/null
    python3 -B run.py tests/*.py
    exit
fi
ZVM_DIR="$A-2" ./vm.sh stop >/dev/null
[ -f "$A-2/disk.qcow2" ] || bash second.sh
trap './vm.sh stop >/dev/null; ZVM_DIR="$A-2" ./vm.sh stop >/dev/null' EXIT
./vm.sh start >/dev/null
ZVM_DIR="$A-2" ./vm.sh start >/dev/null
python3 -B both.py "$@"
