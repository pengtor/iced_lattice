import asyncio
import subprocess

import pytest
from fastmcp import Client
from fastmcp.exceptions import ToolError

from lattice_bench_mcp.server import mcp

OUTPUT = """\
edit A50001 (round 0): 1.0ms \u2014 dirty 2, levels 2, recomputed 2
edit A50002 (round 1): 1.2ms \u2014 dirty 2, levels 2, recomputed 2
edit A50003 (round 2): 1.1ms \u2014 dirty 2, levels 2, recomputed 2
"""


def call_tool(name, rows):
    async def call():
        async with Client(mcp) as client:
            return await client.call_tool(name, {"rows": rows})

    return asyncio.run(call())


@pytest.mark.parametrize("rows", [999, 400_001, "100000", 100_000.0, True])
def test_tool_rejects_bad_rows_without_running_cargo(monkeypatch, rows):
    def forbidden(*args, **kwargs):
        raise AssertionError("cargo must not run for invalid rows")

    monkeypatch.setattr("lattice_bench_mcp.benchmark.subprocess.run", forbidden)

    with pytest.raises(ToolError) as excinfo:
        call_tool("run_benchmark", rows)

    assert "run_benchmark" in str(excinfo.value)


def test_tool_returns_the_saved_measurement(monkeypatch, tmp_path):
    def fake_run(command, **options):
        return subprocess.CompletedProcess(command, 0, OUTPUT, "")

    monkeypatch.setattr("lattice_bench_mcp.benchmark.subprocess.run", fake_run)
    monkeypatch.setattr("lattice_bench_mcp.measurements.MEASUREMENTS_DIR", tmp_path)

    result = call_tool("run_benchmark", 100_000)

    measured = result.structured_content
    assert measured["run_id"].startswith("run_benchmark-")
    assert measured["rows"] == 100_000
    assert measured["edit_time_ns"] == 1_100_000
    assert measured["time_per_row_ns"] == pytest.approx(11.0)
    assert str(tmp_path) in measured["measurement_file"]


@pytest.mark.parametrize("rows", [999, 400_001, "100000", 100_000.0, True])
def test_read_counters_rejects_bad_rows_without_running_perf(monkeypatch, rows):
    def forbidden(*args, **kwargs):
        raise AssertionError("perf must not run for invalid rows")

    monkeypatch.setattr(
        "lattice_bench_mcp.counters.shutil.which", lambda name: "/usr/bin/perf"
    )
    monkeypatch.setattr("lattice_bench_mcp.counters.subprocess.run", forbidden)

    with pytest.raises(ToolError) as excinfo:
        call_tool("read_counters", rows)

    assert "read_counters" in str(excinfo.value)


def test_read_counters_reports_missing_perf_through_mcp(monkeypatch):
    monkeypatch.setattr("lattice_bench_mcp.counters.shutil.which", lambda name: None)

    with pytest.raises(ToolError, match="perf was not found"):
        call_tool("read_counters", 1_000)
