import os
from pathlib import Path

_DEFAULT_REPO_ROOT = Path(__file__).resolve().parents[3]

REPO_ROOT = Path(os.environ.get("LATTICE_REPO_ROOT", _DEFAULT_REPO_ROOT)).resolve()
MEASUREMENTS_DIR = Path(
    os.environ.get("LATTICE_MEASUREMENTS_DIR", REPO_ROOT / "measurements")
).resolve()
_target_override = os.environ.get("CARGO_TARGET_DIR")
TARGET_DIR = Path(_target_override) if _target_override else REPO_ROOT / "target"
if not TARGET_DIR.is_absolute():
    TARGET_DIR = REPO_ROOT / TARGET_DIR
TARGET_DIR = TARGET_DIR.resolve()
BENCHMARK_BINARY = TARGET_DIR / "release" / "examples" / "recalc_bench"

BENCHMARK_TIMEOUT_SECONDS = 600
COUNTER_TIMEOUT_SECONDS = 300
