# A window that rings its system bell (GTK's surface beep, which uses xdg-system-bell-v1) `count` times, `gap` ms apart,
# then closes. Used by test 101. Arguments: count (default 1), gap in ms (default 100), title (default BELL).
import sys
import gi
gi.require_version('Gtk', '4.0')
from gi.repository import Gtk, GLib

count = int(sys.argv[1]) if len(sys.argv) > 1 else 1
gap = int(sys.argv[2]) if len(sys.argv) > 2 else 100
title = sys.argv[3] if len(sys.argv) > 3 else 'BELL'
app = Gtk.Application(application_id='zohara.test.bell', flags=0)
rung = [0]

def on_activate(app):
    win = Gtk.ApplicationWindow(application=app, title=title)
    win.set_default_size(300, 200)
    win.present()

    def ring():
        if rung[0] >= count:
            app.quit()
            return False
        surface = win.get_surface()
        if surface is not None:
            surface.beep()
        rung[0] += 1
        return True

    GLib.timeout_add(gap, ring)

app.connect('activate', on_activate)
app.run([])
