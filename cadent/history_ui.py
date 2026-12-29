"""History window: search past dictations, copy raw or cleaned text.

M3 ticket 43: per-entry raw/cleaned copy, a detail view for long dictations
(double-click), single-entry delete, and delete-all. Same basic shape as M1.
"""

from __future__ import annotations

import sqlite3
from datetime import datetime

from PySide6.QtCore import Qt
from PySide6.QtWidgets import (
    QApplication,
    QDialog,
    QHBoxLayout,
    QLineEdit,
    QMessageBox,
    QPlainTextEdit,
    QPushButton,
    QTableWidget,
    QTableWidgetItem,
    QVBoxLayout,
    QWidget,
)

from . import a11y, settings
from .history import History
from .settings_ui.widgets import label, plain_table
from .theme.tokens import BASE

_MARGIN = int(BASE["sp_5"])
_GAP = int(BASE["sp_3"])
_TIGHT = int(BASE["sp_2"])
EMPTY_HISTORY = "No dictations yet."

_PREVIEW_CHARS = 120


def _preview(text: str) -> str:
    flat = " ".join(text.split())
    return flat[:_PREVIEW_CHARS] + "…" if len(flat) > _PREVIEW_CHARS else flat


class DetailDialog(QDialog):
    """Full raw and cleaned text of one dictation, each copyable."""

    def __init__(self, row: sqlite3.Row, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("Root")
        when = datetime.fromtimestamp(row["ts"]).strftime("%Y-%m-%d %H:%M")
        self.setWindowTitle(f"Cadent — Dictation {when}")
        self.resize(640, 460)
        layout = QVBoxLayout(self)
        layout.setContentsMargins(_MARGIN, _MARGIN, _MARGIN, _MARGIN)
        layout.setSpacing(_GAP)
        app = settings.app_display_name(row["app_name"] or "") or "?"
        meta = f"{when} · {app} · {row['mode'] or '?'} mode"
        layout.addWidget(label(meta, "RowDesc"))
        layout.addLayout(self._text_block("Raw transcript", row["raw_text"]), 1)
        if row["cleaned_text"]:
            layout.addLayout(
                self._text_block("Inserted text", row["cleaned_text"]), 1)

    def _text_block(self, title: str, text: str) -> QVBoxLayout:
        block = QVBoxLayout()
        block.setSpacing(_TIGHT)
        head = QHBoxLayout()
        heading = label(title, "RowTitle", wrap=False)
        head.addWidget(heading)
        head.addStretch()
        copy_btn = QPushButton("Copy")
        copy_btn.setAccessibleName(f"Copy {title.lower()}")
        copy_btn.clicked.connect(lambda: QApplication.clipboard().setText(text))
        head.addWidget(copy_btn)
        block.addLayout(head)
        view = QPlainTextEdit(text)
        view.setReadOnly(True)
        a11y.bind_label(heading, view)
        block.addWidget(view)
        return block


class HistoryWindow(QWidget):
    def __init__(self, history: History) -> None:
        super().__init__()
        self.history = history
        self._rows: list[sqlite3.Row] = []
        self.setObjectName("Root")
        self.setAttribute(Qt.WidgetAttribute.WA_StyledBackground)
        self.setWindowTitle("Cadent — History")
        self.resize(900, 560)

        self.search_box = QLineEdit(placeholderText="Search dictations…")
        self.search_box.setAccessibleName("Search dictations")
        self.search_box.textChanged.connect(self.refresh)
        self.copy_raw_btn = QPushButton("Copy raw")
        self.copy_raw_btn.clicked.connect(lambda: self._copy_selected("raw_text"))
        self.copy_cleaned_btn = QPushButton("Copy cleaned")
        self.copy_cleaned_btn.clicked.connect(lambda: self._copy_selected("cleaned_text"))
        self.delete_btn = QPushButton("Delete")
        self.delete_btn.setObjectName("Danger")
        self.delete_btn.clicked.connect(self._delete_selected)
        self.delete_all_btn = QPushButton("Delete all…")
        self.delete_all_btn.setObjectName("Danger")
        self.delete_all_btn.clicked.connect(self._delete_all)

        self.table = QTableWidget(0, 4)
        self.table.setAccessibleName("Dictations")
        self.table.setHorizontalHeaderLabels(["When", "App", "Mode", "Text"])
        plain_table(self.table, fitted=(0, 1, 2), stretched=3)
        self.table.setWordWrap(False)
        self.table.setEditTriggers(QTableWidget.EditTrigger.NoEditTriggers)
        self.table.setSelectionBehavior(QTableWidget.SelectionBehavior.SelectRows)
        self.table.itemSelectionChanged.connect(self._refresh_buttons)
        self.table.itemDoubleClicked.connect(self._show_detail)

        self.empty = label(EMPTY_HISTORY, "RowHint")

        top = QHBoxLayout()
        top.setSpacing(_TIGHT)
        top.addWidget(self.search_box, 1)
        top.addSpacing(_TIGHT)
        top.addWidget(self.copy_raw_btn)
        top.addWidget(self.copy_cleaned_btn)
        top.addSpacing(_GAP)
        top.addWidget(self.delete_btn)
        top.addWidget(self.delete_all_btn)
        layout = QVBoxLayout(self)
        layout.setContentsMargins(_MARGIN, _MARGIN, _MARGIN, _MARGIN)
        layout.setSpacing(_GAP)
        layout.addLayout(top)
        layout.addWidget(self.table, 1)
        layout.addWidget(self.empty)
        self.refresh()

    def refresh(self) -> None:
        self._rows = self.history.search(self.search_box.text())
        self.table.setRowCount(len(self._rows))
        for i, r in enumerate(self._rows):
            when = datetime.fromtimestamp(r["ts"]).strftime("%Y-%m-%d %H:%M")
            text = _preview(r["cleaned_text"] or r["raw_text"])
            app = settings.app_display_name(r["app_name"] or "")
            for col, val in enumerate([when, app, r["mode"] or "", text]):
                self.table.setItem(i, col, QTableWidgetItem(val))
        self.empty.setVisible(not self._rows and not self.search_box.text())
        self._refresh_buttons()

    def _selected_row(self) -> sqlite3.Row | None:
        i = self.table.currentRow()
        return self._rows[i] if 0 <= i < len(self._rows) else None

    def _refresh_buttons(self) -> None:
        row = self._selected_row()
        self.copy_raw_btn.setEnabled(row is not None)
        self.copy_cleaned_btn.setEnabled(row is not None and bool(row["cleaned_text"]))
        self.delete_btn.setEnabled(row is not None)
        self.delete_all_btn.setEnabled(bool(self._rows))

    def _copy_selected(self, column: str) -> None:
        row = self._selected_row()
        if row is not None and row[column]:
            QApplication.clipboard().setText(row[column])

    def _show_detail(self) -> None:
        row = self._selected_row()
        if row is not None:
            DetailDialog(row, self).exec()

    def _delete_selected(self) -> None:
        row = self._selected_row()
        if row is not None:
            self.history.delete(row["id"])
            self.refresh()

    def _delete_all(self) -> None:
        answer = QMessageBox.question(
            self, "Cadent — delete all history",
            "Delete every dictation from history? This cannot be undone.")
        if answer == QMessageBox.StandardButton.Yes:
            self.history.purge()
            self.refresh()
