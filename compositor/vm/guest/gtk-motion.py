#!/usr/bin/env python3
# test only: prints what a GTK4 program started now sees of `gtk-enable-animations`
import gi
gi.require_version("Gtk", "4.0")
from gi.repository import Gtk
Gtk.init()
print(Gtk.Settings.get_default().get_property("gtk-enable-animations"))
