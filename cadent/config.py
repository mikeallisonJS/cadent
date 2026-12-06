"""Configuration: the shape of config.json and the tolerant parse into it.

`Config` is a plain dataclass and the app's running truth — subsystems hold
references *into* it (the injector shares the very same `app_overrides` list).
The file is its projection, and `config_store.ConfigStore` owns every byte of
I/O: this module never reads or writes a file. That split is what lets a write
be a per-key delta instead of a whole-file rewrite that erases hand edits.
"""

from __future__ import annotations

from dataclasses import asdict, dataclass, field, fields, replace
from pathlib import Path

from platformdirs import user_data_dir

from .chord import parse_combo

APP_NAME = "Cadent"
DATA_DIR = Path(user_data_dir(APP_NAME, appauthor=False))
CONFIG_PATH = DATA_DIR / "config.json"
VOCAB_PATH = DATA_DIR / "vocabulary.json"
SNIPPETS_PATH = DATA_DIR / "snippets.json"
DB_PATH = DATA_DIR / "history.db"
MODELS_DIR = DATA_DIR / "models"
CUDA_DIR = DATA_DIR / "cuda"

INJECTION_STRATEGIES = {"type", "clipboard", "clipboard-no-restore", "notify-only"}

_STRATEGY_ALIASES = {"sendinput": "type"}


def canonical_strategy(strategy: str) -> str:
    """The current spelling of an injection strategy, aliases resolved."""
    return _STRATEGY_ALIASES.get(strategy, strategy)

STT_ENGINES = ("faster-whisper", "parakeet")
STT_RUNTIMES: dict[str, tuple[str, ...]] = {
    "faster-whisper": ("auto", "cuda", "cpu"),
    "parakeet": ("auto", "directml", "cuda", "cpu"),
}

LLM_RUNTIMES = ("auto", "cpu")

NO_CHORD = ""


PLATFORM_PASTE_CHORD = ""
WHOLE_UTTERANCE = 0
COLD_NOTEPAD_SETTLE_MS = 500


@dataclass
class AppOverride:
    """Per-app injection override (see docs/agents + M1 spec)."""

    process: str
    strategy: str = "clipboard"
    paste_chord: str = PLATFORM_PASTE_CHORD
    chunk_size: int = WHOLE_UTTERANCE
    chunk_delay_ms: int = 0
    settle_delay_ms: int = 150
    restore_clipboard: bool = True
    learned: bool = False

    @property
    def base_strategy(self) -> str:
        """The strategy as the UI offers it: `clipboard-no-restore` is
        `clipboard` with restoring switched off."""
        return "clipboard" if self.strategy == "clipboard-no-restore" else self.strategy

    @property
    def effective_restore_clipboard(self) -> bool:
        return (self.restore_clipboard
                and self.strategy != "clipboard-no-restore")

    def effective_paste_chord(self, platform_chord: str) -> str:
        return self.paste_chord or platform_chord

    def effective_chunk_size(self, utterance_length: int) -> int:
        return self.chunk_size or utterance_length


_TERMINALS = (
    "windowsterminal.exe", "wt.exe", "conhost.exe", "openconsole.exe",
    "mintty.exe", "alacritty.exe", "wezterm-gui.exe",
)


def _capabilities():
    from . import platform

    return platform.current().capabilities


def fresh_default_overrides() -> list[AppOverride]:
    return [replace(o) for o in _capabilities().default_overrides]


def _default_overrides() -> list[AppOverride]:
    overrides = [
        AppOverride(process=p, strategy="clipboard", paste_chord="ctrl+shift+v")
        for p in _TERMINALS
    ]
    overrides.append(AppOverride(process="mstsc.exe", strategy="clipboard"))
    overrides.append(AppOverride(process="notepad.exe", strategy="clipboard",
                                 settle_delay_ms=COLD_NOTEPAD_SETTLE_MS))
    return overrides


DEFAULT_OVERRIDE_REASONS: dict[str, str] = {
    **{p: "Cadent ships this rule because terminals don't bind Ctrl+V."
       for p in _TERMINALS},
    "mstsc.exe": "Cadent ships this rule because Remote Desktop drops "
                 "synthetic keystrokes.",
    "notepad.exe": "Cadent ships this rule because Notepad scrambles "
                   "typed text.",
}

SEED_COMMENTS: dict[str, str] = {
    "_comment": (
        "Cadent settings. Every value here is also reachable from the "
        "Settings window. Keys starting with an underscore are ignored."
    ),
    "_editing": (
        "Edit this file freely. Cadent preserves your edits and never "
        "rewrites keys it didn't change. Unlike vocabulary.json, changes "
        "here apply the next time Cadent starts."
    ),
}


@dataclass
class Config:
    hotkey: str = "<ctrl>+<cmd>"
    hotkey_mode: str = "tap_or_hold"
    min_hold_ms: int = 200
    paused: bool = False
    pause_hotkey: str = NO_CHORD

    input_device: str | None = None
    sample_rate: int = 16_000
    max_utterance_seconds: int = 120

    stt_engine: str = "faster-whisper"
    stt_model: str = "distil-small.en"
    stt_device: str = "auto"

    vocab_fuzzy_threshold: float = 0.85
    vocab_fuzzy_threshold_short: float = 0.90

    cleanup_mode: bool = False
    cleanup_hotkey: str = "<ctrl>+<shift>+<alt>"
    llm_model_path: str = str(MODELS_DIR / "llm" / "Qwen3-4B-Instruct-2507-Q4_K_M.gguf")
    llm_max_tokens: int = 1024
    llm_runtime: str = "auto"

    injection_method: str = field(default_factory=lambda: _capabilities()
                                  .default_injection_strategy)
    app_overrides: list[AppOverride] = field(
        default_factory=lambda: fresh_default_overrides())

    history_enabled: bool = True
    history_retention_days: int = 0

    autostart: bool = False
    setup_complete: bool = False

    theme: str = "system"

    show_overlay: bool = True
    overlay_position_custom: bool = False
    overlay_anchor_x: float = 0.5
    overlay_anchor_y: float = 1.0
    overlay_snap: bool = True

    def to_raw(self) -> dict:
        """The dataclass as plain JSON types. Used to seed a *new* file only —
        an existing file is only ever delta-written (see config_store)."""
        return asdict(self)


@dataclass(frozen=True)
class SanitizeIssue:
    """A field config.json set to something unusable, and what we used instead.

    Under wholesale save the next save quietly repaired these. Under delta
    writes it never does, so the bad value would sit in the file and be
    silently overridden every start — hence a report the settings pane shows
    (M4 §7.5).
    """

    field: str
    file_value: object
    used: object


def parse(raw: dict) -> tuple[Config, list[SanitizeIssue]]:
    """Build a Config from a raw JSON dict, tolerantly.

    Unknown keys and `_comment`s are ignored here and preserved on disk by the
    store. Wrong-typed fields fall back to their defaults — a typo can never
    brick the app — and each one is reported rather than silently corrected.
    """
    known = {f.name for f in fields(Config)}
    kwargs = {k: v for k, v in raw.items() if k in known}
    supplied = dict(kwargs)
    kwargs["app_overrides"] = _parse_overrides(kwargs.get("app_overrides"))
    return _sanitize(Config(**kwargs), supplied)


def _sanitize(cfg: Config, supplied: dict) -> tuple[Config, list[SanitizeIssue]]:
    defaults = Config()
    issues: list[SanitizeIssue] = []

    def reset(name: str, default: object) -> None:
        if name in supplied:
            issues.append(SanitizeIssue(name, supplied[name], default))
        setattr(cfg, name, default)

    for f in fields(cfg):
        if f.name in ("app_overrides", "input_device"):
            continue
        default = getattr(defaults, f.name)
        value = getattr(cfg, f.name)
        if isinstance(default, bool) and not isinstance(value, bool):
            reset(f.name, default)
        elif isinstance(default, float) and isinstance(value, int) \
                and not isinstance(value, bool):
            setattr(cfg, f.name, float(value))
        elif not isinstance(value, type(default)) or (
                isinstance(value, bool) and not isinstance(default, bool)):
            reset(f.name, default)

    if cfg.input_device is not None and not isinstance(cfg.input_device, str):
        reset("input_device", None)
    if cfg.hotkey_mode not in ("hold", "toggle", "tap_or_hold"):
        reset("hotkey_mode", defaults.hotkey_mode)
    table = _capabilities().keycode_table
    for name in ("hotkey", "cleanup_hotkey", "pause_hotkey"):
        combo = getattr(cfg, name)
        if combo == NO_CHORD == getattr(defaults, name):
            continue
        try:
            parse_combo(combo, table)
        except ValueError:
            reset(name, getattr(defaults, name))
    if cfg.theme not in ("system", "light", "dark"):
        reset("theme", defaults.theme)
    if cfg.stt_engine not in STT_ENGINES:
        reset("stt_engine", defaults.stt_engine)
    if cfg.stt_device not in _capabilities().stt_runtimes[cfg.stt_engine]:
        reset("stt_device", defaults.stt_device)
    if cfg.llm_runtime not in LLM_RUNTIMES:
        reset("llm_runtime", defaults.llm_runtime)
    cfg.injection_method = canonical_strategy(cfg.injection_method)
    return cfg, issues


def _parse_overrides(raw: object) -> list[AppOverride]:
    if not isinstance(raw, list):
        return fresh_default_overrides()
    known = {f.name for f in fields(AppOverride)}
    result: list[AppOverride] = []
    for entry in raw:
        if not isinstance(entry, dict) or not entry.get("process"):
            continue
        override = AppOverride(**{k: v for k, v in entry.items() if k in known})
        if isinstance(override.strategy, str):
            override.strategy = canonical_strategy(override.strategy)
        result.append(override)
    return result
