# session: start3.sh
# Copy and paste, middle-click paste, drag and drop, pointer shapes, programs asking to come forward.
# windows: ONE at (80,60), TWO at (112,92); TWO is moved to the right so both entries are reachable
drag(470, 115, 890, 115); shot('91-side')
click(300, 187); typ('hello'); check("typing", last('one', 'text').endswith('hello'), last('one', 'text'))
key('ctrl', 'a'); key('ctrl', 'c'); click(820, 220); key('ctrl', 'v')
check("copy in one program, paste in another", last('two', 'text').endswith('hello'), (last('one', 'text'), last('two', 'text')))
got = sh(ENV + " timeout 5 wl-paste -n")
check("a clipboard tool reads what was copied (data control)", got == 'hello', repr(got))
sh(ENV + " timeout 5 wl-copy from-tool >/dev/null 2>&1 &"); nap(1.5); key('ctrl', 'a'); key('ctrl', 'v')
check("a clipboard tool can set it", last('two', 'text').endswith('from-tool'), last('two', 'text'))
# the pointer takes the shape the program asks for
vm.move(900, 600); nap(); shot('92-arrow'); vm.move(820, 220); nap(); shot('93-ibeam')
crop = lambda n, x, y: subprocess.run(['magick', f'{SHOTS}/{n}.png', '-crop', f'32x32+{x-16}+{y-16}', '+repage', f'{SHOTS}/{n}-c.png'])
crop('92-arrow', 900, 600); crop('93-ibeam', 820, 220)
black = lambda n: int(subprocess.run(['magick', f'{SHOTS}/{n}-c.png', '-threshold', '25%', '-format', '%[fx:int((1-mean)*w*h)]', 'info:'], capture_output=True, text=True).stdout or 0)
check("a text box changes the pointer", black('93-ibeam') > 5 and abs(black('93-ibeam') - black('92-arrow')) > 0 or black('93-ibeam') != black('92-arrow'), (black('92-arrow'), black('93-ibeam')))
# drag the selected text from ONE into TWO
click(820, 220); key('ctrl', 'a'); key('backspace')
click(300, 187); key('ctrl', 'a'); typ('dragme'); key('ctrl', 'a'); shot('94-selected')
drag(125, 187, 760, 220, 25); shot('95-dropped')
check("drag and drop between programs", 'dragme' in last('two', 'text'), (last('one', 'text'), last('two', 'text')))
click(820, 220); typ('z'); check("the pointer works normally after a drag", 'z' in last('two', 'text'), last('two', 'text'))
finger('tap 300 187'); typ('y'); check("and so does touch", 'y' in last('one', 'text'), last('one', 'text'))
# foot says which protocols it misses
sh(ENV + " (timeout 6 foot -- true) > foot.log 2>&1"); warns = sh("grep -i 'does not implement\\|not implemented' /tmp/wmtest/foot.log")
check("the terminal misses no everyday protocol", all(w not in warns for w in ('primary selection', 'XDG activation', 'fractional scaling', 'server-side cursors')), warns)
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i panic | tail -3"); check("no panic", errs.strip() == '', errs)
