"""Make a data folder the way today's Cadent writes one, without starting it.

usage: uv run --frozen python rust/bench/todays_folder.py <new folder> [microphone name]

With a microphone name, that name is stored as the chosen input device, as
today's settings window stores whichever of PortAudio's names was picked.

Calls today's storage code and nothing else: `ConfigStore` seeds and edits
config.json, `jsonstore` writes the vocabulary and the snippets, `History`
writes history.db, and a small stand-in file takes the place of a downloaded
cleanup model. The app is never imported, so no hotkey, tray, microphone or
single-instance guard is involved. It refuses the folder a real install uses.
"""

from __future__ import annotations

import sys
from pathlib import Path

from cadent import config, jsonstore, snippets, vocabulary
from cadent.config_store import ConfigStore
from cadent.history import History


class NoTimer:
    on_timeout = None

    def start(self) -> None:
        pass

    def stop(self) -> None:
        pass


def main() -> int:
    folder = Path(sys.argv[1]).resolve()
    if folder == config.DATA_DIR.resolve() or folder.exists():
        print(f"{folder} is in use; give a folder that does not exist yet")
        return 2
    folder.mkdir(parents=True)

    store = ConfigStore(folder / "config.json", timer=NoTimer())
    model = folder / "models" / "llm" / "Qwen3-1.7B-Q4_K_M.gguf"
    store.set_many(
        {
            "hotkey": "<ctrl>+<alt>+f9",
            "cleanup_mode": True,
            "llm_model_path": str(model),
            "history_retention_days": 3650,
            "autostart": True,
            "setup_complete": True,
            "theme": "dark",
        }
    )
    if len(sys.argv) > 2:
        store.set("input_device", sys.argv[2])
    store.config.app_overrides.append(
        config.AppOverride(process="WindowsTerminal.exe", strategy="clipboard", learned=True)
    )
    store.config.app_overrides.append(config.AppOverride(process="notepad.exe", strategy="type"))
    store.set("app_overrides")

    vocabulary.ensure_example(folder / "vocabulary.json")
    jsonstore.upsert_term(folder / "vocabulary.json", "Kubernetes", ("cooper netties",))
    jsonstore.upsert_term(folder / "vocabulary.json", "Cadent")
    snippets.ensure_example(folder / "snippets.json")
    jsonstore.upsert_snippet(folder / "snippets.json", "my signature", "Best,\nMike")

    history = History(folder / "history.db")
    for number, (raw, cleaned, outcome) in enumerate(
        [
            ("um so the first one", "The first one.", "inserted"),
            ("the second one", None, "inserted"),
            ("a third that failed", None, "failed"),
        ]
    ):
        row = history.add(raw, None, 1.5 + number, "notepad.exe", "clean" if cleaned else "raw")
        if cleaned:
            history.set_cleaned(row, cleaned)
        history.set_outcome(row, outcome)
    history.conn.close()

    model.parent.mkdir(parents=True)
    model.write_bytes(b"GGUF" + bytes(1024 * 1024))
    for path in sorted(folder.rglob("*")):
        if path.is_file():
            print(f"{path.stat().st_size:>9}  {path.relative_to(folder)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
