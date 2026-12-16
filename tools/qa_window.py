#!/usr/bin/env python3
"""Stand-in desktop furniture for the nested composite capture.

  qa_window.py backdrop            a split light (#D8D8D8) / dark (#181818) surface
  qa_window.py neighbor LOGFILE    an ordinary window that logs every click it receives

Placement, size and window type come from KWin rules written by
capture_composite.sh; these programs only provide the surfaces.
"""

import json
import sys
import time

import gi

gi.require_version("Gtk", "4.0")
from gi.repository import Gtk  # noqa: E402

role = sys.argv[1]
app = Gtk.Application(application_id="org.elementalspells.Qa" + role.capitalize())


def solid(colour):
    area = Gtk.DrawingArea(hexpand=True, vexpand=True)
    r, g, b = (int(colour[i:i + 2], 16) / 255 for i in (1, 3, 5))

    def draw(_area, cr, _w, _h):
        cr.set_source_rgb(r, g, b)
        cr.paint()

    area.set_draw_func(draw)
    return area


def activate(app):
    win = Gtk.ApplicationWindow(application=app)
    if role == "backdrop":
        win.set_decorated(False)
        win.set_title("QA backdrop")
        box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, homogeneous=True)
        box.append(solid("#D8D8D8"))
        box.append(solid("#181818"))
        win.set_child(box)
        win.set_default_size(1920, 1080)
    else:
        win.set_title("Neighbour window")
        area = solid("#5A6672")
        click = Gtk.GestureClick()

        def pressed(_gesture, n_press, x, y):
            with open(sys.argv[2], "a") as log:
                log.write(json.dumps({"monotonic_ns": time.monotonic_ns(), "n_press": n_press, "surface_xy": [round(x, 1), round(y, 1)]}) + "\n")

        click.connect("pressed", pressed)
        area.add_controller(click)
        win.set_child(area)
        win.set_default_size(460, 680)
    win.present()


app.connect("activate", activate)
app.run([])
