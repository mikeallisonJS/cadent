"""Entry-point behavior: the CUDA support-pack PATH prepend (M3 packaging, #47)."""

import os

from cadent import __main__ as entry
from cadent import config as cfg
from cadent import gpu_pack


def test_cuda_dir_prepended_when_present(tmp_path, monkeypatch, pinned_win32_facts):
    cuda = tmp_path / "cuda"
    cuda.mkdir()
    for dll in gpu_pack.PACK_DLLS:
        (cuda / dll).write_bytes(b"MZ")
    monkeypatch.setattr(cfg, "CUDA_DIR", cuda)
    monkeypatch.setenv("PATH", "C:\\existing")

    entry._enable_cuda_support_pack()

    assert os.environ["PATH"] == f"{cuda}{os.pathsep}C:\\existing"


def test_path_untouched_when_no_support_pack(tmp_path, monkeypatch, pinned_win32_facts):
    monkeypatch.setattr(cfg, "CUDA_DIR", tmp_path / "cuda")
    monkeypatch.setenv("PATH", "C:\\existing")

    entry._enable_cuda_support_pack()

    assert os.environ["PATH"] == "C:\\existing"


def test_main_activates_the_support_pack_before_importing_the_app(monkeypatch):
    import sys
    import types
    from types import SimpleNamespace

    from cadent import platform

    order = []

    class RecordingAppModule(types.ModuleType):
        def __getattr__(self, name):
            if name != "CadentApp":
                raise AttributeError(name)
            order.append("app imported")
            return object

    monkeypatch.setitem(sys.modules, "cadent.app", RecordingAppModule("cadent.app"))
    monkeypatch.setattr(entry, "_enable_cuda_support_pack", lambda: order.append("pack"))
    already_running = SimpleNamespace(single_instance=SimpleNamespace(acquire=lambda: False))
    monkeypatch.setattr(platform, "current", lambda: already_running)

    assert entry.main() == 1
    assert order == ["pack", "app imported"]
