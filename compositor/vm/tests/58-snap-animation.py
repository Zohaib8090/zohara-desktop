# session: start-zshell.sh
# env: ZOHARA_ANIMATION_MS=8000
# Snapping and unsnapping: the old picture stretches to the new place as it fades. Slowed down to catch it halfway.
def differs(a, b):
    points = [(100, 300), (300, 600), (600, 300)] + [(200, y) for y in range(60, 640, 6)]
    return [p for p in points if pixel(a, *p) != pixel(b, *p)]

nap(10); vm.move(1000, 200); shot('580-rest')
key('meta_l', 'left'); shot('581-snapping'); nap(10); shot('582-snapped')
check("the window is snapped to the left half", differs('580-rest', '582-snapped'), differs('580-rest', '582-snapped'))
check("on the way it is neither the old picture nor the new", differs('581-snapping', '580-rest') and differs('581-snapping', '582-snapped'), (differs('581-snapping', '580-rest'), differs('581-snapping', '582-snapped')))
check("the window is not in its new place already while it is on the way", pixel('581-snapping', 300, 740) == pixel('581-snapping', 1000, 740) != pixel('582-snapped', 300, 740), (pixel('581-snapping', 300, 740), pixel('582-snapped', 300, 740)))
# down once makes a quarter of it, down again lets it go
key('meta_l', 'down'); nap(10); shot('582-snapped'); key('meta_l', 'down'); shot('583-unsnapping'); nap(10); shot('584-back')
check("and it comes back", not differs('584-back', '580-rest'), differs('584-back', '580-rest'))
check("unsnapping passes through the middle too", differs('583-unsnapping', '582-snapped') and differs('583-unsnapping', '584-back'), (differs('583-unsnapping', '582-snapped'), differs('583-unsnapping', '584-back')))
errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3")
check("no panics", not errs.strip(), errs)
