# VM tests for zohara-session

`all.sh` builds the compositor in the `zd-build` container, starts the touch-test VM, runs every file in `tests/` on a
real virtual screen with mouse, keyboard and touch, and shuts the VM down. Nothing touches the laptop's own screen.

Needs outside the repository: the VM in `$ZVM_DIR` (default `~/zohara-vm/touch-test`: `disk.qcow2`, `run.sh`, `vmkey`),
reachable on port 2223, with `gtk4`, `gtk4-layer-shell`, `python-gobject`, `foot` and the PAM file
`/etc/pam.d/zohara-test` (`pam_permit` for account and auth, `pam_systemd` for the session). ImageMagick on the host.

* `run.py tests/01-windows.py` runs one file. Screenshots land in `$ZVM_DIR/wm/`.
* `guest/` holds the test programs that run inside the VM. `guest/finger.py` is the virtual touchscreen.
* The checks use screen positions: a failed check may be a wrong position. Look at the screenshot first.
