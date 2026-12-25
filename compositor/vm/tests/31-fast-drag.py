# session: start3.sh
# A window held by its title bar and moved about fast. Snapshots taken meanwhile must show it whole: the same left and
# right edge on every row (a torn picture shows two places at once). Says too how far it trails the pointer.
# A virtual machine cannot show tearing made by a real graphics card and screen: that needs a real computer.
import os, re, time
preset = '~/.config/zohara/desktop.toml'
EDGE = bytes((0x46, 0x4A, 0x68))
def ppm(path):
    data = open(path, 'rb').read()
    m = re.match(rb'P6\s+(\d+)\s+(\d+)\s+(\d+)\s', data)
    return int(m.group(1)), int(m.group(2)), data[m.end():]
def edges(row):
    first = last = -1
    at = row.find(EDGE)
    while at != -1:
        if at % 3 == 0:
            first = at // 3 if first == -1 else first; last = at // 3
        at = row.find(EDGE, at + 1)
    return first, last
def look(path):
    """(top, bottom, set of left edges, set of right edges) of the framed window in one snapshot."""
    w, h, px = ppm(path)
    rows = {y: edges(px[y * w * 3:(y + 1) * w * 3]) for y in range(h)}
    found = [y for y, (a, b) in rows.items() if a != -1 and b - a > 100]
    if not found: return None
    inner = [rows[y] for y in range(found[0], found[-1] + 1)]
    return found[0], found[-1], {a for a, _ in inner}, {b for _, b in inner}, len(found) == found[-1] - found[0] + 1
try:
    key('meta_l', 'm'); key('meta_l', 'm')
    sh(f"mkdir -p ~/.config/zohara; printf '[ui.border]\\nwidth = 8\\n' > {preset}")
    # every row's edge is compared, so the corners are kept square here, and the bar of layouts that a drag near the top
    # brings (in the frame's own colour) is off
    sh("printf '[appearance]\\ncorner_radius = 0\\n[windows]\\nsnap_layouts = false\\n' > ~/.config/zohara/compositor.toml")
    sh(ENV + " setsid foot --title=FAST --window-size-pixels=400x250 -- sleep 300 > foot.log 2>&1 < /dev/null &"); nap(5)
    vm.move(1275, 795); nap(1); first = f'{SHOTS}/310-still.ppm'; vm.qmp('screendump', {'filename': first})
    still = look(first)
    check("the window stands whole before it is moved", still is not None and len(still[2]) == 1 and len(still[3]) == 1, still)
    top, bottom, (left,), (right,) = still[0], still[1], tuple(still[2]), tuple(still[3])
    wide = right - left
    # take hold of the title bar 60 points in from the left edge
    gx, gy = left + 60, top + 8 + 16
    vm.move(gx, gy); nap(0.3); button(True); nap(0.2)
    shots, moves, began = [], [], time.time()
    def wave(i, low, high, step):
        span = high - low; k = (i * step) % (2 * span); return low + (k if k <= span else 2 * span - k)
    for i in range(360):
        x, y = wave(i, 80, 1280 - wide - 40, 47), wave(i, 60, 800 - (bottom - top) - 20, 23)
        vm.move(x, y); moves.append((time.time(), x, y)); time.sleep(0.004)
        if i % 4 == 3:
            path = f'{SHOTS}/311-{len(shots):03d}.ppm'; vm.qmp('screendump', {'filename': path}); shots.append((path, x, y))
    took = time.time() - began
    button(False); nap(1)
    seen = [(look(p), x, y) for p, x, y in shots]
    whole = [s for s, _, _ in seen if s and len(s[2]) == 1 and len(s[3]) == 1 and s[4] and next(iter(s[3])) - next(iter(s[2])) == wide]
    broken = [(shots[i][0], s) for i, (s, _, _) in enumerate(seen) if s is None or s not in whole]
    check("every snapshot taken while moving shows the window whole", len(broken) == 0, (len(broken), [(os.path.basename(p), s and (s[0], s[1], sorted(s[2])[:4], sorted(s[3])[:4])) for p, s in broken[:5]]))
    speed = sum(abs(b[1] - a[1]) + abs(b[2] - a[2]) for a, b in zip(moves, moves[1:])) / took
    trail = sorted(abs(next(iter(s[2])) - (x - 60)) for s, x, _ in seen if s and len(s[2]) == 1)
    places = len({(next(iter(s[2])), s[0]) for s, _, _ in seen if s and len(s[2]) == 1})
    print(f'INFO {len(moves)} pointer moves in {took:.1f} s, about {speed:.0f} points a second; {len(shots)} snapshots, {places} different places seen')
    if trail: print(f'INFO behind the pointer sideways in those snapshots: middle {trail[len(trail) // 2]} points, 9 in 10 within {trail[len(trail) * 9 // 10]}, most {trail[-1]}')
    vm.move(1275, 795); nap(1); end = f'{SHOTS}/312-after.ppm'; vm.qmp('screendump', {'filename': end}); after = look(end)
    check("it comes to rest whole, where it was let go", after is not None and len(after[2]) == 1 and abs(next(iter(after[2])) - (moves[-1][1] - 60)) <= 2, (after, moves[-1][1:]))
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic\\|could not show\\|screen error\\|drawing failed' | tail -4")
    check("the compositor reports no screen error or panic", errs.strip() == '', errs)
finally:
    sh(f'rm -f {preset} ~/.config/zohara/compositor.toml; pkill -x foot')
    for f in os.listdir(SHOTS):
        if f.startswith('311-') and f.endswith('.ppm'): os.rename(f'{SHOTS}/{f}', f'{SHOTS}/last-{f}')
