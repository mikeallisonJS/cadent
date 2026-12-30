"""Entry point: `python -m cadent` or the `cadent` script."""

from __future__ import annotations

import logging
import os
import sys

_BLAS_THREADS = "OPENBLAS_NUM_THREADS"


def _import_numpy_without_a_thread_pool() -> None:
    if _BLAS_THREADS in os.environ:
        return
    os.environ[_BLAS_THREADS] = "1"
    try:
        import numpy  # noqa: F401
    finally:
        del os.environ[_BLAS_THREADS]


def _enable_cuda_support_pack() -> None:
    from . import gpu_pack

    gpu_pack.activate_installed()


def _setup_logging() -> None:
    from .config import DATA_DIR

    DATA_DIR.mkdir(parents=True, exist_ok=True)
    logging.basicConfig(
        filename=DATA_DIR / "cadent.log",
        level=logging.DEBUG,
        format="%(asctime)s %(levelname)s %(name)s: %(message)s",
    )


def main() -> int:
    _import_numpy_without_a_thread_pool()
    _enable_cuda_support_pack()
    from .app import CadentApp
    from .platform import current

    if not current().single_instance.acquire():
        print("Cadent is already running.", file=sys.stderr)
        return 1
    _setup_logging()
    current().desktop.keep_full_speed()
    logging.getLogger(__name__).info("Cadent starting (frozen=%s)",
                                     getattr(sys, "frozen", False))
    app = CadentApp()
    return app.run()


if __name__ == "__main__":
    sys.exit(main())
