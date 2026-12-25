# session: start-zshell.sh
# The window that chooses the wallpaper: it opens once, and its placement list changes the screen at once.
# NOT RUN YET (written without a virtual machine at hand). Look at 152-window.png too.
cfg = '/home/tester/.config/zohara/compositor.toml'
kept = '~/.local/state/zohara/wallpaper.toml'
now = lambda: [l.split('\t') for l in sh(ENV + ' cat $XDG_RUNTIME_DIR/zohara-wallpaper-$WAYLAND_DISPLAY').splitlines()]
count = lambda: sh('pgrep -fc "[z]ohara-shell --wallpaper"').strip()
start = lambda: (sh(ENV + ' setsid zohara-shell --wallpaper > /dev/null 2>&1 < /dev/null &'), nap(4))
sh(f"mkdir -p /home/tester/.config/zohara; printf '[appearance]\\nwallpaper = \"/tmp/wmtest/wall/four colours.png\"\\n' > {cfg}"); nap(3.5)
try:
    start(); shot('152-window'); check("it opens", count() == '1', count())
    start(); check("a second start shows the same one", count() == '1', count())
    # from Choose... to the placement list, which opens with the space bar
    key('tab'); key('spc'); key('down'); key('ret'); nap(3); shot('152-fit')
    check("a placement chosen there is used at once", now() and now()[0][1] == 'fit', now())
    check("and kept", 'fit' in sh(f'cat {kept}'), sh(f'cat {kept}'))
finally:
    sh(f'pkill -f "[z]ohara-shell --wallpaper"; rm -f {cfg} {kept}')
