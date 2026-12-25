# session: start3.sh
# Programs drawing with the graphics card. Needs the VM started with ZVM_GL=1; otherwise nothing is checked.
# QEMU cannot screenshot this virtual card, so the checks read what the programs report.
if not GPU:
    print('   (skipped: the VM has no graphics card to draw with; ZVM_GL=1 vm.sh start)')
else:
    check("the compositor draws with the graphics card", 'hardware drawing' in sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager'))
    sh(ENV + " (WAYLAND_DEBUG=1 timeout 14 stdbuf -oL es2gears_wayland -info > gears.log 2>&1 &) "); nap(16)
    made = sh('grep -c "zwp_linux_buffer_params_v1#[0-9]*\\.create\\|zwp_linux_buffer_params_v1@[0-9]*\\.create" /tmp/wmtest/gears.log').strip()
    info = sh('grep -i "frames in\\|error\\|failed" /tmp/wmtest/gears.log | grep -v "wl_display" | head -8')
    card = sh(ENV + " timeout 20 eglinfo -B -p wayland 2>&1 | grep -i 'renderer'")
    check("a GL program draws with the card", 'virgl' in card.lower() and 'llvmpipe' not in card.lower(), card)
    check("it hands its pictures over as graphics buffers", made.isdigit() and int(made) > 0, (made, info))
    check("and frames keep being shown", 'frames in' in info, info)
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic\\|drawing failed\\|could not show' | tail -5"); check("no drawing errors", errs.strip() == '', errs)
