"""Open one of today's windows on a scratch data directory, for its UI Automation tree.

usage: today_ui.py <scratch data dir> settings|wizard|history [pane index] [seconds]

Every path today's app keeps is pointed at the scratch directory before any
window code is imported, so the installed app's data is neither read nor
written. The window opens without being activated and closes by itself.
"""

from __future__ import annotations

import sys
from pathlib import Path

from cadent import config

SCRATCH = Path(sys.argv[1])
if "cadent-bench-scratch" not in str(SCRATCH):
    raise SystemExit("not a scratch data directory")
for name, leaf in (
    ("DATA_DIR", ""),
    ("CONFIG_PATH", "config.json"),
    ("VOCAB_PATH", "vocabulary.json"),
    ("SNIPPETS_PATH", "snippets.json"),
    ("DB_PATH", "history.db"),
    ("MODELS_DIR", "models"),
    ("CUDA_DIR", "cuda"),
):
    setattr(config, name, SCRATCH / leaf if leaf else SCRATCH)

from PySide6.QtCore import Qt, QTimer  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

from cadent.config_store import ConfigStore  # noqa: E402
from cadent.history import History  # noqa: E402
from cadent.history_ui import HistoryWindow  # noqa: E402
from cadent.settings_ui import SettingsWindow  # noqa: E402
from cadent.theme.tokens import tokens  # noqa: E402
from cadent.wizard import SetupWizard  # noqa: E402


PANES = ("general", "hotkeys", "speech", "vocabulary", "overrides", "history")


def main() -> int:
    kind = sys.argv[2]
    index = int(sys.argv[3]) if len(sys.argv) > 3 else 0
    seconds = float(sys.argv[4]) if len(sys.argv) > 4 else 6.0
    app = QApplication([])
    store = ConfigStore(config.CONFIG_PATH)
    history = History(config.DB_PATH)
    if kind == "settings":
        window = SettingsWindow(store, tokens=tokens("dark"), devices=[], history=history)
        window.show_pane(PANES[index])
    elif kind == "wizard":
        window = SetupWizard(store, devices=[], tokens=tokens("dark"))
        for _ in range(index):
            window.state.model_downloaded = True
            window.advance()
    else:
        window = HistoryWindow(history)
    window.setAttribute(Qt.WidgetAttribute.WA_ShowWithoutActivating)
    window.move(60, 60)
    window.show()
    QTimer.singleShot(int(seconds * 1000), app.quit)
    return app.exec()


if __name__ == "__main__":
    sys.exit(main())
