# session: start3.sh
# The settings file: scale, keyboard layout, shortcuts, programs; changes apply without a restart; mistakes are refused.
cfg = '~/.config/zohara/compositor.toml'
def settings(text):
    sh(f'mkdir -p ~/.config/zohara && cat > {cfg}', text.encode()); nap(2.5)
journal = lambda: sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager')
sh(f'rm -f {cfg} /tmp/wmtest/ran')
try:
    click(392, 220); typ('y'); check("US layout without a file", last('two', 'text').endswith('y'), last('two', 'text'))
    settings('[keyboard]\nlayout = "de"\n')
    typ('y'); check("a changed layout applies at once", last('two', 'text').endswith('z'), last('two', 'text'))
    settings('[keyboard]\nlayout = "de"\n\n[programs]\nterminal = "echo ran >> /tmp/wmtest/ran"\n\n[shortcuts]\nterminal = "Super+T"\n')
    key('meta_l', 't'); nap(); check("a chosen shortcut runs the chosen program", 'ran' in sh('cat /tmp/wmtest/ran'), sh('cat /tmp/wmtest/ran'))
    sh('rm -f /tmp/wmtest/ran'); key('meta_l', 'ret'); nap(); check("and the usual key of that action is gone", sh('cat /tmp/wmtest/ran 2>/dev/null') == '')
    settings('[display]\nscale = 9\n')
    check("a file with a mistake is refused with a reason", 'settings not used' in journal() and 'scale' in journal(), journal()[-400:])
    key('meta_l', 't'); nap(); check("and the settings in use stay", 'ran' in sh('cat /tmp/wmtest/ran'), journal()[-300:])
    shot('102-scale1')
    settings('[display]\nscale = 2\n'); nap(2); shot('103-scale2')
    # at twice the size the window's header covers a point that was empty ground before
    check("a larger scale makes everything bigger", pixel('102-scale1', 1000, 280) == '1A1C24' and pixel('103-scale2', 1000, 280) != '1A1C24', (pixel('102-scale1', 1000, 280), pixel('103-scale2', 1000, 280)))
    key('meta_l', 'up'); nap(); s = state('two'); check("a maximised window fills the screen at that scale", s.get('max') and (s['w'], s['h']) == (640, 400), s)
    settings('[display]\nscale = 1\n'); nap(2); s = state('two'); check("and follows when the scale changes back", s.get('max') and (s['w'], s['h']) == (1280, 800), s)
    sh(f'rm -f {cfg}'); nap(2.5); key('meta_l', 'down'); typ('y'); check("without the file the usual settings return", last('two', 'text').endswith('y'), last('two', 'text'))
    errs = sh("sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | grep -i 'panic' | tail -3"); check("no panic", errs.strip() == '', errs)
finally:
    sh(f'rm -f {cfg}')
