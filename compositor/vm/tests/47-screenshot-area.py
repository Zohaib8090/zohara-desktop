# session: start3.sh
# Super+Shift+S: a rectangle is dragged, with the pointer or a finger, and Enter takes only that part (a release leaves
# the area to be changed; test 126 covers the rest of the chooser).
import subprocess
def move(x, y):
    vm.move(x, y); nap(0.2)
def saved():
    return sh('ls ~/Pictures/Screenshots/ 2>/dev/null').strip()
def size_of(name):
    mine = fetch('cat ~/Pictures/Screenshots/*.png', name)
    return mine, subprocess.run(['magick', 'identify', '-format', '%wx%h', mine], capture_output=True, text=True).stdout
def pick(a, b):
    move(*a); button(True); nap(0.3); move((a[0] + b[0]) // 2, (a[1] + b[1]) // 2); move(*b)
sh('rm -rf ~/Pictures/Screenshots')
vm.move(1000, 700); nap(1); shot('470-rest')
key('meta_l', 'shift', 's'); nap(1); shot('471-shade')
check("the shortcut darkens the screen", pixel('471-shade', 1100, 700) != pixel('470-rest', 1100, 700), (pixel('470-rest', 1100, 700), pixel('471-shade', 1100, 700)))
pick((60, 40), (460, 340)); nap(1); shot('472-drag')
check("what is being chosen is not darkened, the rest is", pixel('472-drag', 250, 200) == pixel('470-rest', 250, 200) and pixel('472-drag', 1100, 700) == pixel('471-shade', 1100, 700), (pixel('472-drag', 250, 200), pixel('470-rest', 250, 200)))
button(False); nap(0.5); key('ret'); nap(3); shot('473-done')
check("the shade goes", pixel('473-done', 1100, 700) == pixel('470-rest', 1100, 700), pixel('473-done', 1100, 700))
check("a picture is saved", saved().endswith('.png'), (saved(), sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | tail -5')))
mine, size = size_of('474-part.png')
check("of just that size", size == '400x300', size)
crop = f'{SHOTS}/475-crop.png'
subprocess.run(['magick', f'{SHOTS}/470-rest.png', '-crop', '400x300+60+40', '+repage', crop])
r = subprocess.run(['magick', 'compare', '-metric', 'AE', '-fuzz', '4%', mine, crop, 'null:'], capture_output=True, text=True)
different = float((r.stderr.split() or ['1e9'])[0])
check("and showing that part, without the shade", different < 1500, different)
clip = sh(ENV + " timeout 5 wl-paste -t image/png | cmp - ~/Pictures/Screenshots/*.png && echo same").strip()
check("and it is on the clipboard", clip == 'same', clip)
sh('rm -rf ~/Pictures/Screenshots')
key('meta_l', 'shift', 's'); nap(0.5); pick((100, 100), (300, 300)); key('esc'); nap(0.5); button(False); nap(0.3); key('esc'); nap(2); shot('476-escape')
check("Escape gives up: no shade, no picture", pixel('476-escape', 1100, 700) == pixel('470-rest', 1100, 700) and saved() == '', saved())
key('meta_l', 'shift', 's'); nap(0.5); move(500, 500); button(True); button(False); nap(0.3); key('esc'); nap(2); shot('477-click')
check("a click without dragging takes nothing", pixel('477-click', 1100, 700) == pixel('470-rest', 1100, 700) and saved() == '', saved())
key('meta_l', 'shift', 's'); nap(0.5); finger('drag 700 500 500 300 15'); nap(0.5); key('ret'); nap(3)
mine, size = size_of('478-finger.png')
# the touch screen's own steps are not whole points
check("a finger chooses too, dragging up and left", all(199 <= int(n) <= 201 for n in size.split('x')), (size, saved()))
click(392, 250); typ('z'); nap(0.5)
check("and the programs get the keys again", 'z' in last('two', 'text'), last('two', 'text'))
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic\\|could not take' | tail -5"); check("no errors", errs.strip() == '', errs)
