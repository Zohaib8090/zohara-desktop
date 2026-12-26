# session: start-zshell.sh
# env: GSK_RENDERER=cairo
# Super+R runs a typed command; Escape closes the box without running; Super+E opens the home folder.
nap(3); click(132, 776); nap(1); click(212, 776)   # by way of ONE: a click on the button of the window in use minimises it
sh('rm -f /tmp/wmtest/ran /tmp/wmtest/opened')
boxes = lambda: int(sh('pgrep -fcx "zohara-shell --run"').strip() or 0)
key('meta_l', 'r'); nap(3); check("Super+R opens the box", boxes() == 1, boxes())
key('meta_l', 'r'); nap(1.5); check("a second Super+R opens no second one", boxes() == 1, boxes())
typ('touch /tmp/wmtest/ran'); key('ret'); nap(2)
check("Enter runs what was typed", sh('ls /tmp/wmtest/ran 2>/dev/null').strip() == '/tmp/wmtest/ran', sh('ls /tmp/wmtest'))
check("and the box is gone", boxes() == 0, boxes())
sh('rm -f /tmp/wmtest/ran')
key('meta_l', 'r'); nap(3); typ('touch /tmp/wmtest/ran'); key('esc'); nap(1.5)
check("Escape closes it", boxes() == 0, boxes())
check("without running anything", sh('ls /tmp/wmtest/ran 2>/dev/null').strip() == '', sh('ls /tmp/wmtest'))
# a pretend file manager stands in for the real one
sh("printf '#!/bin/sh\\necho \"$1\" > /tmp/wmtest/opened\\n' > /tmp/wmtest/pretend-fm && chmod 755 /tmp/wmtest/pretend-fm")
sh("mkdir -p ~/.local/share/applications && printf '[Desktop Entry]\\nType=Application\\nName=Pretend files\\nExec=/tmp/wmtest/pretend-fm %%f\\n' > ~/.local/share/applications/pretend-files.desktop")
before = sh('xdg-mime query default inode/directory').strip()
sh('xdg-mime default pretend-files.desktop inode/directory')
try:
    key('meta_l', 'e'); nap(3)
    check("Super+E opens the home folder", sh('cat /tmp/wmtest/opened 2>/dev/null').strip() == sh('echo $HOME').strip(), sh('cat /tmp/wmtest/opened 2>/dev/null'))
finally:
    if before: sh(f'xdg-mime default {before} inode/directory')
    else: sh('sed -i "/^inode\\/directory=/d" ~/.config/mimeapps.list')
    sh('rm -f ~/.local/share/applications/pretend-files.desktop')
