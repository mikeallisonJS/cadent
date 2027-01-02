"""Collect what a cleanup model makes of a set of transcripts, before any guard.

usage: python rust/bench/guard_pairs.py <llama-server> <model.gguf> cpu|gpu <out.json> [--no-think]

Starts llama.cpp's `llama-server` on a loopback port, asks it for the cleanup
of each transcript exactly as the Rust app does (the same system prompt, the
same tags, the same token limit, temperature 0), and writes each transcript
with what came back. Nothing is filtered: the point is to see what a guard
would have to judge. The server is stopped at the end.
"""

from __future__ import annotations

import json
import re
import string
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
PARITY = HERE.parent / "src" / "testdata" / "cleanup_parity.json"
PORT = 48231

FLUENT = [
    "And so, my fellow Americans, ask not what your country can do for you, "
    "ask what you can do for your country.",
    "Can you pick up milk and eggs on the way home tonight?",
    "Send the contract to Dana, not to the whole team, and ask her to sign it, "
    "not just read it.",
    "If the build passes, merge it; if the build fails, do not merge it, and "
    "tell me which test failed.",
    "The invoice is for three hundred dollars, the deposit was one hundred "
    "dollars, so they still owe two hundred dollars.",
    "I will be in the office on Monday and Tuesday, at home on Wednesday, and "
    "in the office again on Thursday and Friday.",
    "Please book the flight to Denver for Tuesday morning and the flight back "
    "from Denver for Thursday evening.",
    "Tell Sam that the meeting is at three, tell Priya that the meeting is at "
    "four, and tell nobody else.",
    "We tried the first fix and it failed, we tried the second fix and it "
    "failed, and the third fix is the one that worked.",
    "Do not restart the server before the backup finishes, and do not start "
    "the backup before the migration finishes.",
]


def words(text: str) -> list[str]:
    return [w.strip(string.punctuation).lower() for w in text.split() if w.strip(string.punctuation)]


def ask(system: str, raw: str, no_think: bool) -> str:
    body = {
        "messages": [
            {"role": "system", "content": system + (" /no_think" if no_think else "")},
            {"role": "user", "content": f"<transcript>\n{raw}\n</transcript>"},
        ],
        "max_tokens": min(1024, 3 * len(words(raw)) + 64),
        "temperature": 0,
        "cache_prompt": True,
    }
    request = urllib.request.Request(
        f"http://127.0.0.1:{PORT}/v1/chat/completions",
        json.dumps(body).encode(),
        {"Content-Type": "application/json"},
    )
    with urllib.request.urlopen(request, timeout=300) as answer:
        text = json.load(answer)["choices"][0]["message"]["content"]
    text = re.sub(r"<think>.*?</think>", "", text, flags=re.DOTALL)
    return re.sub(r"</?transcript>", "", text).strip()


def main() -> int:
    server, model, rung, out = sys.argv[1:5]
    no_think = "--no-think" in sys.argv
    system = json.loads(PARITY.read_text(encoding="utf-8"))["system_prompt"]
    spoken = [
        line.strip()
        for line in (HERE / "win" / "texts.txt").read_text(encoding="utf-8").splitlines()
        if line.strip()
    ]
    arguments = [server, "--model", model, "--host", "127.0.0.1", "--port", str(PORT)]
    arguments += ["--ctx-size", "4096", "--parallel", "1", "--jinja", "--no-webui", "--offline"]
    arguments += (
        ["--gpu-layers", "0", "--device", "none", "--no-repack"]
        if rung == "cpu"
        else ["--gpu-layers", "999"]
    )
    child = subprocess.Popen(arguments, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        for _ in range(600):
            try:
                urllib.request.urlopen(f"http://127.0.0.1:{PORT}/health", timeout=2)
                break
            except OSError:
                time.sleep(0.5)
        pairs = []
        for kind, texts in (("spoken", spoken), ("fluent", FLUENT)):
            for raw in texts:
                pairs.append({"kind": kind, "raw": raw, "cleaned": ask(system, raw, no_think)})
    finally:
        child.terminate()
        child.wait(timeout=30)
    Path(out).write_text(
        json.dumps({"model": Path(model).name, "rung": rung, "pairs": pairs}, indent=1, ensure_ascii=False),
        encoding="utf-8",
    )
    print(f"{len(pairs)} pairs from {Path(model).name} on {rung}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
