"""The X clipboard of the display it is run on: read it, or own it with text or with a picture.

    python xclip.py show
    python xclip.py text WORDS      stays until killed, owning the clipboard with WORDS
    python xclip.py picture         stays until killed, owning the clipboard with a picture and no text

An X selection belongs to a live client, so the two that set it do not return.
"""

import sys

from PySide6.QtGui import QColor, QGuiApplication, QImage

app = QGuiApplication(sys.argv[:1])
clipboard = app.clipboard()
if sys.argv[1] == "show":
    data = clipboard.mimeData()
    print("formats:", ", ".join(sorted(data.formats())) or "none")
    print("text:", repr(clipboard.text()))
    sys.exit(0)
if sys.argv[1] == "text":
    clipboard.setText(sys.argv[2])
else:
    picture = QImage(8, 8, QImage.Format.Format_RGB32)
    picture.fill(QColor("purple"))
    clipboard.setImage(picture)
sys.exit(app.exec())
