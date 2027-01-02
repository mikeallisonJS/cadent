"""Today's Cleaner (llama-cpp-python) over the bench transcripts, on macOS.

The macOS twin of `bench/win/today_cleanup.py`: the same transcripts and
timings, with memory as physical footprint. Cadent's data directory is moved
to a scratch one first, so an installed Cadent's files are never touched.

    CADENT_TODAY_DATA=<dir> python today_cleanup.py MODEL auto|cpu TEXTS [GAP_SECONDS]
"""

import ctypes
import gc
import json
import os
import statistics
import sys
import time

import platformdirs

SCRATCH = os.environ["CADENT_TODAY_DATA"]
platformdirs.user_data_dir = lambda *args, **kwargs: SCRATCH

LIBPROC = ctypes.CDLL("/usr/lib/libproc.dylib")


def footprint() -> int:
    fields = (ctypes.c_uint64 * 64)()
    LIBPROC.proc_pid_rusage(os.getpid(), 4, ctypes.byref(fields))
    return round(fields[9] / 2**20)


def length_class(words: int) -> str:
    if words < 15:
        return "short"
    return "medium" if words < 40 else "long"


def main() -> None:
    from cadent.cleanup import Cleaner

    model, runtime, texts_path = sys.argv[1], sys.argv[2], sys.argv[3]
    gap = float(sys.argv[4]) if len(sys.argv) > 4 else 0.0
    with open(texts_path, encoding="utf-8") as handle:
        texts = [line.strip() for line in handle if line.strip()]

    out: dict[str, object] = {"runtime": runtime, "footprint_before": footprint()}
    cleaner = Cleaner(model, runtime=runtime)
    started = time.perf_counter()
    cleaner.load()
    out["load_s"] = round(time.perf_counter() - started, 2)
    out["landed"] = cleaner.landed_on
    out["footprint_loaded"] = footprint()

    started = time.perf_counter()
    cleaner.clean(texts[0])
    out["first_s"] = round(time.perf_counter() - started, 3)

    seconds: dict[str, list[float]] = {}
    cleaned_texts = []
    for text in texts[1:] + texts[:1]:
        time.sleep(gap)
        started = time.perf_counter()
        cleaned = cleaner.clean(text)
        seconds.setdefault(length_class(len(text.split())), []).append(
            time.perf_counter() - started)
        cleaned_texts.append(cleaned)
    out["footprint_after"] = footprint()
    out["median_s"] = {name: round(statistics.median(taken), 3)
                       for name, taken in seconds.items()}
    out["texts"] = cleaned_texts

    cleaner.unload()
    gc.collect()
    time.sleep(1)
    out["footprint_unloaded"] = footprint()
    print(json.dumps(out))


if __name__ == "__main__":
    main()
