# session: start-compositor-shell.sh
# shell: compositor
# The card that names the desktop gone to shows the whole name. Look at 212-name.png: the check only sees the card there.
try:
    vm.move(400, 300); nap(2)
    before = None
    shot('212-before')
    vm.press('meta_l', '2'); nap(0.7); shot('212-name')
    check("a card comes up for the desktop", pixel('212-name', 600, 648) != pixel('212-before', 600, 648) or pixel('212-name', 570, 648) != pixel('212-before', 570, 648),
          (pixel('212-name', 600, 648), pixel('212-before', 600, 648)))
    errs = sh("grep -i -E 'panic|CRITICAL' /tmp/wmtest/shell.log")
    check("no panic or error in the shell", errs.strip() == '', errs)
finally:
    vm.press('meta_l', '1'); nap(1)
