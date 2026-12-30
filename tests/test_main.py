"""Entry-point behavior: the CUDA support-pack PATH prepend (M3 packaging, #47), the
BLAS thread cap and the full-speed request."""

import os
import subprocess
import sys
from pathlib import Path
from types import ModuleType, SimpleNamespace

import pytest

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
    from cadent import platform

    order = []

    class RecordingAppModule(ModuleType):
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


def test_main_keeps_the_process_at_full_speed_before_the_app_is_built(monkeypatch):
    from cadent import platform

    order = []
    app_module = ModuleType("cadent.app")
    app_module.CadentApp = lambda: (
        order.append("app built") or SimpleNamespace(run=lambda: 0))
    monkeypatch.setitem(sys.modules, "cadent.app", app_module)
    monkeypatch.setattr(entry, "_enable_cuda_support_pack", lambda: None)
    monkeypatch.setattr(entry, "_setup_logging", lambda: None)
    monkeypatch.setattr(platform, "current", lambda: SimpleNamespace(
        single_instance=SimpleNamespace(acquire=lambda: True),
        desktop=SimpleNamespace(keep_full_speed=lambda: order.append("full speed"))))

    assert entry.main() == 0
    assert order == ["full speed", "app built"]


REPO = Path(__file__).resolve().parent.parent

REPORT_THE_CAP_NUMPY_LOADS_UNDER = """
import dataclasses, os, runpy, sys
from types import SimpleNamespace

seen = []

class Spy:
    def find_spec(self, name, path=None, target=None):
        if name == "numpy":
            seen.append(os.environ.get("OPENBLAS_NUM_THREADS"))

sys.meta_path.insert(0, Spy())

from cadent import platform

platform.pin(dataclasses.replace(
    platform.current(), single_instance=SimpleNamespace(acquire=lambda: False)))
try:
    {start}
except SystemExit:
    pass
assert "cadent.app" in sys.modules
print(seen, os.environ.get("OPENBLAS_NUM_THREADS"))
"""


def _cap_seen_by_numpy(start, **env):
    inherited = {k: v for k, v in os.environ.items() if k != "OPENBLAS_NUM_THREADS"}
    script = REPORT_THE_CAP_NUMPY_LOADS_UNDER.replace("{start}", start)
    return subprocess.run([sys.executable, "-c", script], capture_output=True, text=True,
                          check=True, cwd=REPO, env={**inherited, **env}).stdout.strip()


@pytest.mark.parametrize("start", [
    "runpy.run_module('cadent', run_name='__main__')",
    "runpy.run_path('packaging/entry.py', run_name='__main__')",
    "from cadent.__main__ import main; main()",
], ids=["python -m cadent", "frozen", "cadent script"])
def test_numpy_first_loads_with_one_blas_thread(start):
    """And the cap is gone afterwards, so nothing Cadent opens inherits it."""
    assert _cap_seen_by_numpy(start) == "['1'] None"


def test_a_blas_cap_the_user_set_is_kept():
    start = "from cadent.__main__ import main; main()"
    assert _cap_seen_by_numpy(start, OPENBLAS_NUM_THREADS="3") == "['3'] 3"
