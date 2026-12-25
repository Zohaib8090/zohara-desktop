# session: start-zshell.sh
# Programs started in the session may use the portals (file choosers, light or dark, screen sharing). A sign-in on the
# computer's own screen passes a capability on (CAP_WAKE_ALARM, as SDDM and this test's PAM session do); a program that has it
# is refused by xdg-desktop-portal: "Portal operation not allowed: Unable to open /proc/PID/root".
# Not checked here: a file chooser and screen sharing in a real program.
def status(what):
    return sh(f"p=$(pgrep -f '{what}' | head -1); grep CapAmb /proc/$p/status; ls /proc/$p/root/ > /dev/null 2>&1 && echo open || echo shut").split()
mine = sh("grep CapPrm /proc/$(pgrep -nx zohara-session)/status").split()
check("the session was given a capability by the sign-in, so this test means something", mine[-1:] != ['0' * 16] and len(mine) == 2, mine)
got = status('win[.]py ONE'); check("a program of the session is not given it", got[1:] == ['0' * 16, 'open'], got)
got = status('zohara-shell --[c]onfig'); check("nor is the shell", got[1:] == ['0' * 16, 'open'], got)
log = sh('cat /tmp/wmtest/shell.log /tmp/wmtest/one.log'); check("the portal refused neither", 'not allowed' not in log, log[-500:])
shot('1060-portals')
