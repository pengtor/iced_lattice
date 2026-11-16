import json
import subprocess
from pathlib import Path

import pytest

from lattice_bench_mcp.benchmark import BenchmarkError
from lattice_bench_mcp.config import BENCHMARK_BINARY
from lattice_bench_mcp.counters import (
    BUILD_COMMAND,
    COUNTER_EVENTS,
    COUNTER_SCOPE,
    parse_perf_counters,
    read_counters,
)

PERF_OK = """\
1000;;cycles;100;100.00
2500;;instructions;100;100.00
10;;cache-misses;100;100.00
4;;dTLB-load-misses;100;100.00
"""
PERF_UNSUPPORTED = """\
1000;;cycles;100;100.00
2500;;instructions;100;100.00
<not supported>;;cache-misses;0;100.00
4;;dTLB-load-misses;100;100.00
"""


def test_parse_perf_counters_reads_all_events_and_commas():
    output = (
        "1,000;;cycles;1;100.00\n"
        "2,500;;instructions;1;100.00\n"
        "10;;cache-misses;1;100.00\n"
        "4;;dTLB-load-misses;1;100.00\n"
    )

    assert parse_perf_counters(output) == {
        "cycles": 1_000,
        "instructions": 2_500,
        "cache-misses": 10,
        "dTLB-load-misses": 4,
    }


def test_parse_perf_counters_rejects_unsupported_event():
    with pytest.raises(BenchmarkError, match="cache-misses"):
        parse_perf_counters(PERF_UNSUPPORTED)


def test_missing_perf_is_clear_and_does_not_build(monkeypatch):
    def forbidden(*args, **kwargs):
        raise AssertionError("no command should run when perf is missing")

    monkeypatch.setattr("lattice_bench_mcp.counters.shutil.which", lambda name: None)
    monkeypatch.setattr("lattice_bench_mcp.counters.subprocess.run", forbidden)

    with pytest.raises(BenchmarkError, match="perf was not found"):
        read_counters(1_000)


def test_build_is_kept_out_of_perf_run(monkeypatch, tmp_path):
    calls = []

    def fake_run(command, **options):
        calls.append((command, options))
        if command[0] == "cargo":
            return subprocess.CompletedProcess(command, 0, "", "Finished build")
        if command[0] == "/usr/bin/perf":
            return subprocess.CompletedProcess(command, 0, "fill output", PERF_OK)
        raise AssertionError(f"unexpected command: {command}")

    monkeypatch.setattr(
        "lattice_bench_mcp.counters.shutil.which", lambda name: "/usr/bin/perf"
    )
    monkeypatch.setattr("lattice_bench_mcp.counters.subprocess.run", fake_run)
    monkeypatch.setattr("lattice_bench_mcp.measurements.MEASUREMENTS_DIR", tmp_path)

    result = read_counters(1_000)

    assert calls[0][0] == list(BUILD_COMMAND)
    assert calls[1][0] == [
        "/usr/bin/perf",
        "stat",
        "--field-separator=;",
        "-e",
        ",".join(COUNTER_EVENTS),
        "--",
        str(BENCHMARK_BINARY),
        "1000",
    ]
    assert calls[1][1]["env"]["LC_ALL"] == "C"
    assert "shell" not in calls[0][1]
    assert "shell" not in calls[1][1]

    assert result["raw_counts"] == {
        "cycles": 1_000,
        "instructions": 2_500,
        "cache-misses": 10,
        "dTLB-load-misses": 4,
    }
    assert result["ipc"] == pytest.approx(2.5)
    assert result["counter_scope"] == COUNTER_SCOPE

    saved_path = Path(result["measurement_file"])
    assert saved_path.parent == tmp_path
    saved = json.loads(saved_path.read_text(encoding="utf-8"))
    assert saved["run_id"] == result["run_id"]
    assert saved["timestamp_utc"] == result["timestamp_utc"]
    assert saved["stdout"] == "fill output"
    assert saved["stderr"] == PERF_OK


def test_unsupported_counter_is_an_error_and_not_saved(monkeypatch, tmp_path):
    def fake_run(command, **options):
        if command[0] == "cargo":
            return subprocess.CompletedProcess(command, 0, "", "Finished build")
        return subprocess.CompletedProcess(command, 0, "", PERF_UNSUPPORTED)

    monkeypatch.setattr(
        "lattice_bench_mcp.counters.shutil.which", lambda name: "/usr/bin/perf"
    )
    monkeypatch.setattr("lattice_bench_mcp.counters.subprocess.run", fake_run)
    monkeypatch.setattr("lattice_bench_mcp.measurements.MEASUREMENTS_DIR", tmp_path)

    with pytest.raises(BenchmarkError, match="cache-misses"):
        read_counters(1_000)

    assert list(tmp_path.iterdir()) == []
