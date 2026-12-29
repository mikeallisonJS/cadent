"""The Settings shell: grouped sidebar, six panes, instant apply (spec §5).

**Closing the window is done.** There is no OK, no Cancel, no draft — so
there is nothing to diff and nothing to lose by closing. Live fields apply
silently and carry no badge; heavy fields apply on change, restart their
engine in-process, and say so before they do it.

**The sidebar is a `QListWidget`** with `Qt.ItemFlag.NoItemFlags` group
headings: one tab stop instead of six, arrow keys with selection following
focus (the Windows Settings model), and each pane announced as a list item
with its position-in-set. A heading reports `selectable=0` while staying
visible and enabled, so it reads as a heading and cannot be landed on.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import NamedTuple

from PySide6.QtCore import QSize, Qt, QTimer, Signal
from PySide6.QtGui import QColor, QFont, QFontMetrics
from PySide6.QtWidgets import (
    QCheckBox,
    QDialog,
    QHBoxLayout,
    QListWidget,
    QListWidgetItem,
    QPushButton,
    QScrollArea,
    QSizePolicy,
    QStackedWidget,
    QSystemTrayIcon,
    QVBoxLayout,
    QWidget,
)

from .. import a11y, platform, settings
from ..config_store import ConfigStore
from .context import PaneContext
from .general import GeneralPane
from .history import HistoryPane
from .hotkeys import HotkeysPane
from .overrides import OverridesPane
from .speech import SpeechPane
from .vocab import VocabularyPane
from .widgets import WINDOW_BANNER, Notice, open_in_explorer

FIELD_PANES: dict[str, str] = {
    "autostart": "general", "input_device": "general", "theme": "general",
    "show_overlay": "general", "overlay_snap": "general",
    "overlay_position_custom": "general", "overlay_anchor_x": "general",
    "overlay_anchor_y": "general", "setup_complete": "general",
    "hotkey": "hotkeys", "hotkey_mode": "hotkeys", "cleanup_hotkey": "hotkeys",
    "min_hold_ms": "hotkeys",
    "stt_engine": "speech", "stt_model": "speech", "stt_device": "speech",
    "cleanup_mode": "speech", "llm_model_path": "speech", "llm_max_tokens": "speech",
    "llm_runtime": "speech",
    "vocab_fuzzy_threshold": "vocabulary",
    "vocab_fuzzy_threshold_short": "vocabulary",
    "app_overrides": "overrides", "injection_method": "overrides",
    "history_enabled": "history", "history_retention_days": "history",
}
DEFAULT_NOTICE_PANE = "general"

class NavPane(NamedTuple):
    title: str
    attribute: str


class NavGroup(NamedTuple):
    title: str
    panes: tuple[NavPane, ...]


STRUCTURE = (
    NavGroup("Workspace", (NavPane("General", "general"),
                           NavPane("Hotkeys", "hotkeys"))),
    NavGroup("Text", (NavPane("Speech & cleanup", "speech"),
                      NavPane("Vocabulary & snippets", "vocabulary"),
                      NavPane("App overrides", "overrides"))),
    NavGroup("Privacy", (NavPane("History", "history"),)),
)

UNREADABLE_CONFIG = ("config.json couldn't be read, so Cadent started with "
                     "default settings. Changes you make now won't survive a "
                     "restart.")


class NavRail(QListWidget):
    """The sidebar, sized by its rows rather than by a constant.

    A plain QListWidget's sizeHint is a fixed default that knows nothing about
    its items, so a minimum width is never the binding constraint — the rail
    simply sat at the default while Windows' Text size setting grew the rows
    past it, and the labels elided. §8.5 asks for layout-driven sizing, and
    this is where it has to happen.

    `sizeHintForColumn(0)` is the right measure because it is what the item
    delegate asks for, QSS `::item` padding included — the same number the
    view uses to lay the rows out in the first place.
    """

    def __init__(self, floor: int) -> None:
        super().__init__()
        self._floor = floor
        self.setMinimumWidth(floor)

    def _content_width(self) -> int:
        margins = self.viewportMargins()
        chrome = margins.left() + margins.right() + 2 * self.frameWidth()
        chrome += self._reserved_scrollbar_width()
        return max(self._floor, self.sizeHintForColumn(0) + chrome)

    def _reserved_scrollbar_width(self) -> int:
        if self.verticalScrollBarPolicy() == Qt.ScrollBarPolicy.ScrollBarAlwaysOff:
            return 0
        return self.verticalScrollBar().sizeHint().width()

    def sizeHint(self) -> QSize:
        return QSize(self._content_width(), super().sizeHint().height())

    def minimumSizeHint(self) -> QSize:
        return QSize(self._content_width(), super().minimumSizeHint().height())


class SettingsWindow(QDialog):
    """Six panes under a grouped sidebar. No OK, no Cancel."""

    applied = Signal(str)
    theme_requested = Signal(str)
    move_overlay_requested = Signal()
    wizard_requested = Signal()
    pause_requested = Signal(bool)
    quit_requested = Signal()
    model_download_requested = Signal()
    model_download_cancel_requested = Signal()

    def __init__(self, store: ConfigStore, *, tokens: dict,
                 devices: list[str] | None = None, history=None,
                 high_contrast: bool = False, mic_monitor=None,
                 capture_keys=None, tray_available: Callable[[], bool] | None = None,
                 parent=None) -> None:
        super().__init__(parent)
        self.setObjectName("Root")
        self.setWindowTitle("Cadent — Settings")
        self.resize(940, 680)
        self.store = store
        self._t = tokens

        self.ctx = PaneContext(
            store=store,
            vocab_path=store.path.with_name("vocabulary.json"),
            snippets_path=store.path.with_name("snippets.json"),
            config_path=store.path, tokens=tokens, devices=devices or [], history=history,
            mic_monitor=mic_monitor,
            applied=self._on_applied,
            request_theme=self.theme_requested.emit,
            request_move_overlay=self.move_overlay_requested.emit,
            request_wizard=self.wizard_requested.emit,
            **({"capture_keys": capture_keys} if capture_keys is not None else {}))

        self.general = GeneralPane(self.ctx, high_contrast=high_contrast)
        self.hotkeys = HotkeysPane(self.ctx)
        self.speech = SpeechPane(self.ctx)
        self.vocabulary = VocabularyPane(self.ctx)
        self.overrides = OverridesPane(self.ctx)
        self.history = HistoryPane(self.ctx)

        self.speech.download_requested.connect(self.model_download_requested)
        self.speech.cancel_requested.connect(self.model_download_cancel_requested)

        self.sidebar = NavRail(int(tokens["sidebar_min_w"]))
        self.sidebar.setObjectName("Sidebar")
        self.sidebar.setAccessibleName("Settings sections")
        self.sidebar.setViewportMargins(int(tokens["sp_3"]), int(tokens["sp_5"]),
                                        int(tokens["sp_3"]), int(tokens["sp_3"]))
        self.stack = QStackedWidget()
        self._pane_rows: list[int] = []

        for index, (group, panes) in enumerate(STRUCTURE):
            heading = QListWidgetItem(group.upper())
            heading.setFlags(Qt.ItemFlag.NoItemFlags)
            font = QFont(self.sidebar.font())
            font.setBold(True)
            font.setPointSizeF(float(tokens["fs_caps"]))
            font.setLetterSpacing(QFont.SpacingType.AbsoluteSpacing,
                                  float(tokens["tracking_caps"]))
            heading.setFont(font)
            heading.setForeground(QColor(tokens["text_faint"]))
            heading.setSizeHint(QSize(
                0, QFontMetrics(font).height() + int(tokens["sp_2"])
                + (int(tokens["sp_4"]) if index else 0)))
            heading.setTextAlignment(Qt.AlignmentFlag.AlignLeft
                                     | Qt.AlignmentFlag.AlignBottom)
            self.sidebar.addItem(heading)
            for title, attribute in panes:
                item = QListWidgetItem(title)
                self.sidebar.addItem(item)
                self._pane_rows.append(self.sidebar.row(item))
                self.stack.addWidget(_scrolled(getattr(self, attribute), title))

        body = QVBoxLayout()
        body.setContentsMargins(0, 0, 0, 0)
        body.setSpacing(0)
        self.banner = Notice(
            tokens, UNREADABLE_CONFIG,
            [("Open the file", self._open_config),
             ("Back it up and start fresh", self._start_fresh)],
            kind=WINDOW_BANNER)
        self.banner.setVisible(not store.readable)
        body.addWidget(self.banner)
        plat = platform.current()
        permission = plat.capabilities.permission
        self.permission_banner = Notice(
            tokens, permission.banner if permission else "",
            [(permission.action_label, plat.desktop.request_permission)]
            if permission else [], kind=WINDOW_BANNER)
        body.addWidget(self.permission_banner)
        self.set_permission_missing(
            permission is not None and not plat.focused_app.permission_granted())
        body.addWidget(self.stack, 1)

        self._tray_available = tray_available or QSystemTrayIcon.isSystemTrayAvailable
        self.footer = QWidget()
        self.footer.setObjectName("Footer")
        self.footer.setAttribute(Qt.WidgetAttribute.WA_StyledBackground)
        self.footer.setSizePolicy(QSizePolicy.Policy.Ignored,
                                  QSizePolicy.Policy.Preferred)
        footer_row = QHBoxLayout(self.footer)
        footer_row.setContentsMargins(int(tokens["sp_6"]), int(tokens["sp_3"]),
                                      int(tokens["sp_6"]), int(tokens["sp_3"]))
        self.pause_box = QCheckBox("Pause dictation")
        self.pause_box.setChecked(store.config.paused)
        self.pause_box.toggled.connect(self.pause_requested)
        self.quit_button = QPushButton("Quit Cadent")
        self.quit_button.clicked.connect(self.quit_requested)
        footer_row.addWidget(self.pause_box)
        footer_row.addStretch()
        footer_row.addWidget(self.quit_button)
        body.addWidget(self.footer)
        self._tray_timer = QTimer(self)
        self._tray_timer.setInterval(2000)
        self._tray_timer.timeout.connect(self.refresh_tray)
        self.refresh_tray()

        layout = QHBoxLayout(self)
        layout.setContentsMargins(0, 0, 0, 0)
        layout.setSpacing(0)
        layout.addWidget(self.sidebar)
        layout.addLayout(body, 1)

        self._open_first_pane()

    def _open_first_pane(self) -> None:
        self.sidebar.currentRowChanged.connect(self._on_row_changed)
        self.sidebar.setCurrentRow(self._pane_rows[0])
        self.refresh_notices()

    def _on_row_changed(self, row: int) -> None:
        if row in self._pane_rows:
            self.stack.setCurrentIndex(self._pane_rows.index(row))
            self._sync_microphone()
            self.refresh_notices()

    def _sync_microphone(self) -> None:
        showing = (self.isVisible()
                   and self.stack.currentWidget().widget() is self.general)
        if showing:
            self.general.start_monitoring()
        else:
            self.general.stop_monitoring()

    def show_pane(self, attribute: str) -> None:
        """Open a named pane — used by the clickable toasts, which lead
        somewhere now instead of just informing (§5.4, §5.5)."""
        index = 0
        for _group, panes in STRUCTURE:
            for _title, name in panes:
                if name == attribute:
                    self.sidebar.setCurrentRow(self._pane_rows[index])
                    return
                index += 1

    def _on_applied(self, field: str) -> None:
        announcement = settings.restart_announcement(field)
        if announcement:
            a11y.announce(self.sidebar, announcement)
            self.sidebar.setAccessibleName("Settings sections")
        if field in ("stt_engine", "stt_model"):
            self.vocabulary.refresh_order_note()
        self.refresh_notices()
        self.applied.emit(field)

    def refresh_notices(self) -> None:
        """The unreadable-file banner, plus divergence and sanitize lines.

        Each of the latter is a quiet informational line **in the affected
        pane** — no toast, no tray amber for divergence (a pending edit is not
        a fault), and no Reload button, which would drag back everything the
        watcher was rejected for (§7.4).
        """
        self.banner.setVisible(not self.store.readable)
        per_pane: dict[str, list[str]] = {}
        for field, value in self.store.divergence().items():
            per_pane.setdefault(_notice_pane(field), []).append(
                f"config.json was edited outside Cadent. `{field}` there is "
                f"`{value}` and will apply next time you start.")
        for issue in self.store.sanitized:
            per_pane.setdefault(_notice_pane(issue.field), []).append(
                f"config.json sets `{issue.field}` to `{issue.file_value}`, "
                f"which isn't valid. Using `{issue.used}`.")
        for _group, panes in STRUCTURE:
            for _title, name in panes:
                messages = per_pane.get(name, [])
                notice = getattr(self, name).notice
                notice.set_text(" ".join(messages))
                notice.setVisible(bool(messages))

    @property
    def divergence(self):
        """The pane-level notice currently carrying a message, if any."""
        for _group, panes in STRUCTURE:
            for _title, name in panes:
                notice = getattr(self, name).notice
                if notice.message.text():
                    return notice
        return getattr(self, DEFAULT_NOTICE_PANE).notice

    def set_permission_missing(self, missing: bool) -> None:
        """Show the banner while `Capabilities.permission`'s grant is missing.
        Pushed by the app's poll, which owns the answer."""
        self.permission_banner.setVisible(
            missing and platform.current().capabilities.permission is not None)

    def refresh_tray(self) -> None:
        """Footer and General row follow whether a tray host exists *now*."""
        missing = not self._tray_available()
        self.footer.setVisible(missing)
        self.general.set_tray_missing(missing)
        if missing:
            self.pause_box.blockSignals(True)
            self.pause_box.setChecked(self.store.config.paused)
            self.pause_box.blockSignals(False)

    def _open_config(self) -> None:
        open_in_explorer(self.store.path)

    def _start_fresh(self) -> None:
        self.store.back_up_and_start_fresh()
        self.refresh_notices()

    def showEvent(self, event) -> None:
        super().showEvent(event)
        self.refresh_tray()
        self._tray_timer.start()
        self._sync_microphone()

    def hideEvent(self, event) -> None:
        self.general.stop_monitoring()
        self._tray_timer.stop()
        super().hideEvent(event)

    def closeEvent(self, event) -> None:
        self.general.stop_monitoring()
        self.store.flush()
        super().closeEvent(event)


def _notice_pane(field: str) -> str:
    return FIELD_PANES.get(field, DEFAULT_NOTICE_PANE)


def _scrolled(pane: QWidget, title: str) -> QScrollArea:
    area = QScrollArea()
    area.setWidgetResizable(True)
    area.setWidget(pane)
    area.setAccessibleName(title)
    return area
