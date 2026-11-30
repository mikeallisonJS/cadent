"""Cadent — fully-local push-to-talk AI dictation for Windows and macOS."""

from importlib.metadata import PackageNotFoundError, version

try:
    __version__ = version("cadent")
except PackageNotFoundError:
    __version__ = "0.0.0"
