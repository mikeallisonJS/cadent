"""What today's cleanup makes of one sentence, and what today's guard says.

usage: python rust/bench/today_guard.py <cleanup model .gguf> [runs]

Calls today's `Cleaner` on the processor, in an environment that has the
`cleanup` extra, without starting today's app. For the sentence the Linux
thread found shortened by the Rust app's cleanup, it prints what today's
runtime generates before the guard sees it, what `clean` then returns, and
what today's guard says to the Rust app's shorter output.
"""

from __future__ import annotations

import sys

from cadent.cleanup import Cleaner, _norm_words, diff_guard_ok

RAW = (
    "And so, my fellow Americans, ask not what your country can do for you, "
    "ask what you can do for your country."
)
SHORTER = "And so, my fellow Americans, ask what you can do for your country."


def main() -> int:
    cleaner = Cleaner(sys.argv[1], runtime="cpu")
    cleaner.load()
    words = len(_norm_words(RAW))
    for _ in range(int(sys.argv[2]) if len(sys.argv) > 2 else 3):
        answer = cleaner._llm.create_chat_completion(
            messages=[
                {"role": "system", "content": cleaner.system_prompt},
                {"role": "user", "content": f"<transcript>\n{RAW}\n</transcript>"},
            ],
            max_tokens=min(cleaner.max_tokens, 3 * words + 64),
            temperature=0,
        )
        generated = answer["choices"][0]["message"]["content"]
        print("generated:", repr(generated))
        print("  guard:", diff_guard_ok(RAW, generated.strip()))
        print("  clean() returns:", repr(cleaner.clean(RAW)))
    print("today's guard on the shorter text:", diff_guard_ok(RAW, SHORTER))
    return 0


if __name__ == "__main__":
    sys.exit(main())
