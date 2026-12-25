#!/bin/bash
# vm.sh start | stop | ssh COMMAND...   the touch-test VM (kept outside the repository, in $ZVM_DIR).
D="${ZVM_DIR:-$HOME/zohara-vm/touch-test}"
PORT=$(cat "$D/port" 2>/dev/null || echo 2223)
G=(ssh -i "$D/vmkey" -o IdentitiesOnly=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=3 -p "$PORT" tester@127.0.0.1)
running() { pgrep -f "^qemu.*unix:$D/qmp.sock" >/dev/null; }
case "$1" in
start)
    running || (cd "$D" || exit 1; setsid ./run.sh >run.log 2>&1 </dev/null &)
    for _ in $(seq 60); do "${G[@]}" true 2>/dev/null && { echo up; exit 0; }; read -rt 3 <> <(:) || true; done
    echo "the VM did not answer" >&2; exit 1 ;;
stop)
    running || { echo off; exit 0; }
    "${G[@]}" 'sudo systemctl stop zt 2>/dev/null; sudo systemctl poweroff' || true
    for _ in $(seq 40); do running || { echo off; exit 0; }; read -rt 2 <> <(:) || true; done
    echo "still running" >&2; exit 1 ;;
ssh) shift; exec "${G[@]}" "$@" ;;
*) echo "use: vm.sh start|stop|ssh COMMAND" >&2; exit 2 ;;
esac
