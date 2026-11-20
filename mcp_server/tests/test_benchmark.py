import json
import subprocess
from pathlib import Path

import pytest

from lattice_bench_mcp.benchmark import (
    BENCHMARK_COMMAND,
    BenchmarkError,
    duration_to_ns,
    parse_edit_rounds,
    run_benchmark,
)
from lattice_bench_mcp.config import BENCHMARK_TIMEOUT_SECONDS, REPO_ROOT

SAMPLE_OUTPUT = """\
fill 100000 cells: 55.755315ms
add whole-column aggregate: 2.025046ms
edit A50001 (round 0): 1.387283ms \u2014 dirty 2, levels 2, recomputed 2
edit A50002 (round 1): 1.44661ms \u2014 dirty 2, levels 2, recomputed 2
edit A50003 (round 2): 1.672677ms \u2014 dirty 2, levels 2, recomputed 2
full recalculation: 69.974148ms \u2014 recomputed 100001 in 2 levels
serialise: 30.634144ms (9189054 bytes)
"""


@pytest.mark.parametrize(
    ("text", "expected_ns"),
    [
        ("500ns", 500),
        ("90.51\u00b5s", 90_510),
        ("1.5ms", 1_500_000),
        ("1.25s", 1_250_000_000),
    ],
)
def test_duration_units_are_converted_without_estimating(text, expected_ns):
    assert duration_to_ns(text) == expected_ns


def test_parser_reads_every_edit_round():
    rounds = parse_edit_rounds(SAMPLE_OUTPUT)

    assert [item.round for item in rounds] == [0, 1, 2]
    assert [item.cell for item in rounds] == ["A50001", "A50002", "A50003"]
    assert [item.time_ns for item in rounds] == [1_387_283, 1_446_610, 1_672_677]
    assert rounds[0].dirty == 2
    assert rounds[0].levels == 2
    assert rounds[0].recomputed == 2


def test_parser_refuses_output_without_edit_timings():
    with pytest.raises(BenchmarkError, match="no edit timings"):
        parse_edit_rounds("fill 1000 cells: 1ms\n")


def test_parser_refuses_partial_edit_rounds():
    first_edit = next(
        line for line in SAMPLE_OUTPUT.splitlines() if line.startswith("edit ")
    )
    with pytest.raises(BenchmarkError, match="expected 3 edit timings"):
        parse_edit_rounds(first_edit)


def test_run_benchmark_uses_fixed_argv_and_persists_the_run(monkeypatch, tmp_path):
    calls = []

    def fake_run(command, **options):
        calls.append((command, options))
        return subprocess.CompletedProcess(command, 0, SAMPLE_OUTPUT, "Finished build")

    monkeypatch.setattr("lattice_bench_mcp.benchmark.subprocess.run", fake_run)
    monkeypatch.setattr("lattice_bench_mcp.measurements.MEASUREMENTS_DIR", tmp_path)

    result = run_benchmark(100_000)

    command, options = calls[0]
    assert command == [
        "cargo",
        "run",
        "--release",
        "-p",
        "engine",
        "--example",
        "recalc_bench",
        "--",
        "100000",
    ]
    assert command[:-1] == list(BENCHMARK_COMMAND)
    assert options["cwd"] == REPO_ROOT
    assert options["timeout"] == BENCHMARK_TIMEOUT_SECONDS
    assert "shell" not in options

    assert result["edit_time_basis"] == "median of 3 edit rounds"
    assert result["edit_time_ns"] == 1_446_610
    assert result["edit_time_ms"] == pytest.approx(1.44661)
    assert result["time_per_row_ns"] == pytest.approx(14.4661)
    assert "stdout" not in result

    saved_path = Path(result["measurement_file"])
    assert saved_path.parent == tmp_path
    saved = json.loads(saved_path.read_text(encoding="utf-8"))
    assert saved["run_id"] == result["run_id"]
    assert saved["timestamp_utc"] == result["timestamp_utc"]
    assert saved["stdout"] == SAMPLE_OUTPUT
    assert saved["edit_rounds"] == result["edit_rounds"]


def test_failed_cargo_run_is_an_error_and_is_not_saved(monkeypatch, tmp_path):
    def fake_run(command, **options):
        return subprocess.CompletedProcess(command, 101, "", "error: build failed")

    monkeypatch.setattr("lattice_bench_mcp.benchmark.subprocess.run", fake_run)
    monkeypatch.setattr("lattice_bench_mcp.measurements.MEASUREMENTS_DIR", tmp_path)

    with pytest.raises(BenchmarkError, match="exit code 101"):
        run_benchmark(100_000)

    assert list(tmp_path.iterdir()) == []


def test_missing_cargo_is_a_clear_error(monkeypatch):
    def missing_run(command, **options):
        raise FileNotFoundError("cargo")

    monkeypatch.setattr("lattice_bench_mcp.benchmark.subprocess.run", missing_run)

    with pytest.raises(BenchmarkError, match="cargo was not found"):
        run_benchmark(1_000)
