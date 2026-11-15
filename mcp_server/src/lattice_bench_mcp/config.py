import os
from pathlib import Path

_DEFAULT_REPO_ROOT = Path(__file__).resolve().parents[3]

REPO_ROOT = Path(os.environ.get("LATTICE_REPO_ROOT", _DEFAULT_REPO_ROOT)).resolve()
MEASUREMENTS_DIR = Path(
    os.environ.get("LATTICE_MEASUREMENTS_DIR", REPO_ROOT / "measurements")
).resolve()

BENCHMARK_TIMEOUT_SECONDS = 600
