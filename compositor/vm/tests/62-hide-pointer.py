# session: start3.sh
# The [mouse] hide_after and hide_while_typing settings: the pointer is not drawn after the chosen time without a
# movement, nor while keys are typed, and it comes back at the next movement. It is looked for on the bare desktop. Only what is drawn changes: the VM cannot show focus.
cfg = '~/.config/zohara/compositor.toml'
def settings(text):
    sh(f'mkdir -p ~/.config/zohara && cat > {cfg}', text.encode()); nap(2.5)
# drawn: something other than the bare desktop just below and right of the tip
drawn = lambda name, x, y: any(pixel(name, x + d, y + d + 2) != pixel(name, x + 60, y + 60) for d in range(1, 8))
sh(f'rm -f {cfg}')
try:
    vm.move(1000, 600); nap(); shot('620-shown')
    check("the pointer is drawn to begin with", drawn('620-shown', 1000, 600), drawn('620-shown', 1000, 600))
    settings('[mouse]\nhide_after = 5\n')
    nap(6); shot('621-hidden')
    check("after the chosen time still, the pointer is not drawn", not drawn('621-hidden', 1000, 600), drawn('621-hidden', 1000, 600))
    vm.move(1010, 610); nap(); shot('622-back')
    check("a movement brings it back", drawn('622-back', 1010, 610), drawn('622-back', 1010, 610))
    settings('[mouse]\nhide_after = 0\nhide_while_typing = true\n')
    key('shift'); nap(); shot('623-typed')
    check("while keys are typed it is not drawn", not drawn('623-typed', 1010, 610), drawn('623-typed', 1010, 610))
    vm.move(1020, 620); nap(); shot('624-moved')
    check("and a movement after typing brings it back", drawn('624-moved', 1020, 620), drawn('624-moved', 1020, 620))
    settings('[touchpad]\nhide_after = 30\n')
    check("the touchpad refuses the hiding settings with their name", 'settings not used' in sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | tail -20"), 'no refusal in the log')
    check("the session is still running", sh('pgrep -nx zohara-session').strip() != '', 'no zohara-session')
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3"); check("no panic", errs.strip() == '', errs)
finally:
    sh(f'rm -f {cfg}')
