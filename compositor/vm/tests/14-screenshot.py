# session: start3.sh
# Print Screen saves the screen; ordinary programs may not read it.
sh('rm -rf ~/Pictures/Screenshots')
refused = sh(ENV + " timeout 10 grim /tmp/wmtest/steal.png 2>&1; echo exit=$?; ls /tmp/wmtest/steal.png 2>/dev/null")
check("an ordinary program cannot read the screen", 'exit=0' not in refused and 'steal.png' not in refused.split('\n')[-2:], refused)
vm.move(900, 600); nap(); key('print'); nap(3); shot('100-qemu')
names = sh('ls ~/Pictures/Screenshots/').strip()
check("Print Screen saves a picture", names.endswith('.png'), (names, sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | tail -5')))
mine = fetch('cat ~/Pictures/Screenshots/*.png', '101-print.png')
size = subprocess.run(['magick', 'identify', '-format', '%wx%h', mine], capture_output=True, text=True).stdout
check("it is the whole screen", size == '1280x800', size)
r = subprocess.run(['magick', 'compare', '-metric', 'AE', '-fuzz', '4%', mine, f'{SHOTS}/100-qemu.png', 'null:'], capture_output=True, text=True)
different = float((r.stderr.split() or ['1e9'])[0])
# the pointer is only in the other picture, and a text cursor may blink between them
check("and it shows what is on the screen, the right way up", different < 1500, different)
clip = sh(ENV + " timeout 5 wl-paste -t image/png | cmp - ~/Pictures/Screenshots/*.png && echo same").strip()
check("the picture is on the clipboard too", clip == 'same', clip)
typ('a'); check("the session carries on", 'a' in last('two', 'text'), last('two', 'text'))
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic\\|could not take' | tail -5"); check("no errors", errs.strip() == '', errs)
