# VM tests for zohara-session

`all.sh` builds the compositor in the `zd-build` container, starts the touch-test VM, runs every file in `tests/` on a
real virtual screen with mouse, keyboard and touch, and shuts the VM down. Nothing touches the laptop's own screen.

Needs outside the repository: the VM in `$ZVM_DIR` (default `~/zohara-vm/touch-test`: `disk.qcow2`, `run.sh`, `vmkey`),
reachable on port 2223, with `gtk4`, `gtk4-layer-shell`, `python-gobject`, `foot` and the PAM file
`/etc/pam.d/zohara-test` (`pam_permit` for account and auth, `pam_systemd` for the session). ImageMagick on the host.

* `run.py tests/01-windows.py` runs one file. Screenshots land in `$ZVM_DIR/wm/`.
* `guest/` holds the test programs that run inside the VM. `guest/finger.py` is the virtual touchscreen.
* `38-input-method.py` and `39-suspend.py` use small programs spoken by hand (`guest/wire.py`, `ime.py`, `typer.py`,
  `wlock.py`); `39` also needs `dbus-daemon` in the VM and never sleeps it (`guest/fake_logind.py`).
* `40-x11.py` needs `xwayland-satellite`, `xterm` and `xorg-xprop` in the VM.
* `36-screens.py` needs `ZVM_GPUS=2 vm.sh start` (two virtual screens); `162` checks its second screen only then.
* With `ZVM_GPUS=2` the machine's pointer is spread over both screens, so every click lands beside its place: start the
  VM that way only for `36` and `162`.
* The screen sharing tests (`180` to `187`, helpers in `sharing.py`) need `xdg-desktop-portal`, `xdg-desktop-portal-wlr`,
  `pipewire`, `wireplumber`, `gst-plugin-pipewire`, `gst-python` and, for `185` (a real browser), `chromium`. Without
  chromium 185 says so and checks nothing. (`43` expects the power mode `balanced` at its start.)
* The checks use screen positions: a failed check may be a wrong position. Look at the screenshot first.

The lock screen test types the VM account's password from `~/zohara-vm/touch-test/password` (not kept in the repository).
