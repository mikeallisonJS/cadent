"""Runs `bench/today.py` on macOS with Cadent's data directory moved to a
scratch one, so an installed Cadent's files are never read or written.

    CADENT_TODAY_DATA=<dir> python today_mac.py fetch
    CADENT_TODAY_DATA=<dir> python today_mac.py <stt_device> <runs> <clip.wav> [<clip.wav> ...]
"""

import os
import runpy
import sys
from pathlib import Path

import platformdirs

SCRATCH = os.environ["CADENT_TODAY_DATA"]
platformdirs.user_data_dir = lambda *args, **kwargs: SCRATCH


def main():
    from cadent import config

    if Path(config.DATA_DIR) != Path(SCRATCH):
        raise SystemExit(f"Cadent's data directory is {config.DATA_DIR}, not the scratch one")
    if sys.argv[1] == "fetch":
        from cadent import stt

        engine = stt.make_engine("parakeet", "parakeet-tdt-0.6b-v2", "cpu")
        print(f"fetched; loads on {engine.device}")
        return
    runpy.run_path(str(Path(__file__).resolve().parent.parent / "today.py"), run_name="__main__")


if __name__ == "__main__":
    main()
