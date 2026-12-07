"""The first-run wizard (spec §6).

Six pages, linear Back/Next with progress dots, ending in a working dictation
setup. The one consented, user-initiated exception to GLOSSARY.md's "toast,
never a prompt": the user asked for setup, so setup gets a window.

Two policies do most of the work here:

- **Finish is unreachable without a model, but the page is not.** Next still
  gates on a downloaded model, so a *completed* wizard always leaves a
  dictation-capable app. The model page carries "Skip for now" alongside it,
  because the download is the one step that needs the network and an offline
  machine was otherwise walled in on page five with no way forward and no way
  out but Escape. Skipping is not completing: it lands in exactly the state a
  Cancel does.
- **Cancel leaves the app resident in the tray with dictation disabled**, a
  bold "Finish setup…" first in the tray menu, and amber on the icon. Quitting
  the wizard must never strand anyone.

Existing users never see this: a model already exists on disk (§6.4).
"""

from __future__ import annotations

import logging
import threading
from collections.abc import Callable
from dataclasses import dataclass
from typing import NamedTuple

from PySide6.QtCore import Qt, QTimer, Signal
from PySide6.QtWidgets import (
    QCheckBox,
    QDialog,
    QHBoxLayout,
    QProgressBar,
    QPushButton,
    QRadioButton,
    QVBoxLayout,
    QWidget,
)

from . import a11y, gpu_pack, hardware, models, pill, platform, settings
from .chord import describe_combo
from .config import MODELS_DIR
from .config_store import ConfigStore
from .downloads import Progress
from .hotkey import runnable_combo
from .overlay import Meter
from .settings_ui.model_picker import fill_speech_models, model_combo
from .settings_ui.widgets import CappedCombo, card, label, row

log = logging.getLogger(__name__)

WELCOME, BASICS, PERMISSION, GPU, MODEL, HOTKEY, DONE = range(7)

PAGE_TITLES = (
    "Welcome to Cadent",
    "Microphone & basics",
    "Accessibility permission",
    "GPU support pack",
    "Speech model",
    "Your dictation hotkey",
    "You're set up",
)

SKIPPABLE = frozenset({GPU, MODEL, HOTKEY})

SKIP_MODEL_HINT = (
    "No connection right now? Skip this for now — Cadent stays in the tray "
    "with dictation off, and you can download a model later from "
    "Settings ▸ Speech & cleanup.")

SKIPPED_TITLE = "Almost set up"
NO_MODEL_YET = ("Dictation stays off until a speech model is downloaded. "
                "Open Settings ▸ Speech & cleanup when you're online, or pick "
                "\"Finish setup…\" from the tray menu to come back here.")



@dataclass
class WizardState:
    """What the wizard has established so far.

    Kept separate from the widgets so the page-gating rules — the part with
    actual consequences — are testable without a screen.
    """

    gpu_eligible: bool = False
    permission_needed: bool = False
    model_downloaded: bool = False
    downloading: bool = False
    cancelling: bool = False

    def pages(self) -> list[int]:
        """The page sequence: the GPU page joins only when eligible, the
        permission step only where a grant is missing (M5 §7)."""
        return [p for p in (WELCOME, BASICS, PERMISSION, GPU, MODEL, HOTKEY,
                            DONE)
                if (p != GPU or self.gpu_eligible)
                and (p != PERMISSION or self.permission_needed)]

    def can_advance(self, page: int) -> bool:
        """**The model page gates progress.** Next enables only once a model
        is downloaded, which is what makes a completed wizard always leave a
        dictation-capable app."""
        if page == MODEL:
            return self.model_downloaded
        return True

    def can_skip(self, page: int) -> bool:
        """Skip withdraws while the model page is downloading, for the reason
        Escape goes inert there: walking off a running 3.1 GB fetch by pressing
        the footer button next to it is the same lost download."""
        if page == MODEL and self.downloading:
            return False
        return page in SKIPPABLE

    def can_cancel(self) -> bool:
        """Escape cancels to tray-only, but goes inert while a download is
        running, so a stray key cannot bin 750 MB. That page carries its own
        Cancel download control instead."""
        return not self.downloading

    def is_complete(self, page: int) -> bool:
        return page == DONE and self.model_downloaded


class ProbeResult(NamedTuple):
    eligible: bool
    engine: str | None


def _probe_gpu_eligibility() -> ProbeResult:
    try:
        if not platform.current().capabilities.gpu_pack_available:
            return ProbeResult(False, None)
        detected = hardware.detect_cached()
        engine = settings.engine_for_model(
            hardware.suggest_for_this_machine().model)
        edition = gpu_pack.edition_for(engine)
        eligible = edition is not None and hardware.should_offer_gpu_page(
            detected.nvidia_driver, detected.vram_gb,
            gpu_pack.pack_installed(edition), engine,
            cuda_driver=detected.cuda_driver)
        return ProbeResult(eligible, engine)
    except Exception:
        log.debug("hardware probe failed", exc_info=True)
        return ProbeResult(False, None)


class _HardwareProbe:
    def __init__(self, parent: QWidget,
                 on_result: Callable[[ProbeResult], None]) -> None:
        self._on_result = on_result
        self._answer: list[ProbeResult] = []
        self.thread: threading.Thread | None = None
        self._timer = QTimer(parent)
        self._timer.timeout.connect(self.poll)

    @property
    def started(self) -> bool:
        return self.thread is not None

    def start(self) -> None:
        if self.started:
            return
        answer = self._answer
        self.thread = threading.Thread(
            target=lambda: answer.append(_probe_gpu_eligibility()), daemon=True)
        self.thread.start()
        self._timer.start(50)

    def poll(self) -> None:
        if self._answer:
            self._timer.stop()
            self._on_result(self._answer[0])


class SetupWizard(QDialog):
    """The window. Page logic lives in WizardState; this renders it."""

    finished_setup = Signal(bool)
    download_requested = Signal(str)
    cancel_requested = Signal()
    change_hotkey_requested = Signal()

    def __init__(self, store: ConfigStore, overlay=None, *,
                 devices: list[str] | None = None, tokens: dict | None = None,
                 mic_monitor=None, install_gpu_pack=None,
                 parent=None) -> None:
        super().__init__(parent)
        from .theme.tokens import tokens as default_tokens

        self.setObjectName("Root")
        self.setWindowTitle("Cadent — Setup")
        self.resize(720, 560)
        self.store = store
        self.overlay = overlay
        self._t = tokens or default_tokens("dark")
        self.state = WizardState()
        self.state.model_downloaded = hardware.any_speech_model_downloaded(MODELS_DIR)
        caps = platform.current().capabilities
        self._permission_granted = (
            caps.permission is None
            or platform.current().focused_app.permission_granted())
        self.state.permission_needed = not self._permission_granted
        self._progress = Progress(0, 0)
        self._completed = False
        self._devices = devices or []
        self._mic = mic_monitor
        self._install_gpu_pack = install_gpu_pack
        self._gpu_engine = "faster-whisper"
        self._meter_timer = QTimer(self)
        self._meter_timer.setInterval(round(1000 / int(self._t["fps"])))
        self._meter_connected = False

        layout = QVBoxLayout(self)
        layout.setContentsMargins(int(self._t["sp_6"]), int(self._t["sp_5"]),
                                  int(self._t["sp_6"]), int(self._t["sp_4"]))
        layout.setSpacing(int(self._t["sp_3"]))

        self.title = label("", "Display", wrap=False)
        self.dots = label("", "RowHint", wrap=False)
        header = QHBoxLayout()
        header.addWidget(self.title, 1)
        header.addWidget(self.dots)
        layout.addLayout(header)

        self.body = QWidget()
        self.body_layout = QVBoxLayout(self.body)
        self.body_layout.setContentsMargins(0, 0, 0, 0)
        self.body_layout.setSpacing(int(self._t["sp_3"]))
        layout.addWidget(self.body, 1)

        self.status = label("", "RowDesc")
        layout.addWidget(self.status)

        footer = QHBoxLayout()
        self.back_button = QPushButton("Back")
        self.back_button.clicked.connect(self.back)
        footer.addWidget(self.back_button)
        footer.addStretch()
        self.skip_button = QPushButton("Skip for now")
        self.skip_button.clicked.connect(self.skip)
        footer.addWidget(self.skip_button)
        self.next_button = QPushButton("Next")
        self.next_button.setObjectName("Accent")
        self.next_button.setDefault(True)
        self.next_button.setAutoDefault(True)
        self.next_button.clicked.connect(self.advance)
        footer.addWidget(self.next_button)
        layout.addLayout(footer)

        self._index = 0
        self._render()
        self._probe = _HardwareProbe(self, self._on_probe_result)

    def showEvent(self, event) -> None:  # noqa: N802
        self._probe.start()
        super().showEvent(event)

    def _on_probe_result(self, result: ProbeResult) -> None:
        if result.engine is not None:
            self._gpu_engine = result.engine
        self._on_hardware_probed(result.eligible)

    def _on_hardware_probed(self, eligible: bool) -> None:
        if eligible == self.state.gpu_eligible:
            return
        current = self.page
        self.state.gpu_eligible = eligible
        pages = self.state.pages()
        self._index = pages.index(current) if current in pages else 0
        self._render()

    @property
    def page(self) -> int:
        return self.state.pages()[self._index]

    def advance(self) -> None:
        if not self.state.can_advance(self.page):
            return
        self._go_forward()

    def back(self) -> None:
        self._index = max(self._index - 1, 0)
        self._render()

    def skip(self) -> None:
        """**Skip is not Next.** It moves past a page the gate would otherwise
        hold you on, which is its entire job now that the model page — the only
        gated one — carries a Skip. Routing it through `advance` made the two
        buttons agree on the model page and do nothing, forever.
        """
        if not self.state.can_skip(self.page):
            return
        self._go_forward()

    def _go_forward(self) -> None:
        if self.page == GPU:
            self._accept_gpu_choice()
        if self.page == DONE:
            self._finish()
            return
        self._index = min(self._index + 1, len(self.state.pages()) - 1)
        self._render()

    def _finish(self) -> None:
        self._completed = self.state.is_complete(DONE)
        self.finished_setup.emit(self._completed)
        self.accept()

    def keyPressEvent(self, event) -> None:  # noqa: N802
        if event.key() == Qt.Key.Key_Escape and not self.state.can_cancel():
            event.ignore()
            return
        super().keyPressEvent(event)

    def _stop_monitoring(self) -> None:
        self._meter_timer.stop()
        if self._meter_connected:
            self._meter_timer.timeout.disconnect()
            self._meter_connected = False
        if self._mic is not None:
            self._mic.stop()

    def closeEvent(self, event) -> None:  # noqa: N802
        self._stop_monitoring()
        if not self._completed:
            self.finished_setup.emit(False)
        super().closeEvent(event)

    def _clear_body(self) -> None:
        while self.body_layout.count():
            item = self.body_layout.takeAt(0)
            widget = item.widget()
            if widget is not None:
                widget.setParent(None)
                widget.deleteLater()

    def _render(self) -> None:
        page = self.page
        pages = self.state.pages()
        title = self._title_for(page)
        self.title.setText(title)
        self.dots.setText(f"Step {self._index + 1} of {len(pages)}")

        self._clear_body()
        self._stop_monitoring()

        builder = {
            WELCOME: self._build_welcome, BASICS: self._build_basics,
            PERMISSION: self._build_permission,
            GPU: self._build_gpu, MODEL: self._build_model,
            HOTKEY: self._build_hotkey, DONE: self._build_done,
        }[page]
        first_control = builder()

        self.back_button.setEnabled(self._index > 0)
        self.next_button.setText("Finish" if page == DONE else "Next")
        self._refresh_footer()

        target = first_control or self.next_button
        target.setFocus(Qt.FocusReason.OtherFocusReason)
        a11y.announce(self.title,
                      f"Step {self._index + 1} of {len(pages)} — {title}")
        self.title.setAccessibleName(title)

    def _title_for(self, page: int) -> str:
        if page == DONE and not self.state.model_downloaded:
            return SKIPPED_TITLE
        return PAGE_TITLES[page]

    def _refresh_footer(self) -> None:
        page = self.page
        self.skip_button.setVisible(self.state.can_skip(page))
        self.next_button.setEnabled(self.state.can_advance(page))

    def _add(self, widget: QWidget) -> QWidget:
        self.body_layout.addWidget(widget)
        return widget

    def _build_welcome(self) -> QWidget | None:
        self._add(label(
            "Hold a key, speak, release — Cadent types what you said. "
            "Everything runs on this PC; nothing you dictate is uploaded.",
            "RowDesc"))
        self.body_layout.addStretch()
        return None

    def _build_basics(self) -> QWidget | None:
        self.device = CappedCombo()
        self.device.addItem("System default", None)
        for name in self._devices:
            self.device.addItem(name, name)
        self.device.setCurrentIndex(
            max(self.device.findData(self.store.config.input_device), 0))
        self.device.currentIndexChanged.connect(self._on_device_changed)

        self.autostart = QCheckBox()
        self.autostart.setChecked(self.store.config.autostart)
        self.autostart.toggled.connect(lambda on: self.store.set("autostart", on))

        self.meter = Meter(self._t)
        self.meter.level_source = (lambda: self._mic.level) if self._mic else None
        self.meter.mode = pill.VOICE
        self._meter_timer.timeout.connect(self.meter.tick)
        self._meter_connected = True

        self._add(card([
            row(self._t, "Microphone", self.device,
                desc="Which input device dictation records from"),
            row(self._t, "Say something to check it", self.meter,
                desc="The bars follow your voice"),
            row(self._t, platform.current().capabilities.autostart_label,
                self.autostart, desc="Run Cadent when you sign in"),
        ]))
        self.body_layout.addStretch()
        if self._mic is not None:
            self._mic.start(self.store.config.input_device)
            self._meter_timer.start()
        return self.device

    def _on_device_changed(self, _index: int) -> None:
        device = self.device.currentData()
        self.store.set("input_device", device)
        if self._mic is not None:
            self._mic.start(device)

    def _build_permission(self) -> QWidget | None:
        permission = platform.current().capabilities.permission
        self._add(label(permission.wizard_body, "RowDesc"))
        self.open_settings = QPushButton(permission.action_label)
        self.open_settings.clicked.connect(
            platform.current().desktop.request_permission)
        self._add(self.open_settings)
        self.permission_status = label("", "RowHint")
        self._add(self.permission_status)
        self.body_layout.addStretch()
        self._show_permission_status()
        return self.open_settings

    def set_permission_granted(self, granted: bool) -> None:
        """The app's grant poll reports here; the page, if showing, follows."""
        self._permission_granted = granted
        if self.page == PERMISSION:
            self._show_permission_status()

    def _show_permission_status(self) -> None:
        permission = platform.current().capabilities.permission
        was = self.permission_status.text()
        self.permission_status.setText(
            permission.granted if self._permission_granted
            else permission.waiting)
        if self._permission_granted and was == permission.waiting:
            a11y.announce(self.permission_status, permission.granted)

    def _build_gpu(self) -> QWidget | None:
        edition = gpu_pack.edition_for(self._gpu_engine)
        what, size = (edition.what, edition.size) if edition else ("NVIDIA's", "")
        self._add(label(
            f"This PC has an NVIDIA GPU. Cadent can download {what} "
            f"libraries ({size}, one-time, from PyPI) "
            "to transcribe on the GPU instead of the CPU. This is the only "
            "network activity Cadent performs besides the speech model.",
            "RowDesc"))
        self.gpu_yes = QRadioButton("Download the GPU support pack")
        self.gpu_no = QRadioButton("Stay on CPU")
        self.gpu_no.setChecked(True)
        self._add(self.gpu_yes)
        self._add(self.gpu_no)
        self.body_layout.addStretch()
        return self.gpu_yes

    def _accept_gpu_choice(self) -> None:
        wanted = getattr(self, "gpu_yes", None)
        if wanted is not None and wanted.isChecked() \
                and self._install_gpu_pack is not None:
            self._install_gpu_pack(self._gpu_engine)

    def _build_model(self) -> QWidget | None:
        suggestion = hardware.suggest_for_this_machine()
        self._add(label(
            "Cadent downloads one speech model from Hugging Face. After "
            "that it never touches the network to transcribe.", "RowDesc"))

        self.model = model_combo(self._t)
        recommended = fill_speech_models(self.model)
        self.model.setCurrentIndex(max(self.model.findData(recommended), 0))
        self._add(card([
            row(self._t, "Model", self.model, desc=suggestion.reason),
        ]))

        self.download_button = QPushButton("Download model")
        self.download_button.setObjectName("Accent")
        self.download_button.clicked.connect(self._start_download)
        self._add(self.download_button)

        self.download_bar = QProgressBar()
        self.download_bar.setRange(0, 100)
        self.download_bar.setTextVisible(False)
        self.download_bar.setAccessibleName("Download progress")
        self._add(self.download_bar)

        self.download_status = label("", "RowHint")
        self._add(self.download_status)

        self.skip_hint = label(SKIP_MODEL_HINT, "RowHint")
        self._add(self.skip_hint)
        self.body_layout.addStretch()
        self._show_download_state()
        return self.model

    def _build_hotkey(self) -> QWidget | None:
        self._add(label(
            f"Hold {describe_combo(self._hotkey_combo(), self._captions())}, say something, "
            "then let go. Cadent types it wherever your cursor is.",
            "RowDesc"))
        self.body_layout.addStretch()
        self.change_hotkey = QPushButton("Change hotkey…")
        self.change_hotkey.clicked.connect(self.change_hotkey_requested.emit)
        self._add(self.change_hotkey)
        self.body_layout.addSpacing(int(self._t["pill_margin_bottom"]) + 60)
        return self.change_hotkey

    def _hotkey_combo(self) -> str:
        caps = platform.current().capabilities
        return runnable_combo(self.store.config.hotkey, caps.default_combo, caps)

    def _captions(self):
        return platform.current().capabilities.modifier_captions

    def _build_done(self) -> QWidget | None:
        if self.state.model_downloaded:
            picked = models.speech_model(self.store.config.stt_model)
            model = picked.title if picked is not None else self.store.config.stt_model
        else:
            model = "none yet"
        device = self.store.config.input_device or "System default"
        self._add(label(
            f"Microphone: {device}\nSpeech model: {model}\n"
            f"Hotkey: hold {describe_combo(self._hotkey_combo(), self._captions())} "
            "and speak.", "RowDesc"))
        if not self.state.model_downloaded:
            self._add(label(NO_MODEL_YET, "RowHint"))
        caps = platform.current().capabilities
        if caps.support_tier in ("portal", "reduced") and caps.support_tier_summary:
            self._add(label(caps.support_tier_summary, "RowHint"))
        self.body_layout.addStretch()
        return None

    def _start_download(self) -> None:
        if self.state.downloading:
            if self.state.cancelling:
                return
            self.state.cancelling = True
            self.cancel_requested.emit()
            self._show_download_state()
            a11y.announce(self.download_status, self.download_status.text())
            return
        self.state.downloading = True
        self.state.cancelling = False
        self._progress = Progress(0, 0)
        self._show_download_state()
        self._refresh_footer()
        a11y.announce(self.download_status, "Downloading the speech model.")
        self.download_requested.emit(self.model.currentData())

    def report_progress(self, progress: Progress) -> None:
        """One reading from the app's downloader, on the UI thread.

        Not announced: a screen reader reciting a byte count every ten
        megabytes is noise over the top of whatever the user is actually doing.
        The bar carries it, and the start and the end are both announced.
        """
        if not self.state.downloading:
            return
        self._progress = progress
        self._show_download_state()

    def mark_download_finished(self, ok: bool, detail: str = "") -> None:
        """Called by the app once the model is on disk (or failed)."""
        self.state.model_downloaded = ok
        self._settle_download(
            "Speech model ready." if ok else f"Download failed: {detail}")

    def mark_download_cancelled(self) -> None:
        """Called by the app once the fetch has actually stopped.

        Stopping a download is not the same as having a model, so the page goes
        back to exactly where it started — Next included.
        """
        self._settle_download("Download cancelled.")

    def _settle_download(self, outcome: str) -> None:
        self.state.downloading = False
        self.state.cancelling = False
        if self.page == MODEL:
            self._show_download_state(outcome)
            a11y.announce(self.download_status, outcome)
        self._refresh_footer()

    def _show_download_state(self, outcome: str | None = None) -> None:
        if self.page != MODEL:
            return
        running = self.state.downloading
        self.download_bar.setVisible(running)
        self.download_bar.setValue(self._progress.percent)
        self.download_button.setText(
            "Cancel download" if running else "Download model")
        self.download_button.setEnabled(not self.state.cancelling)
        self.skip_hint.setVisible(not running and not self.state.model_downloaded)
        if outcome is not None:
            self.download_status.setText(outcome)
        elif self.state.cancelling:
            self.download_status.setText("Cancelling the download…")
        elif running:
            self.download_status.setText(f"Downloading… {self._progress.caption}")
        elif self.state.model_downloaded:
            self.download_status.setText("A speech model is already installed.")

    def report_pill_state(self, text: str) -> None:
        """Mirror the pill into an announced status line.

        §4 stays intact: the desktop pill remains a non-announced tool window.
        Only the one step whose entire purpose is confirmation gets a
        non-visual channel.
        """
        self.status.setText(text)
        a11y.announce(self.status, text)
