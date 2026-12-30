"""The one registry of downloadable models — speech and cleanup (#111, #112).

Settings, the first-run wizard and the downloader all read this table. Before
it there were three: `settings.STT_MODEL_CHOICES` had the ids, `wizard.
MODEL_SIZES` had the sizes, `cleanup.GGUF_REPOS` had the repos, and nothing
had the prose. A user picking a model was choosing between `distil-medium.en`
and `parakeet-tdt-0.6b-v3`, which is a filename, not a choice.

So every row here carries the four things a choice needs: a **tier** that says
where it sits on the ladder, a **name** that is googleable, a **blurb** that
says what you get, and a **size** that says what it costs.

Two rules the surfaces share rather than each inventing:

- **"Recommended" is applied at render, never stored.** It follows the machine
  — `hardware.suggest_for_this_machine()` for speech, the thresholds below for
  cleanup — so the same row is not recommended on every PC.
- **At most one chip per row, and a warning beats a badge.** A model worth
  warning about is by definition not the model we recommend.

The cleanup thresholds are **unmeasured**. No benchmark backs either number;
they are starting points, and they are constants rather than inline literals
so the next person can find and move them. The one exception is darwin's
(#146): the core gate is retired there on a real M1 Max measurement, not on
a guess — the numbers sit at the gate, below.
"""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

RECOMMENDED = "Recommended"
NEEDS_A_GPU = "Needs a graphics card"
NOT_ENOUGH_MEMORY = "Not enough memory"
MAY_BE_SLOW = "May be slow on this PC"

SET_IN_CONFIG = "Set in config.json"

DEFAULT_ENGINE = "faster-whisper"


@dataclass(frozen=True, kw_only=True)
class _Choice:
    tier: str
    name: str
    blurb: str
    size: str

    @property
    def title(self) -> str:
        return f"{self.tier} — {self.name}" if self.tier else self.name

    @property
    def subtitle(self) -> str:
        return "  ·  ".join(part for part in (self.blurb, self.size) if part)


@dataclass(frozen=True, kw_only=True)
class SpeechModel(_Choice):
    """One row of the speech picker — and, for the unlisted ones, one model
    that still has to load when a hand-edited config.json names it.

    `revision` pins the download to one commit of the repo; None follows its
    main branch."""

    id: str
    engine: str
    hf_repo: str
    listed: bool = True
    revision: str | None = None


@dataclass(frozen=True, kw_only=True)
class CleanupModel(_Choice):
    id: str
    hf_repo: str
    params_b: float
    size_gb: float
    no_think: bool = False


SPEECH_MODELS: tuple[SpeechModel, ...] = (
    SpeechModel(
        id="tiny.en",
        engine="faster-whisper",
        hf_repo="Systran/faster-whisper-tiny.en",
        tier="Fastest",
        name="Whisper Tiny",
        blurb="Least accurate. For older or slower PCs.",
        size="78 MB",
    ),
    SpeechModel(
        id="base.en",
        engine="faster-whisper",
        hf_repo="Systran/faster-whisper-base.en",
        tier="",
        name="base.en",
        blurb="",
        size="148 MB",
        listed=False,
    ),
    SpeechModel(
        id="distil-small.en",
        engine="faster-whisper",
        hf_repo="Systran/faster-distil-whisper-small.en",
        tier="Fast",
        name="Whisper Small",
        blurb="Accurate enough for everyday dictation, and quick.",
        size="336 MB",
    ),
    SpeechModel(
        id="small.en",
        engine="faster-whisper",
        hf_repo="Systran/faster-whisper-small.en",
        tier="",
        name="small.en",
        blurb="",
        size="486 MB",
        listed=False,
    ),
    SpeechModel(
        id="distil-medium.en",
        engine="faster-whisper",
        hf_repo="Systran/faster-distil-whisper-medium.en",
        tier="More accurate",
        name="Whisper Medium",
        blurb="Noticeably better on unclear speech. Slower.",
        size="792 MB",
    ),
    SpeechModel(
        id="medium.en",
        engine="faster-whisper",
        hf_repo="Systran/faster-whisper-medium.en",
        tier="",
        name="medium.en",
        blurb="",
        size="1.5 GB",
        listed=False,
    ),
    SpeechModel(
        id="distil-large-v3",
        engine="faster-whisper",
        hf_repo="Systran/faster-distil-whisper-large-v3",
        tier="Most accurate",
        name="Whisper Large",
        blurb="Best quality. Slowest, and a large download.",
        size="1.5 GB",
    ),
    SpeechModel(
        id="large-v3",
        engine="faster-whisper",
        hf_repo="Systran/faster-whisper-large-v3",
        tier="",
        name="large-v3",
        blurb="",
        size="3.1 GB",
        listed=False,
    ),
    SpeechModel(
        id="parakeet-tdt-0.6b-v2",
        engine="parakeet",
        hf_repo="istupakov/parakeet-tdt-0.6b-v2-onnx",
        tier="Fast and accurate",
        name="Parakeet v2",
        blurb="Faster than Whisper at similar accuracy.",
        size="661 MB",
    ),
    SpeechModel(
        id="parakeet-tdt-0.6b-v3",
        engine="parakeet",
        hf_repo="istupakov/parakeet-tdt-0.6b-v3-onnx",
        tier="Multilingual",
        name="Parakeet v3",
        blurb="25 languages. Less accurate than v2 at English, which is all Cadent dictates.",
        size="671 MB",
    ),
    SpeechModel(
        id="parakeet-tdt-0.6b-v2-Q4_K_M.gguf",
        engine="transcribe-cpp",
        hf_repo="handy-computer/parakeet-tdt-0.6b-v2-gguf",
        revision="58239cf6d0ecb0af921e7936c1e5e0a8dba91dbb",
        tier="",
        name="Parakeet v2 (transcribe.cpp)",
        blurb="",
        size="475 MB",
        listed=False,
    ),
    SpeechModel(
        id="parakeet-tdt_ctc-110m-Q8_0.gguf",
        engine="transcribe-cpp",
        hf_repo="handy-computer/parakeet-tdt_ctc-110m-gguf",
        revision="1c3f0d5378fdd358905cc410a93ed9e64f52d170",
        tier="",
        name="Parakeet 110M (transcribe.cpp)",
        blurb="",
        size="135 MB",
        listed=False,
    ),
)

LISTED_STANDIN: dict[str, str] = {
    "base.en": "tiny.en",
    "small.en": "distil-small.en",
    "medium.en": "distil-medium.en",
    "large-v3": "distil-large-v3",
}

CLEANUP_MODELS: tuple[CleanupModel, ...] = (
    CleanupModel(
        id="Llama-3.2-1B-Instruct-Q4_K_M.gguf",
        hf_repo="bartowski/Llama-3.2-1B-Instruct-GGUF",
        tier="Fastest",
        name="Llama 3.2 1B",
        blurb="Light cleanup with almost no delay. Best on slower PCs.",
        size="808 MB",
        params_b=1.0,
        size_gb=0.81,
    ),
    CleanupModel(
        id="Qwen3-1.7B-Q4_K_M.gguf",
        hf_repo="unsloth/Qwen3-1.7B-GGUF",
        tier="Fast",
        name="Qwen3 1.7B",
        blurb="Better punctuation than the fastest option.",
        size="1.1 GB",
        params_b=1.7,
        size_gb=1.11,
        no_think=True,
    ),
    CleanupModel(
        id="Llama-3.2-3B-Instruct-Q4_K_M.gguf",
        hf_repo="bartowski/Llama-3.2-3B-Instruct-GGUF",
        tier="Balanced",
        name="Llama 3.2 3B",
        blurb="Handles messier, more rambling speech well.",
        size="2.0 GB",
        params_b=3.0,
        size_gb=2.02,
    ),
    CleanupModel(
        id="Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
        hf_repo="unsloth/Qwen3-4B-Instruct-2507-GGUF",
        tier="Best quality",
        name="Qwen3 4B",
        blurb="Best cleanup quality. Adds the most delay.",
        size="2.5 GB",
        params_b=4.0,
        size_gb=2.5,
    ),
)

SLOW_CPU_CORES = 6
HEAVY_MODEL_B = 3.0

FREE_RAM_AFTER_LOAD_GB = 6.0


def speech_models(engine: str) -> tuple[SpeechModel, ...]:
    """Every model this engine can load, listed or not."""
    return tuple(m for m in SPEECH_MODELS if m.engine == engine)


def listed_speech_models() -> tuple[SpeechModel, ...]:
    """The rows the picker shows, in ladder order."""
    return tuple(m for m in SPEECH_MODELS if m.listed)


def speech_model(model_id: str) -> SpeechModel | None:
    return next((m for m in SPEECH_MODELS if m.id == model_id), None)


def cleanup_model(model_path: str) -> CleanupModel | None:
    """The rung this path names, or None for a bring-your-own-file path.

    Takes a path rather than an id because that is what `llm_model_path`
    holds, and every caller would otherwise write the same `Path(...).name`.
    """
    name = Path(model_path).name
    return next((m for m in CLEANUP_MODELS if m.id == name), None)


def engine_for_model(model_id: str) -> str:
    """Which engine owns this model name.

    Model names are unique across engines — `distil-small.en` could only ever
    be faster-whisper's — which is what lets one flat list of models pick an
    engine as a side effect (#111). An unknown name degrades to the default
    engine rather than raising: config.json is hand-editable.
    """
    model = speech_model(model_id)
    return model.engine if model is not None else DEFAULT_ENGINE


def recommended_speech_model(suggested: str) -> str:
    """The listed row that wears the chip for a hardware suggestion."""
    return LISTED_STANDIN.get(suggested, suggested)


def unlisted_subtitle(model_id: str) -> str:
    """Line two for a model only config.json knows about.

    A known-but-unlisted size still has a size to disclose; a name we have
    never seen has only its provenance.
    """
    model = speech_model(model_id)
    size = model.size if model is not None else ""
    return "  ·  ".join(part for part in (SET_IN_CONFIG, size) if part)


def cleanup_warning(model: CleanupModel, ram_gb: float | None,
                    physical_cores: int, metal_gpu: bool = False) -> str:
    """The one chip this rung wears on this machine, or "".

    Memory outranks speed: "slow" is a complaint, "not enough memory" is the
    machine swapping mid-dictation. On a Metal machine the core gate is
    dropped — it mispredicts once the GPU does the work (ADR 0003) — while
    the RAM test stays: unified memory makes it more honest, not less,
    because the GPU can't page its way out of a too-big model.
    """
    if ram_gb is None:
        return ""
    if ram_gb - model.size_gb < FREE_RAM_AFTER_LOAD_GB:
        return NOT_ENOUGH_MEMORY
    if (not metal_gpu and physical_cores < SLOW_CPU_CORES
            and model.params_b >= HEAVY_MODEL_B):
        return MAY_BE_SLOW
    return ""


def recommended_cleanup(ram_gb: float | None, physical_cores: int,
                        metal_gpu: bool = False) -> str:
    """The heaviest rung that clears both thresholds, as an id.

    Falls back to the smallest rung rather than nothing: a dropdown with no
    recommendation is a dropdown that has given up on the user with the
    weakest machine, who needs the steer most. Does **not** change the stored
    default — this is a chip, applied at render.
    """
    fits = [m for m in CLEANUP_MODELS
            if not cleanup_warning(m, ram_gb, physical_cores, metal_gpu)]
    return (fits[-1] if fits else CLEANUP_MODELS[0]).id
