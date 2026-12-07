"""The tray icon and menu (spec §3).

**The icon signals availability only** — Ready / Paused / Needs attention, one
silhouette in three colours. Whether cleanup is on comes off the icon entirely
and lives in the tooltip and the menu checkbox: the pill now answers "which
mode am I in?" at the only moment it matters, and a 16px icon Windows frequently
collapses into the overflow flyout is the wrong surface for a mode you check
*while dictating*. Activity states are excluded too — they would be a third
indicator of the same fact, after the pill and Windows' own mic-in-use
indicator, animating in a place most users cannot see.

What the tray is uniquely good at is the question the pill cannot answer,
because it isn't on screen: **"is this going to work if I press the key?"**
"""

from __future__ import annotations

from collections.abc import Callable

from PySide6.QtGui import QAction, QFont
from PySide6.QtWidgets import QMenu, QSystemTrayIcon

from . import icons, platform
from .downloads import Progress

READY, PAUSED, ATTENTION = "ready", "paused", "attention"

FAULTS: dict[str, str] = {
    "setup-unfinished": "setup unfinished",
    "model-failed": "speech model failed",
    "cleanup-failed": "cleanup unavailable",
    "engine-on-cpu": "speech engine rebuilding on CPU",
    "config-unreadable": "config.json couldn't be read",
    "permission-needed": "permission needed",
    "hotkey-unavailable": "hotkey unavailable on this desktop",
}

OFFERS: dict[str, str] = {
    "gpu-pack": "GPU support pack available",
}


class TrayLedger:
    """What the icon's colour means, and when it stops meaning it.

    Amber fires whenever Cadent is not running at full capability, which is
    broader than "broken" — but breadth is what creates the permanent-scenery
    trap, so the clearing rule splits by kind: **offers clear on view, faults
    clear on fix.** Amber therefore means *"there is something here you have
    not seen yet, or something is genuinely wrong"*.
    """

    def __init__(self) -> None:
        self._faults: set[str] = set()
        self._offers: set[str] = set()
        self._activity: str | None = None

    def set_fault(self, kind: str, active: bool = True) -> None:
        if kind not in FAULTS:
            raise KeyError(f"unknown fault {kind!r}")
        if active:
            self._faults.add(kind)
        else:
            self._faults.discard(kind)

    def raise_offer(self, kind: str) -> None:
        if kind not in OFFERS:
            raise KeyError(f"unknown offer {kind!r}")
        self._offers.add(kind)

    def menu_opened(self) -> None:
        """The menu item stays available forever; only the colour stops."""
        self._offers.clear()

    def set_activity(self, activity: str | None) -> None:
        """What Cadent is busy doing, or None when it is busy with nothing.

        Model downloads used to be one tray balloon at the start and then
        silence, for anything from 78 MB to 3.1 GB (#115). This is where that
        silence ends.
        """
        self._activity = activity

    def state(self, paused: bool) -> str:
        """Precedence: **paused > attention > ready**.

        While paused nothing is going to run anyway, so a fault is not yet
        actionable, and the icon should reflect the state you deliberately
        chose; amber reappears the instant you resume. The cost — a real
        problem off the icon until you resume — is absorbed by the status
        header, which names both facts.
        """
        if paused:
            return PAUSED
        if self._faults or self._offers:
            return ATTENTION
        return READY

    def concerns(self) -> list[str]:
        """Every unresolved thing, in the words the header uses."""
        return ([FAULTS[k] for k in FAULTS if k in self._faults]
                + [OFFERS[k] for k in OFFERS if k in self._offers])

    def status_line(self, paused: bool, cleanup: bool) -> str:
        """The disabled header — what makes a colour-only icon safe.

        One click always resolves ready-vs-paused, it names the mode the icon
        no longer carries, and it is the only surface that can state a
        *combination* in words: `Paused · speech model failed`.
        """
        if "setup-unfinished" in self._faults:
            return "Cadent — setup unfinished"
        availability = "paused" if paused else "ready"
        parts = [availability, "cleanup on" if cleanup else "cleanup off"]
        parts += self.concerns()
        if self._activity:
            parts.append(self._activity)
        return "Cadent — " + " · ".join(parts)

    @property
    def activity(self) -> str | None:
        return self._activity

    @property
    def setup_unfinished(self) -> bool:
        return "setup-unfinished" in self._faults


class _GpuSection:
    def __init__(self, menu: QMenu, on_download: Callable[[], None]) -> None:
        self.separator = menu.addSeparator()
        self.separator.setVisible(False)
        self.action = QAction("Download GPU support pack")
        self.action.setVisible(False)
        self.action.triggered.connect(on_download)
        self.driver_action = QAction()
        self.driver_action.setEnabled(False)
        self.driver_action.setVisible(False)
        menu.addAction(self.action)
        menu.addAction(self.driver_action)

    def offer(self, size: str) -> bool:
        self.action.setText(
            f"Download GPU support pack ({size})" if size
            else "Download GPU support pack")
        self._show_offer(True)
        return True

    def show_driver_update(self, note: str) -> None:
        self.driver_action.setText(note)
        self.driver_action.setVisible(True)
        self.separator.setVisible(True)

    def withdraw(self) -> None:
        self._show_offer(False)

    def set_download_enabled(self, enabled: bool) -> None:
        self.action.setEnabled(enabled)

    def _show_offer(self, shown: bool) -> None:
        self.separator.setVisible(shown)
        self.action.setVisible(shown)
        if shown:
            self.driver_action.setVisible(False)


class _NoGpuSection:
    def offer(self, size: str) -> bool:
        return False

    def show_driver_update(self, note: str) -> None:
        return None

    def withdraw(self) -> None:
        return None

    def set_download_enabled(self, enabled: bool) -> None:
        return None


class Tray:
    """The QSystemTrayIcon, its menu, and the ledger that colours it."""

    def __init__(self, *, on_toggle_cleanup: Callable[[bool], None],
                 on_toggle_pause: Callable[[bool], None],
                 on_settings: Callable[[], None],
                 on_history: Callable[[], None],
                 on_wizard: Callable[[], None],
                 on_gpu_download: Callable[[], None],
                 on_quit: Callable[[], None],
                 on_message_clicked: Callable[[], None] | None = None) -> None:
        self.ledger = TrayLedger()
        self._cleanup = False
        self._paused = False
        self._on_toggle_pause = on_toggle_pause
        self._on_message_clicked = on_message_clicked

        self.icon = QSystemTrayIcon()
        self.menu = QMenu()

        self.status_action = QAction("Cadent")
        self.status_action.setEnabled(False)
        self.menu.addAction(self.status_action)
        self.menu.addSeparator()

        self.finish_setup_action = QAction("Finish setup…")
        font = QFont(self.finish_setup_action.font())
        font.setBold(True)
        self.finish_setup_action.setFont(font)
        self.finish_setup_action.setVisible(False)
        self.finish_setup_action.triggered.connect(on_wizard)
        self.menu.addAction(self.finish_setup_action)

        self.cleanup_action = QAction("Clean up transcripts (AI)")
        self.cleanup_action.setCheckable(True)
        self.cleanup_action.triggered.connect(on_toggle_cleanup)
        self.menu.addAction(self.cleanup_action)
        self.pause_action = QAction("Pause dictation")
        self.pause_action.setCheckable(True)
        self.pause_action.triggered.connect(on_toggle_pause)
        self.menu.addAction(self.pause_action)

        self.menu.addSeparator()
        self.settings_action = QAction("Settings…")
        self.settings_action.triggered.connect(on_settings)
        self.menu.addAction(self.settings_action)
        self.history_action = QAction("History…")
        self.history_action.triggered.connect(on_history)
        self.menu.addAction(self.history_action)

        self._click_toggles_pause = \
            platform.current().capabilities.tray_click_toggles_pause
        self.gpu: _GpuSection | _NoGpuSection = (
            _GpuSection(self.menu, on_gpu_download)
            if platform.current().capabilities.gpu_pack_available
            else _NoGpuSection())

        self.menu.addSeparator()
        self.quit_action = QAction("Quit")
        self.quit_action.triggered.connect(on_quit)
        self.menu.addAction(self.quit_action)

        self.icon.setContextMenu(self.menu)
        self.menu.aboutToShow.connect(self._on_menu_about_to_show)
        self.icon.activated.connect(self._on_activated)
        if on_message_clicked is not None:
            self.icon.messageClicked.connect(self._on_message_clicked_slot)
        self.refresh()

    def set_cleanup(self, on: bool) -> None:
        self._cleanup = on
        self.cleanup_action.setChecked(on)
        self.refresh()

    def set_paused(self, paused: bool) -> None:
        self._paused = paused
        self.pause_action.setChecked(paused)
        self.refresh()

    def set_fault(self, kind: str, active: bool = True) -> None:
        self.ledger.set_fault(kind, active)
        self.refresh()

    def set_download(self, what: str | None,
                     progress: Progress | None = None) -> None:
        """Name the download in flight, or clear it with None.

        A percentage rather than the byte caption: the header and the tooltip
        are single lines read at a glance, and "16%" answers "is this getting
        anywhere?" in three characters. The wizard, where there is room and
        someone is watching, shows the megabytes.
        """
        if what is None:
            self.ledger.set_activity(None)
        else:
            percent = progress.percent if progress is not None else 0
            self.ledger.set_activity(f"downloading the {what}, {percent}%")
        self.refresh()

    def offer_gpu_pack(self, size: str = "") -> None:
        """Offer the pack, disclosing the size of the edition this engine
        would fetch."""
        if not self.gpu.offer(size):
            return
        self.ledger.raise_offer("gpu-pack")
        self.refresh()

    def show_driver_update(self, note: str) -> None:
        """Say why no pack is offered: the driver, not the pack, is the gap."""
        self.gpu.show_driver_update(note)

    def withdraw_gpu_offer(self) -> None:
        """The pack is installed — there is nothing left to offer."""
        self.gpu.withdraw()

    def set_gpu_download_enabled(self, enabled: bool) -> None:
        self.gpu.set_download_enabled(enabled)

    def refresh(self) -> None:
        state = self.ledger.state(self._paused)
        self.icon.setIcon(icons.state_icon(state))
        self.status_action.setText(
            self.ledger.status_line(self._paused, self._cleanup))
        self.icon.setToolTip(self._tooltip(state))

        unfinished = self.ledger.setup_unfinished
        self.finish_setup_action.setVisible(unfinished)
        self.cleanup_action.setEnabled(not unfinished)
        self.pause_action.setEnabled(not unfinished)

    def _tooltip(self, state: str) -> str:
        mode = "cleanup on" if self._cleanup else "cleanup off"
        if self.ledger.setup_unfinished:
            return "Cadent — setup unfinished"
        if state == PAUSED:
            return f"Cadent ({mode}) — paused"
        if state == ATTENTION:
            return (f"Cadent ({mode}) — "
                    + "; ".join(self.ledger.concerns()))
        if self.ledger.activity:
            return f"Cadent ({mode}) — {self.ledger.activity}"
        return f"Cadent ({mode}) — hold the hotkey to dictate"

    def _on_menu_about_to_show(self) -> None:
        self.ledger.menu_opened()
        self.refresh()

    def _on_activated(self, reason: QSystemTrayIcon.ActivationReason) -> None:
        if reason != QSystemTrayIcon.ActivationReason.Trigger:
            return
        if not self._click_toggles_pause:
            return
        if self.ledger.setup_unfinished:
            return
        self._on_toggle_pause(not self._paused)

    def _on_message_clicked_slot(self) -> None:
        if self._on_message_clicked is not None:
            self._on_message_clicked()

    def show(self) -> None:
        self.icon.show()

    def message(self, title: str, body: str,
                kind: QSystemTrayIcon.MessageIcon =
                QSystemTrayIcon.MessageIcon.Information,
                timeout_ms: int = 5_000) -> None:
        self.icon.showMessage(title, body, kind, timeout_ms)
