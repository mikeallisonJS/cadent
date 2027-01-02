"""Today's Cleaner (llama-cpp-python) over the bench transcripts, on Linux:
`bench/win/today_cleanup.py` with the memory fields Linux has.

usage: today_cleanup.py MODEL auto|cpu TEXTS [GAP_SECONDS]
"""

import gc
import json
import statistics
import sys
import time

import psutil

from cadent.cleanup import Cleaner


def memory() -> dict[str, int]:
    info = psutil.Process().memory_full_info()
    mib = 2**20
    return {"private": round(getattr(info, "private", info.uss) / mib), "uss": round(info.uss / mib),
            "rss": round(info.rss / mib), "pss": round(getattr(info, "pss", 0) / mib)}


def length_class(words: int) -> str:
    if words < 15:
        return "short"
    return "medium" if words < 40 else "long"


def main() -> None:
    model, runtime, texts_path = sys.argv[1], sys.argv[2], sys.argv[3]
    gap = float(sys.argv[4]) if len(sys.argv) > 4 else 0.0
    with open(texts_path, encoding="utf-8") as handle:
        texts = [line.strip() for line in handle if line.strip()]

    out: dict[str, object] = {"runtime": runtime, "before": memory()}
    cleaner = Cleaner(model, runtime=runtime)
    started = time.perf_counter()
    cleaner.load()
    out["load_s"] = round(time.perf_counter() - started, 2)
    out["landed"] = cleaner.landed_on
    out["loaded"] = memory()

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
    out["after"] = memory()
    out["median_s"] = {name: round(statistics.median(taken), 3)
                       for name, taken in seconds.items()}
    out["texts"] = cleaned_texts

    cleaner.unload()
    gc.collect()
    time.sleep(1)
    out["unloaded"] = memory()
    print(json.dumps(out))


if __name__ == "__main__":
    main()
