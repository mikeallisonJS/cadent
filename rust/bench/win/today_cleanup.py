"""Today's Cleaner (llama-cpp-python) over the bench transcripts.

usage: today_cleanup.py MODEL auto|cpu TEXTS [GAP_SECONDS]
"""
import sys, time, statistics as st, json, gc
import psutil
from cadent.cleanup import Cleaner
model, runtime = sys.argv[1], sys.argv[2]
texts = [l.strip() for l in open(sys.argv[3], encoding="utf-8") if l.strip()]
def mem():
    i = psutil.Process().memory_full_info(); return {"private": round(i.private / 2**20), "uss": round(i.uss / 2**20), "rss": round(i.rss / 2**20)}
out = {"runtime": runtime, "before": mem()}
c = Cleaner(model, runtime=runtime)
t = time.perf_counter(); c.load(); out["load_s"] = round(time.perf_counter() - t, 2); out["landed"] = c.landed_on; out["loaded"] = mem()
first = time.perf_counter(); c.clean(texts[0]); out["first_s"] = round(time.perf_counter() - first, 3)
rows = []
gap = float(sys.argv[4]) if len(sys.argv) > 4 else 0.0
for text in texts[1:] + texts[:1]:
    time.sleep(gap); t = time.perf_counter(); cleaned = c.clean(text); rows.append((len(text.split()), time.perf_counter() - t, cleaned != text, cleaned))
out["after"] = mem()
by = {}
for words, s, changed, cleaned in rows: by.setdefault("short" if words < 15 else "medium" if words < 40 else "long", []).append(s)
out["median_s"] = {k: round(st.median(v), 3) for k, v in by.items()}
out["cleaned"] = sum(1 for r in rows if r[2]); out["texts"] = [r[3] for r in rows]
c.unload(); gc.collect(); time.sleep(1); out["unloaded"] = mem()
print(json.dumps(out))
