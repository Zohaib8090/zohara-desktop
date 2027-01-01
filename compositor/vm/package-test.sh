#!/bin/bash
# Installs the package in the VM, logs into the Zohara session through the real login screen, removes the package and
# logs into Plasma again. Build first: packaging/arch/build.sh. The VM must be up (vm.sh start).
set -u
cd "$(dirname "$0")"
pkg=$(ls out/zohara-compositor-[0-9]*.pkg.tar.zst | tail -1) || exit 1
V=./vm.sh; fails=0
check() { if [ "$1" = 0 ]; then echo "PASS $2"; else echo "FAIL $2 -> $3"; fails=$((fails + 1)); fi; }
shot() { ZOHARA_VM_DIR="${ZVM_DIR:-$HOME/zohara-vm/touch-test}" python3 -B qmp.py shot "${ZVM_DIR:-$HOME/zohara-vm/touch-test}/wm/$1.png" >/dev/null; }
# The session before is ended first, as signing out does: a Plasma that is cut off while it starts (the VM signs in to it at
# boot) leaves its kwin behind, which keeps the graphics card, and then neither the login screen nor a session can start.
login() { # login SESSION: automatic sign-in into that session, then wait
    $V ssh "sudo sed -i 's/^Session=.*/Session=$1/' /etc/sddm.conf.d/zz-secfix-test.conf /etc/sddm.conf; sudo systemctl stop sddm
        systemctl --user stop graphical-session.target plasma-workspace.target plasma-kwin_wayland.service 2>/dev/null
        for i in \$(seq 20); do pgrep -x 'kwin_wayland|plasmashell|zohara-session' >/dev/null || break; sleep 0.5; done
        pgrep -a -x 'kwin_wayland|plasmashell|zohara-session' && echo 'the session before did not end'
        sudo systemctl reset-failed sddm; sudo systemctl start sddm"; sleep 20; }
$V ssh 'sudo systemctl stop zt 2>/dev/null; pacman -Qo /usr/bin/grim >/dev/null 2>&1 || sudo rm -f /usr/bin/grim; sudo rm -f /usr/bin/zohara-shell /usr/bin/zohara-lock /usr/bin/zohara-record /usr/bin/zohara-session /usr/bin/zohara-session-start /usr/local/bin/zohara-session /usr/local/bin/zohara-shell /usr/local/bin/zohara-lock /usr/local/bin/zohara-record /usr/local/bin/zohara-session-start /usr/share/wayland-sessions/zohara.desktop /usr/lib/systemd/user/zohara-session.target /usr/share/xdg-desktop-portal/zohara-portals.conf /usr/share/zohara/share-portal.conf; mkdir -p ~/.config/zohara; rm -f ~/.config/zohara/autostart ~/.config/zohara/compositor.toml ~/.config/zohara/desktop.toml'
cat "$pkg" | $V ssh 'cat > /tmp/zc.pkg.tar.zst'
out=$($V ssh 'sudo pacman -U --noconfirm /tmp/zc.pkg.tar.zst 2>&1; echo "exit=$?"'); case "$out" in *exit=0*) r=0 ;; *) r=1 ;; esac; check $r "the package installs" "$out"
out=$($V ssh 'pacman -Qlq zohara-compositor | grep -v "/$"'); case "$out" in */usr/share/wayland-sessions/zohara.desktop*) r=0 ;; *) r=1 ;; esac; check $r "it adds the login screen entry" "$out"
login zohara; shot 150-package-session
out=$($V ssh 'pgrep -a -x zohara-session; head -5 ~/.local/state/zohara/session.log'); case "$out" in *"zohara-session --drm"*) r=0 ;; *) r=1 ;; esac; check $r "the login screen starts the Zohara session" "$out"
out=$($V ssh 'pgrep -a foot | head -2'); [ -n "$out" ]; check $? "and a terminal opens in it" "no terminal"
out=$($V ssh 'sleep 3; pgrep -a -x zohara-shell; grep -i "zohara-shell\|not a layer surface" ~/.local/state/zohara/session.log | head -5'); case "$out" in *"not a layer surface"*|*"no window list"*) r=1 ;; *zohara-shell*) r=0 ;; *) r=1 ;; esac; check $r "the shell runs, as a bar" "$out"
out=$($V ssh 'sleep 3; ls -ld /var/lib/zohara-greeter/$USER; ls -l /var/lib/zohara-greeter/$USER'); case "$out" in *wallpaper*) r=0 ;; *) r=1 ;; esac; check $r "the sign-in screen gets the session's wallpaper" "$out"
out=$($V ssh 'test -x /usr/bin/zohara-lock && test -f /etc/pam.d/zohara-lock && echo ok'); [ "$out" = ok ]; check $? "the lock screen and its password rules are there" "$out"
# Sign out, pressed in the power menu as a person does it: the sign-in screen must come back, not a black screen
python3 -B -c "
import drive
drive.key('meta_l', 'x'); drive.nap(2)
for _ in range(4): drive.key('shift', 'tab')
drive.key('ret'); drive.nap(1); drive.key('tab'); drive.key('ret')
" ; sleep 15; shot 150c-signed-out
out=$($V ssh 'pgrep -a -x zohara-session; pgrep -a -f sddm-greeter | head -1; journalctl -b -u sddm --no-pager | tail -3'); case "$out" in *"zohara-session --drm"*) r=1 ;; *sddm-greeter*) r=0 ;; *) r=1 ;; esac; check $r "Sign out brings the sign-in screen back" "$out"
case "$out" in *themes/zohara*) r=0 ;; *) r=1 ;; esac; check $r "and it is Zohara's own" "$out"
# a session that cannot start must not leave a black screen: Plasma comes up instead
$V ssh 'sudo cp /usr/bin/zohara-session /tmp/zohara-session.real; sudo rm /usr/bin/zohara-session; printf "#!/bin/sh\nexit 1\n" | sudo tee /usr/bin/zohara-session >/dev/null; sudo chmod 755 /usr/bin/zohara-session'
login zohara; $V ssh 'for i in $(seq 60); do pgrep -x plasmashell >/dev/null && break; sleep 1; done; sleep 5'; shot 150b-fallback
out=$($V ssh 'pgrep -a -x plasmashell | head -1; tail -2 ~/.local/state/zohara/session.log'); case "$out" in *plasmashell*"starting Plasma instead"*) r=0 ;; *) r=1 ;; esac; check $r "a session that fails as it starts gives Plasma instead" "$out"
$V ssh 'sudo install -m755 /tmp/zohara-session.real /usr/bin/zohara-session'
out=$($V ssh 'sudo pacman -R --noconfirm zohara-compositor 2>&1; echo "exit=$?"; ls /usr/bin/zohara-session* /usr/bin/zohara-shell /usr/bin/zohara-lock /usr/bin/zohara-record /usr/share/wayland-sessions/zohara.desktop 2>/dev/null'); case "$out" in *exit=0*) r=0 ;; *) r=1 ;; esac; check $r "the package is removed" "$out"
case "$out" in *"/usr/bin/zohara-"*) r=1 ;; *) r=0 ;; esac; check $r "leaving nothing of it behind" "$out"
login plasma; sleep 15; shot 151-plasma-again
out=$($V ssh 'pgrep -a -x plasmashell | head -1'); [ -n "$out" ]; check $? "Plasma still logs in" "no plasmashell"
echo "failures: $fails"; exit $((fails > 0))
