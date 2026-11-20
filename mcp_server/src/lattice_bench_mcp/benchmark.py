from __future__ import annotations

import re
import statistics
import subprocess
import time
from dataclasses import asdict, dataclass
from decimal import Decimal
from typing import Any

from .config import BENCHMARK_TIMEOUT_SECONDS, REPO_ROOT
from .measurements import new_run_identity, save_measurement
from .validation import validate_rows

BENCHMARK_COMMAND = (
    "cargo",
    "run",
    "--release",
    "-p",
    "engine",
    "--example",
    "recalc_bench",
    "--",
)
EXPECTED_EDIT_ROUNDS = 3

_EDIT_LINE = re.compile(
    r"^edit\s+(?P<cell>[A-Z]+[0-9]+)\s+\(round\s+(?P<round>[0-9]+)\):\s+"
    r"(?P<duration>\S+)\s+\u2014\s+dirty\s+(?P<dirty>[0-9]+),\s+levels\s+"
    r"(?P<levels>[0-9]+),\s+recomputed\s+(?P<recomputed>[0-9]+)$"
)
_DURATION = re.compile(
    r"^(?P<value>[0-9]+(?:\.[0-9]+)?)(?P<unit>ns|\u00b5s|\u03bcs|ms|s)$"
)
_UNIT_TO_NS = {
    "ns": Decimal(1),
    "\u00b5s": Decimal(1_000),
    "\u03bcs": Decimal(1_000),
    "ms": Decimal(1_000_000),
    "s": Decimal(1_000_000_000),
}


class BenchmarkError(RuntimeError):
    pass


@dataclass(frozen=True)
class EditRound:
    round: int
    cell: str
    time_ns: int
    dirty: int
    levels: int
    recomputed: int


def duration_to_ns(text: str) -> int:
    match = _DURATION.fullmatch(text)
    if match is None:
        raise BenchmarkError(f"could not parse benchmark duration {text!r}")
    value = Decimal(match["value"]) * _UNIT_TO_NS[match["unit"]]
    return int(value)


def parse_edit_rounds(stdout: str) -> list[EditRound]:
    rounds: list[EditRound] = []
    for raw_line in stdout.splitlines():
        line = raw_line.strip()
        if not line.startswith("edit "):
            continue
        match = _EDIT_LINE.fullmatch(line)
        if match is None:
            raise BenchmarkError(f"unrecognised edit timing line: {line!r}")
        rounds.append(
            EditRound(
                round=int(match["round"]),
                cell=match["cell"],
                time_ns=duration_to_ns(match["duration"]),
                dirty=int(match["dirty"]),
                levels=int(match["levels"]),
                recomputed=int(match["recomputed"]),
            )
        )
    if not rounds:
        raise BenchmarkError("benchmark produced no edit timings; refusing to report a number")
    if len(rounds) != EXPECTED_EDIT_ROUNDS:
        raise BenchmarkError(
            f"expected {EXPECTED_EDIT_ROUNDS} edit timings, got {len(rounds)}; "
            "refusing to report a partial result"
        )
    return rounds


def run_benchmark(rows: int) -> dict[str, Any]:
    rows = validate_rows(rows)
    command = [*BENCHMARK_COMMAND, str(rows)]
    started = time.monotonic()
    try:
        completed = subprocess.run(
            command,
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            timeout=BENCHMARK_TIMEOUT_SECONDS,
            check=False,
        )
    except FileNotFoundError as exc:
        raise BenchmarkError("cargo was not found on PATH; cannot run the benchmark") from exc
    except subprocess.TimeoutExpired as exc:
        raise BenchmarkError(
            f"benchmark did not finish within {BENCHMARK_TIMEOUT_SECONDS} seconds"
        ) from exc
    except OSError as exc:
        raise BenchmarkError(f"could not start the benchmark command: {exc}") from exc
    process_time_ms = (time.monotonic() - started) * 1_000

    if completed.returncode != 0:
        detail = (completed.stderr or "").strip()
        if len(detail) > 2_000:
            detail = "..." + detail[-2_000:]
        raise BenchmarkError(
            f"benchmark command failed with exit code {completed.returncode}: {detail}"
        )

    rounds = parse_edit_rounds(completed.stdout)
    edit_times = [item.time_ns for item in rounds]
    edit_time_ns = statistics.median(edit_times)
    run_id, timestamp = new_run_identity("run_benchmark")

    record = {
        "schema_version": 1,
        "run_id": run_id,
        "timestamp_utc": timestamp,
        "tool": "run_benchmark",
        "rows": rows,
        "command": command,
        "cwd": str(REPO_ROOT),
        "process_time_ms": process_time_ms,
        "edit_time_ns": edit_time_ns,
        "edit_time_ms": edit_time_ns / 1_000_000,
        "time_per_row_ns": edit_time_ns / rows,
        "edit_time_basis": f"median of {len(edit_times)} edit rounds",
        "edit_rounds": [asdict(item) for item in rounds],
        "stdout": completed.stdout,
        "stderr": completed.stderr,
    }
    path = save_measurement(record)

    return {
        "schema_version": record["schema_version"],
        "run_id": record["run_id"],
        "timestamp_utc": record["timestamp_utc"],
        "tool": record["tool"],
        "rows": record["rows"],
        "command": record["command"],
        "edit_time_ns": record["edit_time_ns"],
        "edit_time_ms": record["edit_time_ms"],
        "time_per_row_ns": record["time_per_row_ns"],
        "edit_time_basis": record["edit_time_basis"],
        "edit_rounds": record["edit_rounds"],
        "process_time_ms": record["process_time_ms"],
        "measurement_file": str(path),
    }
