"""A window that logs what lands in it: text changes, clipboard changes and
whether it has focus, as JSON lines. The target the end-to-end scripts insert into.

    python text_target.py <log.jsonl> [<text to put on the clipboard first>]
"""

import json
import sys
import time

from PySide6.QtCore import QTimer
from PySide6.QtGui import QGuiApplication
from PySide6.QtWidgets import QApplication, QPlainTextEdit


def main():
    def log(kind, **fields):
        with open(sys.argv[1], "a") as out:
            out.write(json.dumps({"t": round(time.time(), 3), "kind": kind, **fields}) + "\n")

    app = QApplication(sys.argv[:1])
    app.setDesktopFileName("cadent-test-target")
    edit = QPlainTextEdit()
    edit.setWindowTitle("cadent test target")
    edit.resize(600, 300)
    edit.textChanged.connect(lambda: log("text", text=edit.toPlainText()))
    clipboard = QGuiApplication.clipboard()
    clipboard.dataChanged.connect(lambda: log("clipboard", text=clipboard.text()))
    if len(sys.argv) > 2:
        QTimer.singleShot(500, lambda: clipboard.setText(sys.argv[2]))
    edit.show()
    edit.activateWindow()
    edit.setFocus()
    QTimer.singleShot(300, lambda: log("shown", active=edit.isActiveWindow(),
                                       platform=app.platformName()))
    focus = QTimer()
    focus.timeout.connect(lambda: log("focus", active=edit.isActiveWindow()))
    focus.start(5000)
    sys.exit(app.exec())


if __name__ == "__main__":
    main()
