"""Saves a picture of the X display it is run on, or of one rectangle of it.

    python screenshot.py <out.png> [<x> <y> <width> <height>]
"""

import sys

from PySide6.QtGui import QGuiApplication

app = QGuiApplication(sys.argv[:1])
screen = app.primaryScreen()
x, y, w, h = (int(v) for v in sys.argv[2:6]) if len(sys.argv) > 5 else (0, 0, -1, -1)
screen.grabWindow(0, x, y, w, h).save(sys.argv[1])
