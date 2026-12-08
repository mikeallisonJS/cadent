"""The download wiring in app.py (#114, #115).

`CadentApp.__init__` builds a QApplication, a tray icon, an overlay and a
keyboard hook — none of which a test of "what happens when a download is
cancelled" has any use for. The methods under test read a handful of
attributes between them, so the object is built without running `__init__` and
given exactly those. The narrowness is the point: if one of these methods grows
a dependency, this file says so by failing to build.
"""

import threading
import types

import pytest

from cadent import app as app_mod
from cadent import stt
from cadent.config import Config
from cadent.download_registry import DownloadRegistry
from cadent.downloads import Progress


class Sig:
    """A bridge signal, recorded rather than delivered."""

    def __init__(self) -> None:
        self.emitted: list[tuple] = []

    def emit(self, *args) -> None:
        self.emitted.append(args)


class FakeTray:
    def __init__(self) -> None:
        self.messages: list[str] = []
        self.shown: list[tuple] = []

    def message(self, title, body, *_rest) -> None:
        self.messages.append(title)

    def set_download(self, what, progress=None) -> None:
        self.shown.append((what, progress))


class FakeSurface:
    """A wizard model page or a Settings ▸ Speech pane.

    They are one interface on purpose (#115): whatever the app has to say about
    a speech download, it says the same way to whichever of them is on screen.
    """

    def __init__(self) -> None:
        self.cancelled = 0
        self.started = 0
        self.finished: list[tuple] = []
        self.readings: list[Progress] = []

    def mark_download_started(self) -> None:
        self.started += 1

    def mark_download_cancelled(self) -> None:
        self.cancelled += 1

    def mark_download_finished(self, ok, detail="") -> None:
        self.finished.append((ok, detail))

    def report_progress(self, reading) -> None:
        self.readings.append(reading)

    def isVisible(self) -> bool:  # noqa: N802
        return True


class FakeSettingsWindow:
    """Only the part app.py reaches for: the pane behind `.speech`."""

    def __init__(self) -> None:
        self.speech = FakeSurface()

    def isVisible(self) -> bool:  # noqa: N802
        return True


FakeWizard = FakeSurface


class Deferred:
    """A `threading.Thread` stand-in that captures the worker instead of
    running it.

    The races these tests are about all live in the window between a request
    being registered and its fetch beginning. A real thread makes that window
    a matter of luck; holding the worker makes it a matter of when the test
    says so.
    """

    def __init__(self) -> None:
        self.workers: list = []

    def __call__(self, target=None, args=(), daemon=False, **_kwargs):
        self.workers.append(lambda: target(*args))
        return types.SimpleNamespace(start=lambda: None)

    def run_one(self) -> None:
        self.workers.pop(0)()

    def run_all(self) -> None:
        while self.workers:
            self.run_one()


@pytest.fixture
def deferred(monkeypatch):
    stub = Deferred()
    monkeypatch.setattr(threading, "Thread", stub)
    return stub


@pytest.fixture
def app():
    instance = app_mod.CadentApp.__new__(app_mod.CadentApp)
    instance.config = Config()
    instance.tray = FakeTray()
    instance.bridge = types.SimpleNamespace(
        toast=types.SimpleNamespace(emit=instance._show_toast),
        stt_failed=Sig(), stt_loaded=Sig(), gpu_offer=Sig(),
        speech_load_done=Sig(), download_started=Sig(),
        download_progress=Sig(), download_finished=Sig())
    instance._served = None
    instance._stt_lock = threading.Lock()
    instance._downloads = DownloadRegistry(
        instance.bridge.download_progress.emit,
        instance.bridge.download_started.emit,
        instance.bridge.download_finished.emit)
    instance._toast_lock = threading.Lock()
    instance.wizard = None
    instance.settings_window = None
    return instance


def no_model_on_disk(*_args, **_kwargs):
    raise OSError("model is not cached locally")


def test_a_cancelled_speech_download_is_not_a_failure(app, monkeypatch):
    """No amber, no Critical toast, no "the speech model failed to load". The
    user asked for this. Routing a cancel through the failure path would put a
    fault on the tray for doing what you were told."""
    def cancel_partway(_model, download):
        download.cancel()
        download.raise_if_cancelled()

    monkeypatch.setattr(app_mod, "make_engine", no_model_on_disk)
    monkeypatch.setattr(stt, "prefetch", cancel_partway)

    assert app._load_stt() == app_mod.LoadOutcome.CANCELLED
    assert app.bridge.stt_failed.emitted == []
    assert app._stt is None


def test_a_load_that_really_failed_still_says_so(app, monkeypatch):
    """The other half of the same branch: nothing about #114 makes a broken
    model quieter."""
    monkeypatch.setattr(app_mod, "make_engine", no_model_on_disk)
    monkeypatch.setattr(stt, "prefetch", lambda *_a: True)

    assert app._load_stt() == app_mod.LoadOutcome.FAILED
    assert app.bridge.stt_failed.emitted != []


def test_a_prefetch_that_cannot_run_leaves_the_download_to_the_engine(app, monkeypatch):
    """An unknown repo, or a metadata call that fails where the download would
    have worked. Losing the progress bar is a far smaller failure than refusing
    to set the machine up, so the engine's own silent download still runs."""
    attempts = []

    def loads_once_the_weights_arrive(*_args, **kwargs):
        attempts.append(kwargs.get("local_files_only", False))
        if kwargs.get("local_files_only"):
            raise OSError("model is not cached locally")
        return types.SimpleNamespace(device="cpu")

    def unavailable(*_args):
        raise RuntimeError("could not reach the hub")

    monkeypatch.setattr(app_mod, "make_engine", loads_once_the_weights_arrive)
    monkeypatch.setattr(stt, "prefetch", unavailable)

    assert app._load_stt() == app_mod.LoadOutcome.LOADED
    assert app._stt is not None
    assert attempts == [True, False]


def test_the_download_stays_cancellable_right_through_the_load(app, monkeypatch):
    """The engine's own loader picks up anything the prefetch missed, and it
    hardcodes its progress bar off, so that stretch cannot be watched or
    stopped. It still has to be *registered*: an empty register is what would
    let the wizard's Cancel report a cancellation nobody performed, which is
    the whole of #114."""
    registered = []

    def note_the_register(*_args, **kwargs):
        registered.append(app_mod.SPEECH_MODEL in app._downloads)
        if kwargs.get("local_files_only"):
            raise OSError("model is not cached locally")
        return types.SimpleNamespace(device="cpu")

    monkeypatch.setattr(app_mod, "make_engine", note_the_register)
    monkeypatch.setattr(stt, "prefetch", lambda *_a: True)

    app._load_stt()

    assert registered == [False, True]


def test_a_cancel_during_the_load_is_not_reported_as_a_cancellation(app, monkeypatch):
    """The bytes were already spent and the model is on disk. Saying "loaded"
    is the truth; saying "cancelled" while handing over a working model is the
    contradiction #114 objects to."""
    def load_after_a_cancel(*_args, **kwargs):
        if kwargs.get("local_files_only"):
            raise OSError("model is not cached locally")
        app._cancel_speech_download()
        return types.SimpleNamespace(device="cpu")

    app.wizard = FakeWizard()
    monkeypatch.setattr(app_mod, "make_engine", load_after_a_cancel)
    monkeypatch.setattr(stt, "prefetch", lambda *_a: True)

    assert app._load_stt() == app_mod.LoadOutcome.LOADED
    assert app.wizard.cancelled == 0


def test_the_wizards_cancel_stops_the_speech_download(app):
    app.wizard = FakeWizard()
    with app._downloads.watching(app_mod.SPEECH_MODEL) as download:
        app._cancel_speech_download()
        assert download.cancelled is True
    assert app.wizard.cancelled == 0


def test_the_wizards_cancel_leaves_a_cleanup_download_alone(app):
    """The wizard has one bar, for the one download it started. Cancelling
    whatever happens to be running is a different bug from the one #114 fixed.
    """
    app.wizard = FakeWizard()
    with app._downloads.watching(app_mod.CLEANUP_MODEL) as cleanup:
        app._cancel_speech_download()
        assert cleanup.cancelled is False


def test_a_cancel_with_nothing_left_to_stop_still_answers_the_wizard(app):
    """The fetch can finish between the click and the slot. Without this the
    page sits on "Cancelling…" waiting for a confirmation that never comes."""
    app.wizard = FakeWizard()

    app._cancel_speech_download()

    assert app.wizard.cancelled == 1


def test_a_watched_download_reports_to_the_bridge_and_then_stops(app):
    with app._downloads.watching(app_mod.SPEECH_MODEL) as download:
        download.expect(100)
        download.credit(50)

    assert app.bridge.download_progress.emitted == \
        [(app_mod.SPEECH_MODEL, Progress(50, 100))]
    assert app.bridge.download_finished.emitted == [(app_mod.SPEECH_MODEL,)]
    assert len(app._downloads) == 0


def test_a_watched_download_lets_go_even_when_it_throws(app):
    with pytest.raises(RuntimeError), app._downloads.watching(app_mod.SPEECH_MODEL):
        raise RuntimeError("the hub went away")

    assert len(app._downloads) == 0
    assert app.bridge.download_finished.emitted == [(app_mod.SPEECH_MODEL,)]


def test_the_tray_names_the_download_and_then_goes_quiet(app):
    app._on_download_progress(app_mod.SPEECH_MODEL, Progress(1, 4))
    app._on_download_finished(app_mod.SPEECH_MODEL)

    assert app.tray.shown == \
        [(app_mod.SPEECH_MODEL, Progress(1, 4)), (None, None)]


def test_only_the_speech_download_paints_the_wizards_bar(app):
    app.wizard = FakeWizard()

    app._on_download_progress(app_mod.CLEANUP_MODEL, Progress(1, 4))
    app._on_download_progress(app_mod.SPEECH_MODEL, Progress(2, 4))

    assert app.wizard.readings == [Progress(2, 4)]


def test_a_cancelled_load_tells_the_wizard_so_rather_than_that_it_failed(app):
    app.wizard = FakeWizard()

    app._on_speech_load_done(app_mod.LoadOutcome.CANCELLED, "")

    assert app.wizard.cancelled == 1
    assert app.wizard.finished == []


def test_settings_is_told_when_a_speech_download_begins(app):
    """The pane never asked for this one: picking a model from its own list
    sets a fetch off several layers down. Assuming it from the first byte would
    leave the window blank for however long `model_info` takes."""
    app.settings_window = FakeSettingsWindow()

    with app._downloads.watching(app_mod.SPEECH_MODEL):
        pass

    assert app.bridge.download_started.emitted == [(app_mod.SPEECH_MODEL,)]


def test_both_surfaces_paint_the_same_speech_download(app):
    """Setup and Settings are one feature with one answer — a download you can
    watch in the wizard and not in Settings is the gap #115 leaves behind."""
    app.wizard = FakeWizard()
    app.settings_window = FakeSettingsWindow()

    app._on_download_progress(app_mod.SPEECH_MODEL, Progress(2, 4))

    assert app.wizard.readings == [Progress(2, 4)]
    assert app.settings_window.speech.readings == [Progress(2, 4)]


def test_a_cleanup_download_paints_neither_of_them(app):
    app.wizard = FakeWizard()
    app.settings_window = FakeSettingsWindow()

    app._on_download_progress(app_mod.CLEANUP_MODEL, Progress(1, 4))
    app._on_download_started(app_mod.CLEANUP_MODEL)

    assert app.wizard.readings == []
    assert app.settings_window.speech.readings == []
    assert app.settings_window.speech.started == 0


def test_a_speech_download_beginning_reaches_settings_only(app):
    """The wizard sets its own state the moment its button is clicked, so
    telling it again would be a second start for one download."""
    app.wizard = FakeWizard()
    app.settings_window = FakeSettingsWindow()

    app._on_download_started(app_mod.SPEECH_MODEL)

    assert app.settings_window.speech.started == 1
    assert app.wizard.readings == []


def test_settings_cancel_reaches_the_same_fetch_the_wizards_does(app):
    app.settings_window = FakeSettingsWindow()
    with app._downloads.watching(app_mod.SPEECH_MODEL) as download:
        app._cancel_speech_download()
        assert download.cancelled is True
    assert app.settings_window.speech.cancelled == 0


def test_a_cancel_with_nothing_left_to_stop_answers_settings_too(app):
    app.settings_window = FakeSettingsWindow()

    app._cancel_speech_download()

    assert app.settings_window.speech.cancelled == 1


def test_a_cancel_before_the_fetch_begins_still_stops_it(app, deferred, monkeypatch):
    """The window between the request and the first byte is a `make_engine`
    probe wide. A Cancel landing in it used to find an empty register, tell
    both surfaces the download was cancelled, and let the fetch run on
    regardless — #114's defect with a smaller window."""
    fetched = []

    def prefetch(_model, download):
        download.raise_if_cancelled()
        fetched.append(download)

    monkeypatch.setattr(app_mod, "make_engine", no_model_on_disk)
    monkeypatch.setattr(stt, "prefetch", prefetch)

    app._download_speech_model()
    app._cancel_speech_download()
    deferred.run_all()

    assert fetched == []
    assert [o for o, _detail in app.bridge.speech_load_done.emitted] \
        == [app_mod.LoadOutcome.CANCELLED]


def test_a_finishing_worker_does_not_evict_its_replacement(app):
    """An unconditional pop is how the first of two requests used to take the
    second one's handle with it, leaving the next Cancel reaching nothing and
    reporting a cancellation for a download that was still running."""
    first = app._downloads.register(app_mod.SPEECH_MODEL)
    second = app._downloads.register(app_mod.SPEECH_MODEL)

    app._downloads.release_if_current(app_mod.SPEECH_MODEL, first)

    assert app._downloads.get(app_mod.SPEECH_MODEL) is second


def test_a_new_request_supersedes_the_one_already_running(app, deferred):
    """`_load_stt` holds the engine lock for the whole download, so queueing
    the second pick behind the first would leave the pane stuck on a fetch
    nobody wants any more."""
    app._download_speech_model()
    first = app._downloads.get(app_mod.SPEECH_MODEL)

    app._download_speech_model()

    assert first.cancelled is True
    assert app._downloads.get(app_mod.SPEECH_MODEL) is not first


def test_a_superseded_request_leaves_the_surfaces_to_the_one_that_took_over(
        app, deferred, monkeypatch):
    """It was cancelled because the user picked something else, not because
    anyone asked for nothing. "Download cancelled." on a pane that is about to
    say "Downloading…" reads as the new pick having failed."""
    def superseded_partway(_model, download):
        app._download_speech_model()
        download.raise_if_cancelled()

    monkeypatch.setattr(app_mod, "make_engine", no_model_on_disk)
    monkeypatch.setattr(stt, "prefetch", superseded_partway)

    app._download_speech_model()
    deferred.run_one()

    assert app.bridge.speech_load_done.emitted == []


def built_for(model):
    return types.SimpleNamespace(device="cpu", model=model)


def test_a_load_overtaken_by_a_new_pick_does_not_stand_in_for_it(
        app, deferred, monkeypatch):
    """Cancelling stops a fetch, not a load already under way. The first pick
    used to finish its load after the second pick had cleared the slot, take
    it, and leave the second worker finding an engine there and calling that
    loaded — config.json naming one model while another one transcribed."""
    def make_engine(_engine, model, _device, local_files_only=False):
        if model == "first":
            app.config.stt_model = "second"
            app._download_speech_model()
        return built_for(model)

    monkeypatch.setattr(app_mod, "make_engine", make_engine)
    app.config.stt_model = "first"

    app._download_speech_model()
    deferred.run_all()

    assert app._stt.model == "second"
    assert [o for o, _detail in app.bridge.speech_load_done.emitted] \
        == [app_mod.LoadOutcome.LOADED]


def test_an_engine_left_over_from_an_earlier_pick_is_not_kept(app, monkeypatch):
    """The slot is cleared on the UI thread, outside the lock, so a load that
    finished a moment earlier can still be sitting in it. What it was built
    for decides, not whether it is there."""
    monkeypatch.setattr(app_mod, "make_engine",
                        lambda _e, model, _d, **_kw: built_for(model))
    app.config.stt_model = "first"
    app._load_stt()

    app.config.stt_model = "second"

    assert app._load_stt() == app_mod.LoadOutcome.LOADED
    assert app._stt.model == "second"


def test_a_load_with_no_handle_leaves_the_download_to_a_request_that_has_one(
        app, deferred, monkeypatch):
    """The startup preload registers only once its probe has missed. A pick
    made during that probe has registered already, and used to be evicted:
    the old model downloaded while the new one waited, and Cancel stopped the
    wrong fetch."""
    fetched = []

    def make_engine(_engine, model, _device, local_files_only=False):
        if local_files_only:
            if model == "first":
                app.config.stt_model = "second"
                app._download_speech_model()
            raise OSError("model is not cached locally")
        return built_for(model)

    monkeypatch.setattr(app_mod, "make_engine", make_engine)
    monkeypatch.setattr(stt, "prefetch",
                        lambda model, download: fetched.append((model, download)))
    app.config.stt_model = "first"

    assert app._load_stt() == app_mod.LoadOutcome.SUPERSEDED
    handle = app._downloads.get(app_mod.SPEECH_MODEL)
    deferred.run_all()

    assert fetched == [("second", handle)]
    assert app._stt.model == "second"
    assert app.tray.messages.count("Cadent — one-time model download") == 1


def test_a_superseded_load_that_fails_is_not_reported(app, deferred, monkeypatch):
    """A failure belongs to the model that failed. Reported after the user
    moved on, it put a fault on the tray over a model that loaded fine."""
    def make_engine(_engine, model, _device, local_files_only=False):
        if model == "first":
            if local_files_only:
                raise OSError("model is not cached locally")
            app.config.stt_model = "second"
            app._download_speech_model()
            raise RuntimeError("first could not load")
        return built_for(model)

    monkeypatch.setattr(app_mod, "make_engine", make_engine)
    monkeypatch.setattr(stt, "prefetch", lambda *_a: True)
    app.config.stt_model = "first"

    app._download_speech_model()
    deferred.run_all()

    assert app.bridge.stt_failed.emitted == []
    assert app._stt.model == "second"
    assert [o for o, _detail in app.bridge.speech_load_done.emitted] \
        == [app_mod.LoadOutcome.LOADED]


def test_a_model_loaded_from_disk_clears_an_earlier_failure(app, monkeypatch):
    """Only the download path used to say the engine came up, so a failed
    model followed by one already on disk left the fault standing."""
    monkeypatch.setattr(app_mod, "make_engine",
                        lambda _e, model, _d, **_kw: built_for(model))
    assert app._load_stt() == app_mod.LoadOutcome.LOADED
    assert app.bridge.stt_loaded.emitted == [()]


def test_the_engine_is_kept_while_the_config_still_asks_for_it(app, monkeypatch):
    built = []
    monkeypatch.setattr(app_mod, "make_engine",
                        lambda _e, model, _d, **_kw: built.append(model) or built_for(model))
    app._load_stt()
    app._load_stt()
    assert len(built) == 1


def test_a_cancel_the_user_actually_asked_for_is_still_reported(app, deferred,
                                                                monkeypatch):
    """The other half of that branch: nothing about superseding makes a real
    cancellation quieter."""
    def cancel_partway(_model, download):
        download.cancel()
        download.raise_if_cancelled()

    monkeypatch.setattr(app_mod, "make_engine", no_model_on_disk)
    monkeypatch.setattr(stt, "prefetch", cancel_partway)

    app._download_speech_model()
    deferred.run_all()

    assert [o for o, _detail in app.bridge.speech_load_done.emitted] \
        == [app_mod.LoadOutcome.CANCELLED]
    assert len(app._downloads) == 0


def test_a_hidden_surface_is_told_nothing(app):
    """Both surfaces outlive their windows — `self.wizard` is never cleared —
    and painting a closed one is a state that reappears on the next open."""
    app.wizard = FakeWizard()
    app.wizard.isVisible = lambda: False

    app._on_download_progress(app_mod.SPEECH_MODEL, Progress(2, 4))
    app._on_speech_load_done(app_mod.LoadOutcome.LOADED, "")

    assert app.wizard.readings == []
    assert app.wizard.finished == []


def test_a_failure_with_no_overlay_goes_to_the_trays_message(app):
    app.overlay = None
    app._show_failure("Dictation failed")
    assert app.tray.messages == ["Cadent"]


def test_a_failure_with_an_overlay_stays_on_the_pill(app):
    shown = []
    app.overlay = types.SimpleNamespace(show_failure=shown.append)
    app._show_failure("Dictation failed")
    assert shown == ["Dictation failed"]
    assert app.tray.messages == []


def test_the_permission_fault_follows_the_grant_with_no_window_open(
        app, monkeypatch):
    """Granting Accessibility with no Settings window open must clear the
    tray fault; revoking it must raise it again."""
    from conftest import pin_darwin_ui_platform

    from cadent.tray import TrayLedger

    plat = pin_darwin_ui_platform(monkeypatch, granted=False)
    ledger = TrayLedger()
    app.platform = plat
    app.tray = types.SimpleNamespace(set_fault=ledger.set_fault)
    app.ptt = types.SimpleNamespace(stop=lambda: None, start=lambda: None)
    app._make_ptt = lambda: app.ptt
    app._poll_permission()
    assert ledger.concerns() == ["permission needed"]
    plat.focused_app.granted = True
    app._poll_permission()
    assert ledger.concerns() == []


def test_an_unknown_absent_cleanup_model_raises_the_named_error_here(app, tmp_path):
    """Not Cleaner.load's bare "cleanup model not found": the message has to
    tell the user what to do about a file Cadent has no way to fetch."""
    app.config.llm_model_path = str(tmp_path / "my-own-model.gguf")

    with pytest.raises(FileNotFoundError, match="my-own-model.gguf.*isn't a model"):
        app._ensure_llm_model()


def test_a_cancelled_load_whose_download_was_replaced_is_not_reported(app, monkeypatch):
    app.wizard = FakeWizard()
    reported = []
    app.bridge.speech_load_done = Sig()
    app.bridge.speech_load_done.emit = lambda *a: reported.append(a)
    download = app._downloads.register(app_mod.SPEECH_MODEL)

    def replaced_after_the_outcome(_download):
        download.cancel()
        app._downloads.register(app_mod.SPEECH_MODEL)
        return app_mod.LoadOutcome.CANCELLED

    monkeypatch.setattr(app, "_load_stt", replaced_after_the_outcome)
    app._load_stt_and_report(download)

    assert reported == []


def test_a_cancelled_load_whose_download_is_still_current_is_reported(app, monkeypatch):
    reported = []
    app.bridge.speech_load_done = Sig()
    app.bridge.speech_load_done.emit = lambda *a: reported.append(a)
    download = app._downloads.register(app_mod.SPEECH_MODEL)
    monkeypatch.setattr(app, "_load_stt",
                        lambda _d: app_mod.LoadOutcome.CANCELLED)

    app._load_stt_and_report(download)

    assert reported == [(app_mod.LoadOutcome.CANCELLED, "see the tray notification")]
