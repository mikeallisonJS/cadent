"""Scratch data for the three windows: a config, a vocabulary, snippets and a few dictations.

    python ui_data.py DATA_DIR
"""

import json
import sqlite3
import sys
import time
from pathlib import Path

data = Path(sys.argv[1])
data.mkdir(parents=True, exist_ok=True)
(data / "config.json").write_text(json.dumps({
    "hotkey": "<ctrl>+<cmd>",
    "setup_complete": True,
    "history_enabled": True,
    "app_overrides": [
        {"process": "org.kde.konsole", "strategy": "clipboard", "paste_chord": "ctrl+shift+v",
         "chunk_size": 0, "chunk_delay_ms": 0, "settle_delay_ms": 150, "restore_clipboard": True,
         "learned": False},
        {"process": "org.mozilla.firefox", "strategy": "clipboard", "paste_chord": "",
         "chunk_size": 0, "chunk_delay_ms": 0, "settle_delay_ms": 150, "restore_clipboard": True,
         "learned": True},
    ],
}, indent=2) + "\n")
(data / "vocabulary.json").write_text(json.dumps({"terms": [
    {"term": "Cadent", "soundsLike": ["cadence", "kay dent"]},
    {"term": "KWin", "soundsLike": ["k win"]},
    {"term": "Wayland"},
]}, indent=2) + "\n")
(data / "snippets.json").write_text(json.dumps({
    "my address": "221B Baker Street, London",
    "sign off": "Best,\nMike",
}, indent=2) + "\n")
history = sqlite3.connect(data / "history.db")
history.executescript("""
CREATE TABLE IF NOT EXISTS dictations (
    id INTEGER PRIMARY KEY AUTOINCREMENT, ts REAL NOT NULL, raw_text TEXT NOT NULL,
    cleaned_text TEXT, duration_s REAL, app_name TEXT, mode TEXT, outcome TEXT);
CREATE INDEX IF NOT EXISTS idx_dictations_ts ON dictations(ts);
DELETE FROM dictations;
""")
start = time.mktime((2026, 12, 30, 9, 5, 0, 0, 0, -1))
rows = [
    ("Can you pick up milk and eggs on the way home tonight?", None, 3.5, "org.kde.kate", "raw", "inserted"),
    ("so um the meeting is moved to thursday at ten", "The meeting is moved to Thursday at ten.", 4.2,
     "org.mozilla.firefox", "cleaned", "inserted"),
    ("Remember to check the Wayland session on the laptop.", None, 3.1, "org.kde.konsole", "raw", "inserted"),
    ("This one could not be typed anywhere.", None, 2.4, "unknown", "raw", "failed"),
]
for index, row in enumerate(rows):
    history.execute(
        "INSERT INTO dictations (ts, raw_text, cleaned_text, duration_s, app_name, mode, outcome) "
        "VALUES (?, ?, ?, ?, ?, ?, ?)", (start + index * 3600, *row))
history.commit()
