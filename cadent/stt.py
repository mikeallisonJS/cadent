"""Speech-to-text engines behind a pluggable interface.

Two engines, one protocol. **faster-whisper** (CTranslate2) is the default and
the only one that runs well on any PC. **Parakeet** (NVIDIA's TDT model, as
ONNX, through ONNX Runtime's DirectML provider) is the GPU option: faster, and
punctuated and capitalised without being asked — see
docs/research/parakeet-runtime.md for why DirectML and not CUDA.

Both share the same hard-won load rule. A model that *constructs* on an
accelerator has proved nothing: ctranslate2 loads cuBLAS lazily and ONNX
Runtime's CUDA provider loads cuDNN lazily, so on both paths a broken runtime
first shows itself at the first dictation (#38). Each engine therefore commits
to a device only after a **real encode**, and drops a rung when that fails.
"""

from __future__ import annotations

import logging
from pathlib import Path
from typing import Protocol

import numpy as np

from . import downloads, models, platform
from .config import MODELS_DIR

log = logging.getLogger(__name__)

_PROBE_SAMPLE_RATE = 16_000
_PROBE_AUDIO = np.zeros(_PROBE_SAMPLE_RATE // 10, dtype=np.float32)


class SttEngine(Protocol):
    supports_hotwords: bool

    def transcribe(self, audio: np.ndarray, sample_rate: int,
                   hotwords: str | None = None) -> str: ...

    def count_tokens(self, text: str) -> int: ...


def _prove_cuda(model) -> None:
    segments, _ = model.transcribe(_PROBE_AUDIO, language="en", beam_size=1)
    for _ in segments:
        pass


class FasterWhisperEngine:
    device: str
    supports_hotwords = True

    def __init__(self, model_name: str = "distil-small.en", device: str = "auto",
                 local_files_only: bool = False) -> None:
        from faster_whisper import WhisperModel

        def load(dev: str, compute: str):
            return WhisperModel(model_name, device=dev, compute_type=compute,
                                download_root=str(MODELS_DIR),
                                local_files_only=local_files_only)

        if device == "auto" and "cuda" in _allowed_runtimes("faster-whisper"):
            try:
                model = load("cuda", "float16")
                _prove_cuda(model)
                self.model = model
                self.device = "cuda"
                return
            except Exception:
                log.warning("CUDA unusable; falling back to CPU", exc_info=True)
        self.model = load("cpu", "float16" if device == "cuda" else "int8")
        self.device = "cpu"

    def transcribe(self, audio: np.ndarray, sample_rate: int,
                   hotwords: str | None = None) -> str:
        if audio.size == 0:
            return ""
        segments, _info = self.model.transcribe(
            audio,
            language="en",
            hotwords=hotwords,
            vad_filter=True,
            beam_size=5,
        )
        return " ".join(s.text.strip() for s in segments).strip()

    def count_tokens(self, text: str) -> int:
        """Token count under the model's own tokenizer — what the hotwords
        prompt budget is actually measured in."""
        return len(self.model.hf_tokenizer.encode(text, add_special_tokens=False).ids)


PARAKEET_REPOS = {m.id: m.hf_repo for m in models.speech_models("parakeet")}

_WEIGHT_PATTERNS = ["*.int8.onnx", "nemo128.onnx", "config.json", "vocab.txt"]

_PROVIDER_LADDERS: dict[str, tuple[str, ...]] = {
    "auto": ("DmlExecutionProvider", "CPUExecutionProvider"),
    "directml": ("DmlExecutionProvider", "CPUExecutionProvider"),
    "cuda": ("CUDAExecutionProvider", "CPUExecutionProvider"),
    "cpu": ("CPUExecutionProvider",),
}

_RUNTIME_NAMES = {
    "DmlExecutionProvider": "directml",
    "CUDAExecutionProvider": "cuda",
    "CPUExecutionProvider": "cpu",
}


def _allowed_runtimes(engine: str) -> tuple[str, ...]:
    runtimes = platform.current().capabilities.stt_runtimes
    return runtimes.get(engine, ("auto", "cpu"))


def _provider_ladder(device: str, runtimes: tuple[str, ...]) -> tuple[str, ...]:
    ladder = _PROVIDER_LADDERS.get(device, _PROVIDER_LADDERS["auto"])
    if device == "auto" and "directml" not in runtimes:
        ladder = ("CUDAExecutionProvider", "CPUExecutionProvider")
    return tuple(p for p in ladder
                 if p == "CPUExecutionProvider" or _RUNTIME_NAMES[p] in runtimes)


def _landed_runtime(model, requested: str) -> str:
    asr = getattr(model, "asr", model)
    for value in vars(asr).values():
        if hasattr(value, "get_providers"):
            return _RUNTIME_NAMES.get(value.get_providers()[0], "cpu")
    log.warning("no ORT session visible on %s; reporting the requested "
                "provider unverified", type(model).__name__)
    return _RUNTIME_NAMES[requested]


class ParakeetEngine:
    device: str
    supports_hotwords = False

    def __init__(self, model_name: str = "parakeet-tdt-0.6b-v2",
                 device: str = "auto", local_files_only: bool = False) -> None:
        import onnx_asr

        repo = PARAKEET_REPOS.get(model_name)
        if repo is None:
            raise ValueError(f"Unknown Parakeet model: {model_name}")
        weights = _fetch_weights(repo, model_name, local_files_only)

        def session(provider: str):
            return onnx_asr.load_model(f"nemo-{model_name}", path=str(weights),
                                       quantization="int8", providers=[provider])

        def proven_session(provider: str):
            probe = session(provider)
            probe.recognize(_PROBE_AUDIO, sample_rate=_PROBE_SAMPLE_RATE)
            del probe
            return session(provider)

        ladder = _provider_ladder(device, _allowed_runtimes("parakeet"))
        last: Exception | None = None
        for provider in ladder:
            try:
                model = proven_session(provider)
            except Exception as exc:
                last = exc
                log.warning("Parakeet unusable on %s; trying the next provider",
                            provider, exc_info=True)
                continue
            self.model = model
            self.device = _landed_runtime(model, provider)
            return
        raise RuntimeError(f"Parakeet could not start on any provider: {last}") from last

    def transcribe(self, audio: np.ndarray, sample_rate: int,
                   hotwords: str | None = None) -> str:
        if audio.size == 0:
            return ""
        return self.model.recognize(audio, sample_rate=sample_rate).strip()

    def count_tokens(self, text: str) -> int:
        return len(text) // 4 + 1


_WHISPER_PATTERNS = ["config.json", "preprocessor_config.json", "model.bin",
                     "tokenizer.json", "vocabulary.*"]


def _parakeet_dir(model_name: str) -> Path:
    return MODELS_DIR / "parakeet" / model_name


def prefetch(model_name: str, download: downloads.Download) -> bool:
    """Pull a speech model's weights down where the fetch can be watched and
    stopped, into the very place the engine will look for them.

    Both engines download on construction, and neither can be watched doing it:
    faster-whisper passes `tqdm_class=disabled_tqdm` and Parakeet's fetch is one
    opaque `snapshot_download`. Prefetching moves that work in front of the
    load, where a progress reading and a Cancel button can reach it (#114,
    #115); the load that follows then finds everything on disk.

    Returns False for a model the registry has no repo for — config.json is
    hand-editable, and the answer to a name we don't recognise is to let the
    engine download it the old silent way, not to fail the load.
    """
    model = models.speech_model(model_name)
    if model is None:
        log.info("no repo for %r; leaving the download to the engine", model_name)
        return False
    if model.engine == "parakeet":
        downloads.fetch(model.hf_repo, _WEIGHT_PATTERNS, download,
                        local_dir=_parakeet_dir(model_name))
    else:
        downloads.fetch(model.hf_repo, _WHISPER_PATTERNS, download,
                        cache_dir=MODELS_DIR)
    return True


def _fetch_weights(repo: str, model_name: str, local_files_only: bool) -> Path:
    from huggingface_hub import snapshot_download

    return Path(snapshot_download(
        repo_id=repo,
        allow_patterns=_WEIGHT_PATTERNS,
        local_dir=str(_parakeet_dir(model_name)),
        local_files_only=local_files_only,
    ))


ENGINES: dict[str, type] = {
    "faster-whisper": FasterWhisperEngine,
    "parakeet": ParakeetEngine,
}


def make_engine(name: str, model: str, device: str,
                local_files_only: bool = False) -> SttEngine:
    engine = ENGINES.get(name)
    if engine is None:
        raise ValueError(f"Unknown STT engine: {name}")
    return engine(model, device, local_files_only=local_files_only)
