"""Dictation pipeline: transcribe → persist → snippets → vocab → cleanup →
inject → report.

The M1 primary test seam. Everything is constructor-injected: the STT engine
(via a supplier, since it lazy-loads), the injector, the history store, and
the cleaner. The raw transcript is persisted before anything can touch it; a
whole-utterance snippet match inserts its replacement verbatim and skips both
correction and cleanup; otherwise vocabulary correction runs either way, and
with cleanup on the cleaner then gets a chance — under the charter safety
contract, any cleanup failure silently inserts what it had.
"""

from __future__ import annotations

import logging
from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path
from typing import Literal

import numpy as np

from . import snippets, vocabulary
from .inject import InjectionOutcome
from .stt import SttEngine

log = logging.getLogger(__name__)

Outcome = InjectionOutcome | Literal["empty", "not-ready"]


@dataclass
class DictationReport:
    text: str = ""
    outcome: Outcome = "empty"
    on_clipboard: bool = False
    detail: str = ""
    snippet_expanded: bool = False
    stt_crashed: bool = False
    app_name: str = ""
    typing_failed: bool = False
    notices: list[str] = field(default_factory=list)
    dropped_hotwords: list[str] = field(default_factory=list)


class Pipeline:
    def __init__(self, stt_supplier: Callable[[], SttEngine | None],
                 injector, history, sample_rate: int = 16_000,
                 history_enabled: bool = True,
                 snippets_path: Path | None = None,
                 cleaner=None,
                 cleanup_supplier: Callable[[], bool] | None = None,
                 vocab_path: Path | None = None,
                 vocab_threshold: float = 0.85,
                 vocab_threshold_short: float = 0.90,
                 on_cleanup_start: Callable[[], None] | None = None,
                 mic_zero_hint: str | None = None) -> None:
        self.stt_supplier = stt_supplier
        self.injector = injector
        self.history = history
        self.sample_rate = sample_rate
        self.history_enabled = history_enabled
        self.snippets_path = snippets_path
        self.cleaner = cleaner
        self.cleanup_supplier = cleanup_supplier
        self.vocab_path = vocab_path
        self.vocab_threshold = vocab_threshold
        self.vocab_threshold_short = vocab_threshold_short
        self.on_cleanup_start = on_cleanup_start
        self.mic_zero_hint = mic_zero_hint

    def process(self, audio) -> DictationReport:
        if audio is None or len(audio) == 0:
            return DictationReport()
        if self.mic_zero_hint and not np.asarray(audio).any():
            return DictationReport(outcome="failed", detail=self.mic_zero_hint)

        engine = self.stt_supplier()
        if engine is None:
            return DictationReport(outcome="not-ready",
                                   detail="speech model is still loading")

        notices: list[str] = []
        terms = self._load_vocabulary(notices)
        hotwords, dropped = self._pack_hotwords(engine, terms)

        try:
            raw = engine.transcribe(audio, self.sample_rate, hotwords=hotwords)
        except Exception as exc:
            log.exception("STT engine crashed during transcription")
            return DictationReport(outcome="failed", stt_crashed=True, detail=str(exc))
        if not raw:
            return DictationReport()

        app_name = self.injector.focused_app_name()
        cleanup = (self.cleanup_supplier()
                   if self.cleanup_supplier is not None else False)

        row_id = self._persist_raw(raw, len(audio) / self.sample_rate, app_name, cleanup)
        text, expanded = self._expand_snippet(raw, notices)
        if not expanded:
            text = self._correct(text, terms)
            text = self._clean_or_passthrough(text, cleanup)
        self._record_cleaned(row_id, raw, text)

        try:
            result = self.injector.insert(text, app_name)
        except Exception as exc:
            result = self.injector.last_resort(text)
            result.detail = result.detail or str(exc)

        if row_id is not None:
            self.history.set_outcome(row_id, result.outcome)

        return DictationReport(text=text, outcome=result.outcome,
                               on_clipboard=result.on_clipboard, detail=result.detail,
                               snippet_expanded=expanded, notices=notices,
                               app_name=app_name,
                               typing_failed=result.typing_failed,
                               dropped_hotwords=dropped)

    def _load_vocabulary(self, notices: list[str]) -> list[vocabulary.Term]:
        if self.vocab_path is None:
            return []
        terms, warning = vocabulary.load(self.vocab_path)
        if warning:
            log.warning(warning)
            notices.append(warning)
        return terms

    def _pack_hotwords(self, engine: SttEngine,
                       terms: list[vocabulary.Term]) -> tuple[str | None, list[str]]:
        if self.vocab_path is None or not engine.supports_hotwords:
            return None, []
        hotwords, dropped = vocabulary.pack_hotwords(terms, engine.count_tokens)
        if dropped:
            log.warning("vocabulary over the hotwords budget; dropped: %s",
                        ", ".join(dropped))
        return hotwords, dropped

    def _persist_raw(self, raw: str, duration: float, app_name: str,
                     cleanup: bool) -> int | None:
        if not self.history_enabled:
            return None
        return self.history.add(raw, None, duration, app_name,
                                "flow" if cleanup else "raw")

    def _expand_snippet(self, raw: str, notices: list[str]) -> tuple[str, bool]:
        if self.snippets_path is None:
            return raw, False
        table, warning = snippets.load(self.snippets_path)
        if warning:
            log.warning(warning)
            notices.append(warning)
        replacement = snippets.match(table, raw)
        if replacement is None:
            return raw, False
        return replacement, True

    def _correct(self, text: str, terms: list[vocabulary.Term]) -> str:
        if not terms:
            return text
        return vocabulary.correct(text, terms, self.vocab_threshold,
                                  self.vocab_threshold_short)

    def _clean_or_passthrough(self, text: str, cleanup: bool) -> str:
        if not cleanup or self.cleaner is None:
            return text
        try:
            if self.on_cleanup_start is not None:
                self.on_cleanup_start()
            return self.cleaner.clean(text)
        except Exception:
            log.exception("cleanup crashed; inserting uncleaned text")
            return text

    def _record_cleaned(self, row_id: int | None, raw: str, text: str) -> None:
        if text != raw and row_id is not None:
            self.history.set_cleaned(row_id, text)
