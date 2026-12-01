#!/bin/sh
# Builds, starts the VM, runs every check and shuts the VM down again.
set -e
cd "$(dirname "$0")"
./build.sh >/dev/null
./vm.sh start >/dev/null
trap './vm.sh stop >/dev/null' EXIT
python3 -B run.py tests/*.py
