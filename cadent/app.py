"""Application orchestrator: tray icon + dictation pipeline wiring.

M1 raw mode: hotkey -> record -> STT -> inject, transcript-safe via history.
M2 cleanup: the toggle and LLM residency live here (tray item + secondary tap
chord; load-on-toggle, unload-on-off/pause); the pipeline runs the cleanup
stage under the charter safety contract, with vocabulary biasing and
post-correction on every dictation.
"""

from __future__ import annotations

import logging
import sys
import threading
from collections.abc import Callable
from contextlib import contextmanager
from pathlib import Path

from PySide6.QtCore import QObject, QTimer, Signal
from PySide6.QtWidgets import QApplication, QSystemTrayIcon

from . import a11y, downloads, gpu_pack, hardware, icons, snippets, stt, vocabulary
from . import config as cfg
from . import platform as platform_pkg
from . import settings as settings_logic
from .audio import LevelMonitor, Recorder
from .cleanup import Cleaner, CleanerLifecycle, hf_repo_for
from .config_store import ConfigStore
from .history import History
from .history_ui import HistoryWindow
from .hotkey import PushToTalk, runnable_combo
from .inject import Injector, learn_override
from .overlay import Overlay
from .pipeline import DictationReport, Pipeline
from .settings_ui import SettingsWindow
from .stt import make_engine
from .theme.manager import ThemeManager
from .tray import Tray

log = logging.getLogger(__name__)

SPEECH_MODEL, CLEANUP_MODEL = "speech model", "cleanup model"

LOADED, FAILED, CANCELLED = "loaded", "failed", "cancelled"


class _Bridge(QObject):
    started = Signal()
    processing = Signal()
    discarded = Signal()
    reported = Signal(object)
    stt_failed = Signal(str)
    stt_loaded = Signal()
    cleaning = Signal()
    paused_press = Signal()
    max_utterance = Signal()
    cleanup_hotkey = Signal()
    pause_hotkey = Signal()
    llm_ready = Signal()
    llm_failed = Signal(str)
    gpu_offer = Signal()
    gpu_driver_update = Signal()
    gpu_installed = Signal(str)
    speech_load_done = Signal(str, str)
    download_started = Signal(str)
    download_progress = Signal(str, object)
    download_finished = Signal(str)
    tray_ink_changed = Signal()
    second_launch = Signal()


class CadentApp:
    _permission_granted: bool | None = None

    def __init__(self, platform: platform_pkg.Platform | None = None) -> None:
        self.platform = platform or platform_pkg.current()
        self.store = ConfigStore()
        self.config = self.store.config
        self.history = History(cfg.DB_PATH)
        self.history.prune(self.config.history_retention_days)
        self.recorder = Recorder(self.config.sample_rate, self.config.input_device,
                                 self.config.max_utterance_seconds)
        self.mic_monitor = LevelMonitor(self.config.sample_rate)
        self.injector = Injector(self.config.app_overrides, self.config.injection_method,
                                 platform=self.platform)

        self._stt = None
        self._stt_serves: tuple[str, str, str] | None = None
        self._stt_lock = threading.Lock()
        self._recording = False
        self._max_timer: threading.Timer | None = None
        snippets.ensure_example(cfg.SNIPPETS_PATH)
        vocabulary.ensure_example(cfg.VOCAB_PATH)
        self.cleaner = Cleaner(self.config.llm_model_path, self.config.llm_max_tokens,
                               self.config.llm_runtime)
        self.pipeline = Pipeline(self._get_stt, self.injector, self.history,
                                 self.config.sample_rate, self.config.history_enabled,
                                 snippets_path=cfg.SNIPPETS_PATH,
                                 cleaner=self.cleaner,
                                 cleanup_supplier=lambda: self.config.cleanup_mode,
                                 vocab_path=cfg.VOCAB_PATH,
                                 vocab_threshold=self.config.vocab_fuzzy_threshold,
                                 vocab_threshold_short=self.config.vocab_fuzzy_threshold_short,
                                 on_cleanup_start=lambda: self.bridge.cleaning.emit(),
                                 mic_zero_hint=self.platform.capabilities
                                 .mic_permission_hint)

        self.qt = QApplication(sys.argv)
        self.qt.setQuitOnLastWindowClosed(False)
        if self.platform.capabilities.desktop_file_name:
            self.qt.setDesktopFileName(self.platform.capabilities.desktop_file_name)
        self.platform.desktop.register_identity()
        self.qt.setWindowIcon(icons.app_icon())
        self.theme = ThemeManager(self.qt, self.config.theme,
                                  text_scale=self.platform.desktop.text_scale_factor())
        self.theme.changed.connect(self._on_theme_changed)
        self.focus_filter = a11y.install(self.qt)
        self.overlay: Overlay | None = None
        if self.platform.capabilities.overlay == "windowed":
            self.overlay = Overlay(self.config, self.theme.tokens,
                                   platform=self.platform)
            self.overlay.level_source = lambda: self.recorder.level
            self.overlay.realize()
        self.history_window: HistoryWindow | None = None
        self.settings_window: SettingsWindow | None = None
        self.wizard = None
        self._toast_target: tuple[str, str] | None = None
        self._dropped_hotwords: list[str] = []
        self._downloads: dict[str, downloads.Download] = {}

        self.bridge = _Bridge()
        if self.overlay is not None:
            self.bridge.started.connect(self.overlay.show_recording)
            self.bridge.processing.connect(self.overlay.show_transcribing)
            self.bridge.discarded.connect(self.overlay.show_cancelled)
            self.bridge.cleaning.connect(self.overlay.show_cleaning)
        self.bridge.paused_press.connect(self._on_paused_press)
        self.bridge.max_utterance.connect(self._on_max_utterance_toast)
        self.bridge.reported.connect(self._handle_report)
        self.bridge.stt_failed.connect(self._handle_stt_failure)
        self.bridge.stt_loaded.connect(self._handle_stt_loaded)
        self.bridge.cleanup_hotkey.connect(self._on_cleanup_hotkey)
        self.bridge.pause_hotkey.connect(self._on_pause_hotkey)
        self.bridge.llm_ready.connect(self._handle_llm_ready)
        self.bridge.llm_failed.connect(self._handle_llm_failure)
        self.bridge.gpu_offer.connect(self._on_gpu_offer)
        self.bridge.gpu_driver_update.connect(self._on_gpu_driver_update)
        self.bridge.gpu_installed.connect(self._on_gpu_installed)
        self.bridge.speech_load_done.connect(self._on_speech_load_done)
        self.bridge.download_started.connect(self._on_download_started)
        self.bridge.download_progress.connect(self._on_download_progress)
        self.bridge.download_finished.connect(self._on_download_finished)
        self.bridge.started.connect(lambda: self._tell_wizard("Recording"))
        self.bridge.processing.connect(lambda: self._tell_wizard("Transcribing"))

        self.llm_lifecycle = CleanerLifecycle(self.cleaner,
                                              prepare=self._ensure_llm_model,
                                              on_ready=self.bridge.llm_ready.emit,
                                              on_error=self.bridge.llm_failed.emit)

        self._setup_tray()
        self._start_permission_poll()
        self.tray.set_fault("hotkey-unavailable",
                            not self.platform.capabilities.hotkey_available)
        if self.overlay is not None:
            self.overlay.set_cleanup(self.config.cleanup_mode)
        self.ptt = self._make_ptt()

        if self._needs_setup():
            self.tray.set_fault("setup-unfinished")
            self._run_wizard()
            return

        threading.Thread(target=self._load_stt, daemon=True).start()
        threading.Thread(target=hardware.detect_safely, daemon=True).start()
        if self.config.cleanup_mode and not self.config.paused:
            self.llm_lifecycle.set_wanted(True)

    def _get_stt(self):
        return self._stt

    def _load_stt(self, download: downloads.Download | None = None) -> str:
        with self._stt_lock:
            request = self._stt_request()
            if self._stt is not None and self._stt_serves == request:
                return LOADED
            self._stt = None
            try:
                engine = make_engine(*request, local_files_only=True)
            except Exception:
                outcome = self._download_and_load(request, download)
                if outcome != LOADED:
                    return outcome
            else:
                if not self._adopt_stt(engine, request):
                    return CANCELLED
        self.bridge.stt_loaded.emit()
        detected = hardware.detect_safely()
        if gpu_pack.should_offer(self.config.stt_device,
                                 getattr(self._stt, "device", "cpu"),
                                 stt_engine=self.config.stt_engine,
                                 driver_present=detected.nvidia_driver,
                                 driver_cuda=detected.cuda_driver):
            self.bridge.gpu_offer.emit()
        elif (self.config.stt_device in ("auto", "cuda")
              and getattr(self._stt, "device", "cpu") == "cpu"
              and gpu_pack.needs_driver_update(
                  self.config.stt_engine, detected.nvidia_driver,
                  detected.cuda_driver)):
            self.bridge.gpu_driver_update.emit()
        return LOADED

    def _stt_request(self) -> tuple[str, str, str]:
        return self.config.stt_engine, self.config.stt_model, self.config.stt_device

    def _adopt_stt(self, engine, request: tuple[str, str, str]) -> bool:
        if self._stt_request() != request:
            log.info("speech model %r was superseded mid-load; dropping it",
                     request[1])
            return False
        self._stt, self._stt_serves = engine, request
        return True

    def _download_and_load(self, request: tuple[str, str, str],
                           download: downloads.Download | None = None) -> str:
        claimed = download is None
        if claimed:
            download = self._claim(SPEECH_MODEL)
            if download is None:
                log.info("speech request already registered; leaving the load to it")
                return CANCELLED
        try:
            return self._fetch_and_load(request, download)
        finally:
            if claimed:
                self._release(SPEECH_MODEL, download)

    def _fetch_and_load(self, request: tuple[str, str, str],
                        download: downloads.Download) -> str:
        model = request[1]
        self.tray.message(
            "Cadent — one-time model download",
            f"Downloading speech model '{model}' from Hugging Face. "
            "This is the only network activity Cadent performs. "
            "Dictation is disabled until it finishes.",
            QSystemTrayIcon.MessageIcon.Information, 10_000)
        with self._watching(SPEECH_MODEL, download) as download:
            try:
                stt.prefetch(model, download)
            except downloads.Cancelled:
                log.info("speech model download stopped by the user")
                return CANCELLED
            except Exception:
                log.warning("could not prefetch %r; the engine will download it "
                            "without progress", model, exc_info=True)
            try:
                engine = make_engine(*request)
            except Exception as exc:
                if self._stt_request() != request:
                    log.info("superseded speech model %r failed to load", model)
                    return CANCELLED
                self.bridge.stt_failed.emit(str(exc))
                return FAILED
            if not self._adopt_stt(engine, request):
                return CANCELLED
        self.tray.message("Cadent", "Speech model ready — dictate away.",
                          QSystemTrayIcon.MessageIcon.Information, 4_000)
        return LOADED

    def _register(self, what: str) -> downloads.Download:
        download = self._new_download(what)
        self._downloads[what] = download
        return download

    def _claim(self, what: str) -> downloads.Download | None:
        download = self._new_download(what)
        return download if self._downloads.setdefault(what, download) is download else None

    def _new_download(self, what: str) -> downloads.Download:
        return downloads.Download(
            lambda reading: self.bridge.download_progress.emit(what, reading))

    def _release(self, what: str, download: downloads.Download) -> None:
        if self._downloads.get(what) is download:
            del self._downloads[what]

    @contextmanager
    def _watching(self, what: str,
                  download: downloads.Download | None = None):
        own = download is None
        if own:
            download = self._register(what)
        self.bridge.download_started.emit(what)
        try:
            yield download
        finally:
            if own:
                self._release(what, download)
            self.bridge.download_finished.emit(what)

    def _speech_surfaces(self) -> list:
        surfaces = []
        if self.wizard is not None and self.wizard.isVisible():
            surfaces.append(self.wizard)
        window = self.settings_window
        if window is not None and window.isVisible():
            surfaces.append(window.speech)
        return surfaces

    def _on_download_started(self, what: str) -> None:
        if what != SPEECH_MODEL:
            return
        window = self.settings_window
        if window is not None and window.isVisible():
            window.speech.mark_download_started()

    def _on_download_progress(self, what: str, reading: downloads.Progress) -> None:
        self.tray.set_download(what, reading)
        if what != SPEECH_MODEL:
            return
        for surface in self._speech_surfaces():
            surface.report_progress(reading)

    def _on_download_finished(self, _what: str) -> None:
        self.tray.set_download(None)

    def _rebuild_stt_on_cpu(self) -> None:
        with self._stt_lock:
            self._stt = None
            engine_name, model, _device = request = self._stt_request()
            try:
                engine = make_engine(engine_name, model, "cpu", local_files_only=True)
            except Exception as exc:
                self.bridge.stt_failed.emit(str(exc))
                return
            if not self._adopt_stt(engine, request):
                return
        self.tray.message("Cadent", "Speech engine restarted on CPU — dictate away.",
                              QSystemTrayIcon.MessageIcon.Information, 4_000)

    def _on_gpu_offer(self) -> None:
        self.tray.offer_gpu_pack(self._pack_size())
        self.tray.message(
            "Cadent — GPU detected",
            "Dictation is running on CPU, but this PC has an NVIDIA GPU. "
            f"Pick 'Download GPU support pack' ({self._pack_size()}, one-time) "
            "from the tray menu to speed up transcription.",
            QSystemTrayIcon.MessageIcon.Information, 10_000)

    def _on_gpu_driver_update(self) -> None:
        self.tray.show_driver_update(gpu_pack.DRIVER_UPDATE_NOTE)

    def _pack_size(self) -> str:
        return gpu_pack.download_size(self.config.stt_engine)

    def _on_gpu_download_clicked(self, engine: str | None = None) -> None:
        edition = gpu_pack.edition_for(engine or self.config.stt_engine)
        if edition is None:
            return
        self.tray.gpu_action.setEnabled(False)
        self.tray.message(
            "Cadent — one-time GPU support pack download",
            f"Downloading {edition.what} ({edition.size}) from PyPI. "
            "This is the only network activity Cadent performs. "
            "Dictation keeps working on CPU until it finishes.",
            QSystemTrayIcon.MessageIcon.Information, 10_000)
        threading.Thread(target=self._install_gpu_pack, args=(edition,),
                         daemon=True).start()

    def _install_gpu_pack(self, edition: gpu_pack.Edition) -> None:
        try:
            gpu_pack.install_pack(edition)
        except Exception as exc:
            log.exception("GPU support pack install failed")
            self.bridge.gpu_installed.emit(str(exc))
            return
        self.bridge.gpu_installed.emit("")

    def _on_gpu_installed(self, detail: str) -> None:
        if detail:
            self.tray.gpu_action.setEnabled(True)
            self.tray.message(
                "Cadent — GPU support pack failed",
                f"Download failed: {detail[:160]} "
                "Pick it from the tray menu to retry.",
                QSystemTrayIcon.MessageIcon.Warning, 8_000)
            return
        self.tray.withdraw_gpu_offer()
        self.tray.message(
            "Cadent", "GPU support pack ready — restarting the speech engine on GPU.",
            QSystemTrayIcon.MessageIcon.Information, 4_000)
        self._stt = None
        threading.Thread(target=self._load_stt, daemon=True).start()

    def _make_ptt(self) -> PushToTalk:
        caps = self.platform.capabilities
        return PushToTalk(runnable_combo(self.config.hotkey, caps.default_combo, caps),
                          self.config.hotkey_mode,
                          self._on_start, self._on_stop, self._on_discard,
                          self.config.min_hold_ms / 1000,
                          cleanup_combo=runnable_combo(
                              self.config.cleanup_hotkey,
                              caps.default_cleanup_combo, caps),
                          on_cleanup_toggle=self.bridge.cleanup_hotkey.emit,
                          platform=self.platform,
                          pause_combo=self._pause_combo(),
                          on_pause_toggle=self.bridge.pause_hotkey.emit)

    def _pause_combo(self) -> str | None:
        if self.config.pause_hotkey == cfg.NO_CHORD:
            return None
        caps = self.platform.capabilities
        return runnable_combo(self.config.pause_hotkey, cfg.NO_CHORD, caps) or None

    def _restart_ptt(self) -> None:
        self.ptt.stop()
        self.ptt = self._make_ptt()
        self.ptt.start()

    def _ensure_llm_model(self) -> None:
        path = Path(self.config.llm_model_path)
        if path.exists():
            return
        repo = hf_repo_for(str(path))
        if repo is None:
            raise FileNotFoundError(
                f"'{path.name}' isn't a model Cadent can download, and "
                f"there's no file at {path}. Pick a cleanup model in "
                "Settings, or choose your own file.")
        self.tray.message(
            "Cadent — one-time model download",
            f"Downloading cleanup model '{path.name}' from Hugging Face. "
            "This is the only network activity Cadent performs. "
            "Dictation stays raw until it finishes.",
            QSystemTrayIcon.MessageIcon.Information, 10_000)
        with self._watching(CLEANUP_MODEL) as download:
            downloads.fetch(repo, [path.name], download, local_dir=path.parent)

    def _apply_cleanup(self, on: bool) -> None:
        self.store.set("cleanup_mode", on)
        if self.overlay is not None:
            self.overlay.set_cleanup(on)
        self.tray.set_cleanup(on)
        self.llm_lifecycle.set_wanted(on and not self.config.paused)

    def _on_cleanup_hotkey(self) -> None:
        on = not self.config.cleanup_mode
        self._apply_cleanup(on)
        self.tray.message("Cadent",
                              "Cleanup on — transcripts are polished." if on
                              else "Cleanup off — raw transcripts.",
                              QSystemTrayIcon.MessageIcon.Information, 3_000)

    def _on_pause_hotkey(self) -> None:
        paused = not self.config.paused
        self._toggle_pause(paused)
        self.tray.message("Cadent",
                          "Dictation paused — press the pause hotkey to resume."
                          if paused else "Dictation resumed.",
                          QSystemTrayIcon.MessageIcon.Information, 3_000)

    def _handle_llm_ready(self) -> None:
        self.tray.set_fault("cleanup-failed", False)
        self.tray.message("Cadent", "Cleanup ready — it's running now.",
                              QSystemTrayIcon.MessageIcon.Information, 3_000)

    def _handle_llm_failure(self, detail: str) -> None:
        self.tray.set_fault("cleanup-failed")
        self.tray.message("Cadent — cleanup unavailable",
                              f"Cleanup model failed to load: {detail[:160]} "
                              "Dictation continues raw; toggle cleanup to retry.",
                              QSystemTrayIcon.MessageIcon.Warning, 8_000)

    def _on_start(self) -> None:
        if self.tray.ledger.setup_unfinished and not self._wizard_wants_hotkey():
            self.tray.message(
                "Cadent — setup isn't finished",
                "Pick 'Finish setup…' from the tray menu to choose a speech "
                "model. Dictation is off until then.",
                QSystemTrayIcon.MessageIcon.Information, 6_000)
            return
        if self.config.paused:
            self.bridge.paused_press.emit()
            return
        log.debug("dictation start")
        self.mic_monitor.suspend()
        try:
            self.recorder.start()
        except Exception:
            log.exception("recorder failed to start")
            self.mic_monitor.resume()
            self.bridge.reported.emit(DictationReport(
                outcome="failed", detail="microphone unavailable"))
            return
        self._recording = True
        self._max_timer = threading.Timer(self.config.max_utterance_seconds,
                                          self._on_max_utterance)
        self._max_timer.daemon = True
        self._max_timer.start()
        self.bridge.started.emit()

    def _on_stop(self) -> None:
        if not self._recording:
            return
        self._end_recording()
        audio = self.recorder.stop()
        self.mic_monitor.resume()
        log.debug("dictation stop: %.1fs of audio", len(audio) / self.config.sample_rate)
        self.bridge.processing.emit()
        threading.Thread(target=self._process, args=(audio,), daemon=True).start()

    def _on_discard(self) -> None:
        if not self._recording:
            return
        log.debug("dictation discarded")
        self._end_recording()
        self.recorder.stop()
        self.mic_monitor.resume()
        self.bridge.discarded.emit()

    def _end_recording(self) -> None:
        self._recording = False
        if self._max_timer is not None:
            self._max_timer.cancel()
            self._max_timer = None

    def _on_max_utterance(self) -> None:
        if self._recording:
            log.debug("max utterance length reached; cutting off")
            self.bridge.max_utterance.emit()
            self._on_stop()

    def _process(self, audio) -> None:
        try:
            report = self.pipeline.process(audio)
        except Exception as exc:
            log.exception("pipeline crashed")
            report = DictationReport(outcome="failed", detail=str(exc))
        log.debug("dictation outcome=%s detail=%s", report.outcome, report.detail)
        self.bridge.reported.emit(report)

    def _handle_report(self, report: DictationReport) -> None:
        self._dropped_hotwords = report.dropped_hotwords
        if self.settings_window is not None:
            self.settings_window.ctx.dropped_hotwords = self._dropped_hotwords
            self.settings_window.vocabulary.refresh_budget_note()
        for notice in report.notices:
            self._toast_target = ("vocabulary", "")
            self.tray.message("Cadent", notice,
                                  QSystemTrayIcon.MessageIcon.Warning, 6_000)
        if (report.outcome == "fallback" and report.typing_failed
                and self.platform.capabilities.auto_learn_overrides):
            learned = learn_override(report.app_name, self.config.app_overrides)
            if learned is not None:
                self.store.set("app_overrides")
                self._toast_target = ("overrides", learned.process)
                self.tray.message(
                    "Cadent — learned",
                    f"Pasting into {learned.process} from now on "
                    "(typing failed there).",
                    QSystemTrayIcon.MessageIcon.Information, 6_000)
        if report.outcome in ("empty", "inserted", "fallback"):
            if self.overlay is not None:
                self.overlay.hide_overlay()
            words = len(report.text.split())
            self._tell_wizard(f"Inserted {words} word{'' if words == 1 else 's'}"
                              if words else "Nothing heard — try again")
            return
        if report.outcome == "not-ready":
            self._show_failure("Model loading")
            self.tray.message(
                "Cadent — not ready yet",
                "The speech model is still loading — try again in a moment.",
                QSystemTrayIcon.MessageIcon.Information, 5_000)
            return
        if report.outcome == "notify-only":
            self._show_failure("Not inserted")
            self._toast_target = None
            self.tray.message(
                "Cadent — nothing inserted",
                (report.detail or "This app can't receive synthetic input.")
                + " The transcript is in History.",
                QSystemTrayIcon.MessageIcon.Warning, 6_000)
            return
        if report.stt_crashed:
            self._stt = None
            self.tray.set_fault("engine-on-cpu")
            self._show_failure("Dictation failed")
            self.tray.message(
                "Cadent — speech engine crashed",
                "Nothing was transcribed. Restarting the speech engine on CPU…",
                QSystemTrayIcon.MessageIcon.Warning, 8_000)
            threading.Thread(target=self._rebuild_stt_on_cpu, daemon=True).start()
            return
        if not report.text:
            self._show_failure("Dictation failed")
            self.tray.message("Cadent — dictation failed",
                                  (report.detail or "unexpected error")[:200],
                                  QSystemTrayIcon.MessageIcon.Warning, 6_000)
            return
        self._show_failure("Insertion failed")
        where = "on your clipboard and in History" if report.on_clipboard else "in History"
        self.tray.message("Cadent — insertion failed",
                              f"The transcript is {where}.",
                              QSystemTrayIcon.MessageIcon.Warning, 6_000)

    def _show_failure(self, label: str) -> None:
        if self.overlay is not None:
            self.overlay.show_failure(label)
        else:
            self.tray.message("Cadent", label,
                              QSystemTrayIcon.MessageIcon.Warning, 6_000)

    def _on_paused_press(self) -> None:
        if self.overlay is not None:
            self.overlay.show_paused()

    def _on_max_utterance_toast(self) -> None:
        self.tray.message(
            "Cadent", f"Stopped at {self.config.max_utterance_seconds} s — "
            "transcribing what was captured.",
            QSystemTrayIcon.MessageIcon.Information, 5_000)

    def _needs_setup(self) -> bool:
        if self.config.setup_complete:
            return False
        return not hardware.any_speech_model_downloaded(cfg.MODELS_DIR)

    def _on_toast_clicked(self) -> None:
        target, self._toast_target = self._toast_target, None
        if target is None:
            return
        pane, process = target
        self._show_settings(pane)
        if pane == "overrides" and process and self.settings_window is not None:
            self.settings_window.overrides.select(process)

    def _handle_stt_failure(self, detail: str) -> None:
        self.tray.set_fault("model-failed")
        self.tray.message("Cadent — speech model failed to load",
                              detail[:200], QSystemTrayIcon.MessageIcon.Critical, 10_000)

    def _handle_stt_loaded(self) -> None:
        self.tray.set_fault("model-failed", False)
        self.tray.set_fault("engine-on-cpu", False)

    def _setup_tray(self) -> None:
        self.tray = Tray(on_toggle_cleanup=self._apply_cleanup,
                         on_toggle_pause=self._toggle_pause,
                         on_settings=self._show_settings,
                         on_history=self._show_history,
                         on_wizard=self._run_wizard,
                         on_gpu_download=self._on_gpu_download_clicked,
                         on_quit=self._quit,
                         on_message_clicked=self._on_toast_clicked)
        self.tray.set_cleanup(self.config.cleanup_mode)
        self.tray.set_paused(self.config.paused)
        self.tray.set_fault("config-unreadable", not self.store.readable)
        self.tray.show()
        self.bridge.tray_ink_changed.connect(self.tray.refresh)
        self.platform.desktop.watch_tray_ink(self.bridge.tray_ink_changed.emit)
        self.theme.changed.connect(self.tray.refresh)
        self.bridge.second_launch.connect(self._on_second_launch)
        self.platform.single_instance.serve_second_launch(
            self.bridge.second_launch.emit)

    def _on_second_launch(self) -> None:
        if not QSystemTrayIcon.isSystemTrayAvailable():
            self._show_settings()

    def _toggle_pause(self, checked: bool) -> None:
        self.store.set("paused", checked)
        if checked:
            self.recorder.stop()
            self._end_recording()
            if self.overlay is not None:
                self.overlay.hide_overlay()
        self.llm_lifecycle.set_wanted(self.config.cleanup_mode and not checked)
        self.tray.set_paused(checked)

    def _run_wizard(self) -> None:
        from .wizard import SetupWizard

        if self.wizard is not None and self.wizard.isVisible():
            self.wizard.raise_()
            self.wizard.activateWindow()
            return
        self.wizard = SetupWizard(self.store, self.overlay,
                                  devices=self._input_devices(),
                                  tokens=self.theme.tokens,
                                  mic_monitor=self.mic_monitor,
                                  install_gpu_pack=self._on_gpu_download_clicked)
        self.wizard.finished_setup.connect(self._on_wizard_finished)
        self.wizard.download_requested.connect(self._download_model_for_wizard)
        self.wizard.cancel_requested.connect(self._cancel_speech_download)
        self.wizard.show()

    def _start_permission_poll(self) -> None:
        if self.platform.capabilities.permission is None:
            return
        self._permission_timer = QTimer()
        self._permission_timer.setInterval(2000)
        self._permission_timer.timeout.connect(self._poll_permission)
        self._permission_timer.start()
        self._poll_permission()

    def _poll_permission(self) -> None:
        granted = self.platform.focused_app.permission_granted()
        self.tray.set_fault("permission-needed", not granted)
        if self.settings_window is not None:
            self.settings_window.set_permission_missing(not granted)
        if self.wizard is not None:
            self.wizard.set_permission_granted(granted)
        if granted and self._permission_granted is False:
            log.info("permission granted; restarting the hotkey listener")
            self._restart_ptt()
        self._permission_granted = granted

    def _wizard_wants_hotkey(self) -> bool:
        from .wizard import HOTKEY

        return (self.wizard is not None and self.wizard.isVisible()
                and self.wizard.page == HOTKEY)

    def _tell_wizard(self, state: str) -> None:
        if self.wizard is not None and self.wizard.isVisible():
            self.wizard.report_pill_state(state)

    def _download_model_for_wizard(self, model: str) -> None:
        self.store.set("stt_engine", settings_logic.engine_for_model(model))
        self.store.set("stt_model", model)
        self._download_speech_model()

    def _cancel_speech_download(self) -> None:
        download = self._downloads.get(SPEECH_MODEL)
        if download is not None:
            download.cancel()
            return
        self._on_speech_load_done(CANCELLED, "")

    def _download_speech_model(self) -> None:
        superseded = self._downloads.get(SPEECH_MODEL)
        if superseded is not None:
            superseded.cancel()
        self._stt = None
        download = self._register(SPEECH_MODEL)
        threading.Thread(target=self._load_stt_and_report, args=(download,),
                         daemon=True).start()

    def _load_stt_and_report(self,
                             download: downloads.Download | None = None) -> None:
        superseded = False
        try:
            outcome = self._load_stt(download)
        finally:
            if download is not None:
                superseded = self._downloads.get(SPEECH_MODEL) is not download
                self._release(SPEECH_MODEL, download)
        if superseded and outcome == CANCELLED:
            return
        detail = "" if outcome == LOADED else "see the tray notification"
        self.bridge.speech_load_done.emit(outcome, detail)

    def _on_speech_load_done(self, outcome: str, detail: str) -> None:
        for surface in self._speech_surfaces():
            if outcome == CANCELLED:
                surface.mark_download_cancelled()
            else:
                surface.mark_download_finished(outcome == LOADED, detail)

    def _on_wizard_finished(self, completed: bool) -> None:
        self.tray.set_fault("setup-unfinished", not completed)
        if not completed:
            return
        self.store.set("setup_complete", True)
        if self._stt is None:
            threading.Thread(target=self._load_stt, daemon=True).start()
        if self.config.cleanup_mode and not self.config.paused:
            self.llm_lifecycle.set_wanted(True)

    def _input_devices(self) -> list[str]:
        try:
            return sorted({d["name"] for d in Recorder.list_devices()})
        except Exception:
            return []

    def _show_history(self) -> None:
        self.history_window = HistoryWindow(self.history)
        self.history_window.show()

    def _capture_keys(self, on_event) -> Callable[[], None]:
        self.ptt.capture(on_event)
        return self.ptt.release_capture

    def _show_settings(self, pane: str | None = None) -> None:
        if self.settings_window is None or not self.settings_window.isVisible():
            self.settings_window = SettingsWindow(
                self.store, tokens=self.theme.tokens,
                devices=self._input_devices(), history=self.history,
                high_contrast=self.theme.high_contrast,
                mic_monitor=self.mic_monitor,
                capture_keys=self._capture_keys)
            self.settings_window.applied.connect(self._on_setting_applied)
            self.settings_window.theme_requested.connect(self._on_theme_preference)
            self.settings_window.wizard_requested.connect(self._run_wizard)
            self.settings_window.move_overlay_requested.connect(self._move_overlay)
            self.settings_window.model_download_requested.connect(
                self._download_speech_model)
            self.settings_window.model_download_cancel_requested.connect(
                self._cancel_speech_download)
            self.settings_window.ctx.dropped_hotwords = self._dropped_hotwords
            self.settings_window.pause_requested.connect(self._toggle_pause)
            self.settings_window.quit_requested.connect(self._quit)
            self.settings_window.show()
            if SPEECH_MODEL in self._downloads:
                self.settings_window.speech.mark_download_started()
        else:
            self.settings_window.raise_()
            self.settings_window.activateWindow()
        if pane is not None:
            self.settings_window.show_pane(pane)

    def _on_setting_applied(self, field: str) -> None:
        if field == "cleanup_mode":
            self._apply_cleanup(self.config.cleanup_mode)
        elif field == "history_retention_days":
            self.history.prune(self.config.history_retention_days)
        elif field == "autostart":
            self.platform.autostart.set_enabled(self.config.autostart)
        elif field == "show_overlay" and self.overlay is not None:
            self.overlay.set_show_activity(self.config.show_overlay)

        engine = settings_logic.engine_for(field)
        if engine == "mic":
            self.recorder.device = self.config.input_device
        elif engine == "hotkeys":
            self._restart_ptt()
        elif engine == "stt":
            self._download_speech_model()
        elif engine == "llm":
            self.cleaner.model_path = self.config.llm_model_path
            self.cleaner.max_tokens = self.config.llm_max_tokens
            self.cleaner.wanted_runtime = self.config.llm_runtime
            self.llm_lifecycle.set_wanted(self.config.cleanup_mode
                                          and not self.config.paused)
        self.tray.refresh()

    def _on_theme_preference(self, preference: str) -> None:
        self.theme.set_preference(preference)
        self._on_theme_changed()

    def _on_theme_changed(self) -> None:
        if self.overlay is not None:
            self.overlay.set_tokens(self.theme.tokens)
        if self.settings_window is not None:
            self.settings_window.general.set_high_contrast(
                self.theme.high_contrast)

    def _move_overlay(self) -> None:
        from .overlay_move import MoveOverlayDialog

        MoveOverlayDialog(self.store, self.theme.tokens,
                          parent=self.settings_window).exec()

    def _quit(self) -> None:
        self.store.flush()
        self.qt.quit()

    def run(self) -> int:
        self.ptt.start()
        try:
            return self.qt.exec()
        finally:
            self.store.flush()
            self.ptt.stop()
            self.platform.desktop.stop_watching_tray_ink()
