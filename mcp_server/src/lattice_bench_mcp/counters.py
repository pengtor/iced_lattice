from __future__ import annotations

import os
import shutil
import subprocess
from typing import Any

from .benchmark import BenchmarkError
from .config import BENCHMARK_BINARY, COUNTER_TIMEOUT_SECONDS, REPO_ROOT
from .measurements import new_run_identity, save_measurement
from .validation import validate_rows

BUILD_COMMAND = (
    "cargo",
    "build",
    "--release",
    "-p",
    "engine",
    "--example",
    "recalc_bench",
)
COUNTER_EVENTS = (
    "cycles",
    "instructions",
    "cache-misses",
    "dTLB-load-misses",
)
PERF_FIELD_SEPARATOR = ";"
COUNTER_SCOPE = "whole process, including filling the sheet and every benchmark operation"


def parse_perf_counters(output: str) -> dict[str, int]:
    counts: dict[str, int] = {}
    rejected: dict[str, str] = {}
    for raw_line in output.splitlines():
        fields = raw_line.strip().split(PERF_FIELD_SEPARATOR)
        if len(fields) < 3:
            continue
        value = fields[0].strip()
        event = fields[2].strip()
        if event not in COUNTER_EVENTS:
            continue
        normalized = value.replace(",", "")
        if normalized.isdigit():
            counts[event] = int(normalized)
        else:
            rejected[event] = value
    missing = [event for event in COUNTER_EVENTS if event not in counts]
    if missing:
        details = []
        for event in missing:
            if event in rejected:
                details.append(f"{event} ({rejected[event]})")
            else:
                details.append(event)
        raise BenchmarkError(
            "perf did not return usable counts for: "
            + ", ".join(details)
            + "; refusing to estimate"
        )
    return counts


def read_counters(rows: int) -> dict[str, Any]:
    rows = validate_rows(rows)
    perf_path = shutil.which("perf")
    if perf_path is None:
        raise BenchmarkError(
            "perf was not found on PATH; read_counters needs Linux perf. "
            "No counters were measured"
        )

    try:
        build = subprocess.run(
            list(BUILD_COMMAND),
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            timeout=COUNTER_TIMEOUT_SECONDS,
            check=False,
        )
    except FileNotFoundError as exc:
        raise BenchmarkError("cargo was not found on PATH; cannot build the benchmark") from exc
    except subprocess.TimeoutExpired as exc:
        raise BenchmarkError(
            f"benchmark build did not finish within {COUNTER_TIMEOUT_SECONDS} seconds"
        ) from exc
    except OSError as exc:
        raise BenchmarkError(f"could not start the benchmark build: {exc}") from exc

    if build.returncode != 0:
        detail = (build.stderr or "").strip()
        if len(detail) > 2_000:
            detail = "..." + detail[-2_000:]
        raise BenchmarkError(
            f"benchmark build failed with exit code {build.returncode}: {detail}"
        )
    if not BENCHMARK_BINARY.is_file():
        raise BenchmarkError(f"compiled benchmark was not found at {BENCHMARK_BINARY}")

    perf_command = [
        perf_path,
        "stat",
        f"--field-separator={PERF_FIELD_SEPARATOR}",
        "-e",
        ",".join(COUNTER_EVENTS),
        "--",
        str(BENCHMARK_BINARY),
        str(rows),
    ]
    environment = {**os.environ, "LC_ALL": "C"}
    try:
        measured = subprocess.run(
            perf_command,
            cwd=REPO_ROOT,
            env=environment,
            capture_output=True,
            text=True,
            timeout=COUNTER_TIMEOUT_SECONDS,
            check=False,
        )
    except FileNotFoundError as exc:
        raise BenchmarkError("perf was not found on PATH; no counters were measured") from exc
    except subprocess.TimeoutExpired as exc:
        raise BenchmarkError(
            f"perf run did not finish within {COUNTER_TIMEOUT_SECONDS} seconds"
        ) from exc
    except OSError as exc:
        raise BenchmarkError(f"could not start perf: {exc}") from exc

    if measured.returncode != 0:
        detail = (measured.stderr or "").strip()
        if len(detail) > 2_000:
            detail = "..." + detail[-2_000:]
        raise BenchmarkError(
            f"perf stat failed with exit code {measured.returncode}: {detail}"
        )

    counts = parse_perf_counters(measured.stderr)
    if counts["cycles"] <= 0 or counts["instructions"] <= 0:
        raise BenchmarkError(
            "perf reported zero cycles or instructions; refusing to compute IPC"
        )
    ipc = counts["instructions"] / counts["cycles"]
    run_id, timestamp = new_run_identity("read_counters")

    record = {
        "schema_version": 1,
        "run_id": run_id,
        "timestamp_utc": timestamp,
        "tool": "read_counters",
        "rows": rows,
        "build_command": list(BUILD_COMMAND),
        "perf_command": perf_command,
        "binary": str(BENCHMARK_BINARY),
        "cwd": str(REPO_ROOT),
        "raw_counts": counts,
        "ipc": ipc,
        "counter_scope": COUNTER_SCOPE,
        "build_stdout": build.stdout,
        "build_stderr": build.stderr,
        "stdout": measured.stdout,
        "stderr": measured.stderr,
    }
    path = save_measurement(record)

    return {
        "schema_version": record["schema_version"],
        "run_id": record["run_id"],
        "timestamp_utc": record["timestamp_utc"],
        "tool": record["tool"],
        "rows": record["rows"],
        "raw_counts": record["raw_counts"],
        "ipc": record["ipc"],
        "counter_scope": record["counter_scope"],
        "perf_command": record["perf_command"],
        "measurement_file": str(path),
    }
