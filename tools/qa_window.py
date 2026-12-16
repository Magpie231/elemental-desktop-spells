#!/usr/bin/env python3
"""Stand-in desktop furniture for the nested composite capture.

  qa_window.py backdrop            a split light (#D8D8D8) / dark (#181818) surface
  qa_window.py backdrop grid       the same with thin grid lines every 1/48 of its
                                   width and a stronger ruler line every fifth
                                   (what the water spell bends)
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


def grid():
    """Both halves in one surface, with one-pixel grid lines on whole pixels."""
    area = Gtk.DrawingArea(hexpand=True, vexpand=True)

    def draw(_area, cr, w, h):
        cr.set_antialias(0)  # cairo.ANTIALIAS_NONE
        half = w // 2
        step = max(w // 48, 8)
        for x0, x1, ground, line, ruler in ((0, half, 0xD8, 0xA0, 0x80), (half, w, 0x18, 0x50, 0x78)):
            cr.set_source_rgb(ground / 255, ground / 255, ground / 255)
            cr.rectangle(x0, 0, x1 - x0, h)
            cr.fill()
            for horizontal, limit in ((False, w), (True, h)):
                for n, p in enumerate(range(0, limit, step)):
                    v = (ruler if n % 5 == 0 else line) / 255
                    cr.set_source_rgb(v, v, v)
                    if horizontal:
                        cr.rectangle(x0, p, x1 - x0, 1)
                    elif x0 <= p < x1:
                        cr.rectangle(p, 0, 1, h)
                    else:
                        continue
                    cr.fill()

    area.set_draw_func(draw)
    return area


def activate(app):
    win = Gtk.ApplicationWindow(application=app)
    if role == "backdrop":
        win.set_decorated(False)
        win.set_title("QA backdrop")
        if sys.argv[2:3] == ["grid"]:
            win.set_child(grid())
        else:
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
