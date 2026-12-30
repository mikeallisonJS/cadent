"""What this PC can run, and which speech model to suggest for it (spec §6.2).

The OS-touching probes live on the platform seam (`HardwareProbe`); this
module owns the portable parts — psutil for RAM and physical cores, the
session cache, and the suggestion table.

The probe's failure mode *is* the right answer: `cuInit` failing means "don't
suggest GPU models", and any exception at all falls back to `distil-small.en`,
today's default. So detection is allowed to be best-effort.
"""

from __future__ import annotations

import logging
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from typing import TYPE_CHECKING

from . import gpu_pack

if TYPE_CHECKING:
    from .platform import HardwareProbe

log = logging.getLogger(__name__)

FALLBACK_MODEL = "distil-small.en"


@dataclass(frozen=True)
class Hardware:
    cpu_name: str = ""
    ram_gb: float = 0.0
    physical_cores: int = 1
    gpu_present: bool = False
    vram_gb: float | None = None
    dx12_gpu: bool = False
    nvidia_driver: bool = False
    cuda_driver: int | None = None
    metal_gpu: bool = False


@dataclass(frozen=True)
class Suggestion:
    model: str
    reason: str


def detect(probe: HardwareProbe | None = None) -> Hardware:
    """Probe this machine. Call off the UI thread — `cuInit` can block."""
    import psutil

    if probe is None:
        from . import platform

        probe = platform.current().hardware
    vram = probe.cuda_total_memory()
    return Hardware(
        cpu_name=probe.processor_name(),
        ram_gb=psutil.virtual_memory().total / (1024 ** 3),
        physical_cores=psutil.cpu_count(logical=False) or 1,
        gpu_present=vram is not None,
        vram_gb=vram,
        dx12_gpu=probe.dx12_gpu_present(),
        nvidia_driver=probe.nvidia_driver_present(),
        cuda_driver=probe.cuda_driver_version(),
        metal_gpu=probe.metal_gpu_present(),
    )


class HardwareCache:
    """Holds one probe result so callers share a single `detect()`."""

    def __init__(self) -> None:
        self._hardware: Hardware | None = None

    def get(self) -> Hardware:
        if self._hardware is None:
            self._hardware = detect()
        return self._hardware

    def clear(self) -> None:
        self._hardware = None


SESSION_CACHE = HardwareCache()


def detect_cached(cache: HardwareCache | None = None) -> Hardware:
    """Probe once per session. The wizard's model page and the settings pane
    both want this and neither should pay for it twice. Pass a `cache` to keep
    a probe out of the session's."""
    return (cache or SESSION_CACHE).get()


def detect_safely() -> Hardware:
    """`detect_cached()` for surfaces that have to build regardless.

    A probe that raises must not stop a Settings pane from opening. The
    zero-valued default reads as *unknown*, which the model rules treat as
    "claim nothing about this machine" rather than as a very small one.
    """
    try:
        return detect_cached()
    except Exception:
        log.warning("hardware detection failed; describing no machine",
                    exc_info=True)
        return Hardware()


def reset_cache() -> None:
    SESSION_CACHE.clear()


PARAKEET_MIN_VRAM_GB = 4
DISTIL_LARGE_MIN_VRAM_GB = 6
DISTIL_MEDIUM_MIN_VRAM_GB = 4
METAL_PARAKEET_MIN_RAM_GB = 16
CPU_PARAKEET_MIN_CORES = 4
CPU_PARAKEET_MIN_RAM_GB = 8
TINY_BELOW_RAM_GB = 6
BASE_BELOW_RAM_GB = 8
CPU_DISTIL_MEDIUM_MIN_RAM_GB = 16
CPU_DISTIL_MEDIUM_MIN_CORES = 8

PARAKEET = "parakeet-tdt-0.6b-v2"
PARAKEET_ON_GPU_REASON = ("Half the mistakes on {gpu}, and it punctuates as "
                          "it types.")


@dataclass(frozen=True)
class _Machine:
    vram_gb: float | None
    ram_gb: float
    physical_cores: int
    dx12_gpu: bool
    metal_gpu: bool
    cuda_driver: int | None
    parakeet_on_cpu: bool

    @property
    def gpu(self) -> str:
        return f"your {_gpu_label(self.vram_gb)}" if self.vram_gb else "your GPU"

    def has_vram(self, minimum_gb: float) -> bool:
        return self.vram_gb is not None and self.vram_gb >= minimum_gb

    @property
    def cuda_13(self) -> bool:
        return (self.cuda_driver is not None
                and self.cuda_driver >= gpu_pack.CUDA_13_DRIVER)


@dataclass(frozen=True)
class _Row:
    model: str
    applies: Callable[[_Machine], bool]
    reason: str


SUGGESTION_ROWS: tuple[_Row, ...] = (
    _Row(PARAKEET,
         lambda m: m.metal_gpu and m.ram_gb >= METAL_PARAKEET_MIN_RAM_GB,
         "Half the mistakes, a third of a second a dictation — and it "
         "punctuates as it types."),
    _Row(FALLBACK_MODEL, lambda m: m.metal_gpu,
         "The most accurate model that stays under a second on this Mac."),
    _Row(PARAKEET,
         lambda m: m.dx12_gpu and m.has_vram(PARAKEET_MIN_VRAM_GB),
         PARAKEET_ON_GPU_REASON),
    _Row(PARAKEET,
         lambda m: m.cuda_13 and m.has_vram(PARAKEET_MIN_VRAM_GB),
         PARAKEET_ON_GPU_REASON),
    _Row("distil-large-v3", lambda m: m.has_vram(DISTIL_LARGE_MIN_VRAM_GB),
         "Most accurate model {gpu} can run at speed."),
    _Row("distil-medium.en", lambda m: m.has_vram(DISTIL_MEDIUM_MIN_VRAM_GB),
         "Fits {gpu} with room for the runtime."),
    _Row(PARAKEET,
         lambda m: (m.parakeet_on_cpu
                    and m.physical_cores >= CPU_PARAKEET_MIN_CORES
                    and m.ram_gb >= CPU_PARAKEET_MIN_RAM_GB),
         "Half the mistakes, and {physical_cores} cores keep up — it "
         "punctuates as it types."),
    _Row("tiny.en", lambda m: m.ram_gb < TINY_BELOW_RAM_GB,
         "Smallest model — this PC has {ram_gb:.0f} GB of RAM."),
    _Row("base.en", lambda m: m.ram_gb < BASE_BELOW_RAM_GB,
         "Light on memory — this PC has {ram_gb:.0f} GB of RAM."),
    _Row("distil-medium.en",
         lambda m: (m.ram_gb >= CPU_DISTIL_MEDIUM_MIN_RAM_GB
                    and m.physical_cores >= CPU_DISTIL_MEDIUM_MIN_CORES),
         "More accurate, and {physical_cores} cores can keep up."),
)

DEFAULT_SUGGESTION = Suggestion(FALLBACK_MODEL,
                                "Fast and accurate enough on any CPU.")


def suggest_model(vram_gb: float | None, ram_gb: float, physical_cores: int,
                  dx12_gpu: bool = False, metal_gpu: bool = False,
                  cuda_driver: int | None = None,
                  parakeet_on_cpu: bool = False) -> Suggestion:
    """Top-down over `SUGGESTION_ROWS`, first match wins.

    Distil models are disproportionately good for push-to-talk: full-size
    encoder, 2-layer decoder, so the decode step `beam_size=5` multiplies is
    exactly what shrinks. `large-v3` is therefore never auto-suggested — it
    stays a manual "accuracy over latency" pick for >= 6 GB GPUs.
    """
    machine = _Machine(vram_gb, ram_gb, physical_cores, dx12_gpu, metal_gpu,
                       cuda_driver, parakeet_on_cpu)
    row = next((r for r in SUGGESTION_ROWS if r.applies(machine)), None)
    if row is None:
        return DEFAULT_SUGGESTION
    reason = row.reason.format(gpu=machine.gpu, ram_gb=ram_gb,
                               physical_cores=physical_cores)
    return Suggestion(row.model, reason)


def _gpu_label(vram_gb: float | None) -> str:
    return f"{vram_gb:.0f} GB GPU" if vram_gb else "GPU"


def suggest_for_this_machine() -> Suggestion:
    """The suggestion plus its reason, never raising."""
    try:
        hw = detect_cached()
    except Exception:
        log.warning("hardware detection failed; suggesting the default model",
                    exc_info=True)
        return DEFAULT_SUGGESTION
    from . import platform

    return suggest_model(
        hw.vram_gb, hw.ram_gb, hw.physical_cores, hw.dx12_gpu, hw.metal_gpu,
        cuda_driver=hw.cuda_driver,
        parakeet_on_cpu=platform.current().capabilities.recommend_parakeet_on_cpu)


def should_offer_gpu_page(driver_present: bool, vram_gb: float | None,
                          pack_installed: bool, suggested_engine: str = "faster-whisper",
                          cuda_driver: int | None = None) -> bool:
    """Whether the wizard shows the GPU support pack page.

    It comes **before** the model page, because accepting it changes the
    recommendation. The post-hoc `gpu_pack.should_offer` path stays as a
    safety net for everyone who skips it.

    Which is exactly why the *suggested engine* has to be part of the gate
    (#72): the page discloses the edition that engine reads, and on a
    platform with none for it (Parakeet on Windows runs on DirectML) the pack
    changes nothing — asking for 550 MB there is a placebo. An edition with a
    driver floor (Parakeet's CUDA 13) is not offered below it.
    """
    edition = gpu_pack.edition_for(suggested_engine)
    return (edition is not None and driver_present and not pack_installed
            and gpu_pack.driver_supports(edition, cuda_driver)
            and vram_gb is not None and vram_gb >= 4)


def any_speech_model_downloaded(models_dir: Path) -> bool:
    """Is *a* speech model already on disk?

    The signal that an existing user has a working setup and must never see
    the wizard (§6.4). Deliberately not "is the configured model present":
    faster-whisper stores models under Hugging Face's own cache naming
    (`models--Systran--faster-distil-whisper-small.en` for `distil-small.en`),
    so matching a config value against a directory name is a guess. The
    presence of a weights file is a fact — `model.bin` for ctranslate2,
    `encoder-model*.onnx` for Parakeet (#72), a `parakeet-*.gguf` for transcribe.cpp.
    """
    if not models_dir.exists():
        return False
    return any(child.is_dir() and any(next(child.rglob(pattern), None) is not None
                                      for pattern in ("model.bin", "encoder-model*.onnx",
                                                      "parakeet-*.gguf"))
               for child in models_dir.iterdir())
