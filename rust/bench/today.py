"""Times today's Cadent from release to text: its own `Pipeline` and Parakeet
engine, with a clip in place of the recorder and a recording injector.

    python today.py <stt_device> <runs> <clip.wav> [<clip.wav> ...]
"""

import statistics
import sys
import threading
import time
import wave

import numpy as np

import cadent.platform as platform
from cadent.platform import fallback

platform.pin(fallback.create())

from cadent import config as cfg  # noqa: E402
from cadent import stt  # noqa: E402
from cadent.history import History  # noqa: E402
from cadent.inject import InjectionResult  # noqa: E402
from cadent.pipeline import Pipeline  # noqa: E402


def clip(path):
    with wave.open(path, "rb") as source:
        raw = source.readframes(source.getnframes())
    return np.frombuffer(raw, dtype=np.int16).astype(np.float32) / 32768.0


class RecordingInjector:
    def __init__(self):
        self.at = None
        self.text = ""
        self.done = threading.Event()

    def focused_app_name(self):
        return "unknown"

    def insert(self, text, app_name=None):
        self.at = time.perf_counter()
        self.text = text
        self.done.set()
        return InjectionResult("inserted")

    def last_resort(self, text):
        return InjectionResult("failed")


def main():
    device, runs, clips = sys.argv[1], int(sys.argv[2]), sys.argv[3:]
    started = time.perf_counter()
    engine = stt.make_engine("parakeet", "parakeet-tdt-0.6b-v2", device, local_files_only=True)
    print(f"today: parakeet-tdt-0.6b-v2 int8 on {engine.device}, "
          f"load {time.perf_counter() - started:.2f} s", flush=True)
    config = cfg.Config()
    injector = RecordingInjector()
    pipeline = Pipeline(lambda: engine, injector, History(cfg.DB_PATH), config.sample_rate, True,
                        snippets_path=cfg.SNIPPETS_PATH, vocab_path=cfg.VOCAB_PATH,
                        vocab_threshold=config.vocab_fuzzy_threshold,
                        vocab_threshold_short=config.vocab_fuzzy_threshold_short)
    for path in clips:
        audio = clip(path)
        times = []
        for _ in range(runs):
            injector.done.clear()
            released = time.perf_counter()
            recorded = audio.copy()
            threading.Thread(target=pipeline.process, args=(recorded,), daemon=True).start()
            injector.done.wait(120)
            times.append(injector.at - released)
            time.sleep(0.3)
        print(f"clip={path.rsplit('/', 1)[-1]} seconds={len(audio) / 16000:.1f} "
              f"first={times[0]:.3f} median={statistics.median(times):.3f} "
              f"min={min(times):.3f} max={max(times):.3f} text={injector.text[:40]!r}", flush=True)


if __name__ == "__main__":
    main()
