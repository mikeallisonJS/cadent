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


_cached: Hardware | None = None


def detect_cached() -> Hardware:
    """Probe once per session. The wizard's model page and the settings pane
    both want this and neither should pay for it twice."""
    global _cached
    if _cached is None:
        _cached = detect()
    return _cached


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
    global _cached
    _cached = None


def suggest_model(vram_gb: float | None, ram_gb: float, physical_cores: int,
                  dx12_gpu: bool = False, metal_gpu: bool = False,
                  cuda_driver: int | None = None,
                  parakeet_on_cpu: bool = False) -> Suggestion:
    """Top-down, first match wins.

    Distil models are disproportionately good for push-to-talk: full-size
    encoder, 2-layer decoder, so the decode step `beam_size=5` multiplies is
    exactly what shrinks. `large-v3` is therefore never auto-suggested — it
    stays a manual "accuracy over latency" pick for >= 6 GB GPUs.
    """
    gpu = f"your {_gpu_label(vram_gb)}" if vram_gb else "your GPU"
    if metal_gpu:
        if ram_gb >= 16:
            return Suggestion("parakeet-tdt-0.6b-v2",
                              "Half the mistakes, a third of a second a "
                              "dictation — and it punctuates as it types.")
        return Suggestion(FALLBACK_MODEL,
                          "The most accurate model that stays under a second "
                          "on this Mac.")
    if dx12_gpu and vram_gb is not None and vram_gb >= 4:
        return Suggestion("parakeet-tdt-0.6b-v2",
                          f"Half the mistakes on {gpu}, and it punctuates as "
                          "it types.")
    if (cuda_driver is not None and cuda_driver >= gpu_pack.CUDA_13_DRIVER
            and vram_gb is not None and vram_gb >= 4):
        return Suggestion("parakeet-tdt-0.6b-v2",
                          f"Half the mistakes on {gpu}, and it punctuates as "
                          "it types.")
    if vram_gb is not None and vram_gb >= 6:
        return Suggestion("distil-large-v3",
                          f"Most accurate model {gpu} can run at speed.")
    if vram_gb is not None and vram_gb >= 4:
        return Suggestion("distil-medium.en",
                          f"Fits {gpu} with room for the runtime.")
    if parakeet_on_cpu and physical_cores >= 4 and ram_gb >= 8:
        return Suggestion("parakeet-tdt-0.6b-v2",
                          f"Half the mistakes, and {physical_cores} cores keep "
                          "up — it punctuates as it types.")
    if ram_gb < 6:
        return Suggestion("tiny.en",
                          f"Smallest model — this PC has {ram_gb:.0f} GB of RAM.")
    if ram_gb < 8:
        return Suggestion("base.en",
                          f"Light on memory — this PC has {ram_gb:.0f} GB of RAM.")
    if ram_gb >= 16 and physical_cores >= 8:
        return Suggestion("distil-medium.en",
                          f"More accurate, and {physical_cores} cores can keep up.")
    return Suggestion(FALLBACK_MODEL, "Fast and accurate enough on any CPU.")


def _gpu_label(vram_gb: float | None) -> str:
    return f"{vram_gb:.0f} GB GPU" if vram_gb else "GPU"


def suggest_for_this_machine() -> Suggestion:
    """The suggestion plus its reason, never raising."""
    try:
        hw = detect_cached()
    except Exception:
        log.warning("hardware detection failed; suggesting the default model",
                    exc_info=True)
        return Suggestion(FALLBACK_MODEL, "Fast and accurate enough on any CPU.")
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
    `encoder-model*.onnx` for Parakeet (#72).
    """
    if not models_dir.exists():
        return False
    return any(child.is_dir() and any(next(child.rglob(pattern), None) is not None
                                      for pattern in ("model.bin", "encoder-model*.onnx"))
               for child in models_dir.iterdir())
