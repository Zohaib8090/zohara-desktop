# session: start-zshell.sh
# env: ZOHARA_ANIMATION_MS=8000
# Maximising and restoring: the old picture stretches to the new place as it fades. Slowed down to catch it halfway.
def differs(a, b):
    points = [(1100, 600), (1000, 300)] + [(600, y) for y in range(60, 640, 6)]
    return [p for p in points if pixel(a, *p) != pixel(b, *p)]

nap(10); vm.move(1000, 200); shot('570-rest')
key('meta_l', 'up'); shot('571-growing'); nap(10); shot('572-big')
check("the window is maximised", differs('570-rest', '572-big'), differs('570-rest', '572-big'))
check("on the way it is neither the old picture nor the new", differs('571-growing', '570-rest') and differs('571-growing', '572-big'), (differs('571-growing', '570-rest'), differs('571-growing', '572-big')))
key('meta_l', 'up'); shot('573-shrinking'); nap(10); shot('574-back')
check("and it comes back", not differs('574-back', '570-rest'), differs('574-back', '570-rest'))
check("shrinking passes through the middle too", differs('573-shrinking', '572-big') and differs('573-shrinking', '574-back'), (differs('573-shrinking', '572-big'), differs('573-shrinking', '574-back')))
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("no panics", not errs.strip(), errs)
