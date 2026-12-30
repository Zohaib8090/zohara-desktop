# session: start-compositor-shell.sh
# shell: compositor
# The Start menu's addresses: a word of one's own (`[launcher] links`) stands first and Enter asks for its address; a
# search that finds nothing offers the web; `web_search = "off"` offers nothing. The test session only records what is
# asked for, in the event log. Looked at in the screenshots `208-link`, `208-web` and `208-off`.
CONF = '/tmp/wmtest/conf/desktop.toml'
asked = lambda: [w for w in sh('cat /tmp/wmtest/events.log').split() if w.startswith('url:')]
def search(text, name):
    key('meta_l'); nap(2); typ(text); nap(1.5); shot(name); key('ret'); nap(1.5)
try:
    import os
    from drive import HERE
    vm.move(400, 300); nap(1)
    base = open(os.path.join(HERE, 'guest', 'session.toml')).read()
    link = '[launcher]\nlinks = ["yt=https://example.org/s?q={q}"]'
    sh(f'mkdir -p /tmp/wmtest/conf; cat > {CONF}', base.replace('[launcher]', link).encode()); nap(7)
    search('yt two cats', '208-link')
    check("the own word asks for its address", asked() == ['url:https://example.org/s?q=two+cats'], repr(asked()))
    search('qzxv plm', '208-web')
    check("nothing found: the web is searched", asked()[1:] == ['url:https://duckduckgo.com/?q=qzxv+plm'], repr(asked()))
    sh(f'cat > {CONF}', base.replace('[launcher]', '[launcher]\nweb_search = "off"').encode()); nap(7)
    search('qzxv plm', '208-off')
    check("switched off, nothing is asked for", len(asked()) == 2, repr(asked()))
    errs = sh("grep -i -E 'panic|CRITICAL' /tmp/wmtest/shell.log")
    check("no panic or error in the shell", errs.strip() == '', errs)
finally:
    key('esc'); sh(f'rm -f {CONF}')
