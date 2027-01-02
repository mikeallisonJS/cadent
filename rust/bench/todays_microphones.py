"""The microphones as today's Cadent names them, one to a line, by host API.

usage: uv run --frozen python rust/bench/todays_microphones.py

Calls what today's settings window calls for its list, `Recorder.list_devices`,
and prints each name with the PortAudio host API it came from. Today's app is
not started and no microphone is opened.
"""

from __future__ import annotations

import json

import sounddevice

from cadent.audio import Recorder


def main() -> int:
    apis = sounddevice.query_hostapis()
    for device in Recorder.list_devices():
        print(json.dumps({"api": apis[device["hostapi"]]["name"], "name": device["name"]}))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
