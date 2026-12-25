# session: start-zshell.sh
# env: ZOHARA_ANIMATION_MS=8000
# A minimised window fades out on its way to its taskbar button, a restored one fades in on its way back, and the start
# menu fades in. Slowed down so each can be caught halfway.
# The switch in the settings file turns it all off.
def channel(name, x, y):
    return int(pixel(name, x, y)[:2], 16)
def between(a, mid, b):
    lo, hi = sorted((a, b))
    return lo + 12 < mid < hi - 12
ctl = lambda c: sh(f'echo "{c}" > /tmp/wmtest/ctl')
# inside window TWO and outside ONE
AT = (660, 440)
# on the way between TWO and its button, below ONE
WAY = [(250, y) for y in range(450, 700, 10)]
faint = lambda name: [v for v in (channel(name, *p) for p in WAY) if between(gone, v, solid)]

nap(10); vm.move(1000, 200); shot('440-rest')
solid = channel('440-rest', *AT)
key('meta_l', 'm'); shot('441-leaving')
nap(9); shot('442-gone')
gone = channel('442-gone', *AT)
check("the window was there and is gone", solid > 200 and gone < 60, (solid, gone))
check("a minimised window fades out", len(faint('441-leaving')) > 3 and not faint('442-gone'), (solid, faint('441-leaving'), gone))
key('alt', 'tab'); shot('443-arriving')
nap(9); shot('444-back')
check("a restored window fades in", len(faint('443-arriving')) > 3 and channel('444-back', *AT) == solid, (gone, faint('443-arriving'), channel('444-back', *AT)))

# the start menu, on empty ground
key('meta_l', 'm'); key('meta_l', 'm'); nap(9); shot('445-desk')
ctl('open'); nap(1.2); shot('446-menu-arriving')
MENU = (43, 712)
early = pixel('446-menu-arriving', 200, 330)
nap(9); shot('447-menu')
check("the start menu fades in", early != pixel('447-menu', 200, 330) and pixel('447-menu', 200, 330) != pixel('445-desk', 200, 330), (pixel('445-desk', 200, 330), early, pixel('447-menu', 200, 330)))
ctl('close'); nap(1)

conf = '/home/tester/.config/zohara/compositor.toml'
sh(f'mkdir -p /home/tester/.config/zohara; printf "[appearance]\\nanimations = false\\n" > {conf}'); nap(3)
key('alt', 'tab'); shot('448-off')
check("with animations off a window is there at once", channel('448-off', *AT) == solid, (channel('448-off', *AT), solid))
key('meta_l', 'm'); shot('449-off-gone')
check("and gone at once", channel('449-off-gone', *AT) < 60, channel('449-off-gone', *AT))
sh(f'rm -f {conf}')
