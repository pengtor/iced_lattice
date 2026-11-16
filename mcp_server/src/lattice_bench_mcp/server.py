from typing import Annotated

from fastmcp import FastMCP
from fastmcp.exceptions import ToolError
from pydantic import Field

from .benchmark import BenchmarkError, run_benchmark as measure_benchmark
from .counters import read_counters as measure_counters
from .validation import MAX_ROWS, MIN_ROWS

mcp = FastMCP(
    "lattice-benchmark",
    instructions=(
        "Lattice benchmark tools. Every returned timing comes from a real run; "
        "never invent a number. Cite run_id and timestamp_utc when reporting a "
        "measurement. Counters cover the whole program, including filling the "
        "sheet, not just the edit. Tools accept only integer row counts and "
        "never accept shell commands."
    ),
    strict_input_validation=True,
)


@mcp.tool(
    description=(
        "Run Lattice's recalc_bench with a fixed cargo command.\n\n"
        "The command is always:\n"
        "cargo run --release -p engine --example recalc_bench -- <rows>\n\n"
        "Returns the median of the edit rounds timed by the example, the time per\n"
        "row, each individual edit round, and the run ID and timestamp. Edit time\n"
        "covers one set_input call and its incremental recalculation; it excludes\n"
        "filling the sheet and process/build overhead. The full record, including\n"
        "stdout and stderr, is saved under measurements/."
    )
)
def run_benchmark(
    rows: Annotated[
        int,
        Field(
            ge=MIN_ROWS,
            le=MAX_ROWS,
            description="Rows in the benchmark sheet, from 1,000 to 400,000.",
        ),
    ],
) -> dict:
    try:
        return measure_benchmark(rows)
    except (ValueError, BenchmarkError) as exc:
        raise ToolError(str(exc)) from exc
    except OSError as exc:
        raise ToolError(
            f"benchmark ran but its measurement could not be saved: {exc}"
        ) from exc


@mcp.tool(
    description=(
        "Build Lattice's recalc_bench and run the compiled example directly under\n"
        "perf stat for cycles, instructions, cache-misses and dTLB-load-misses.\n\n"
        "Building first keeps Cargo out of the counters. Returns the raw counts and\n"
        "instructions per cycle (IPC). The counters cover the whole program,\n"
        "including filling the sheet, not just the edit. Rows must be an integer\n"
        "from 1,000 to 400,000. If perf is missing or a counter is unsupported, the\n"
        "tool returns a clear error and never estimates a value. The full record is\n"
        "saved under measurements/."
    )
)
def read_counters(
    rows: Annotated[
        int,
        Field(
            ge=MIN_ROWS,
            le=MAX_ROWS,
            description="Rows in the benchmark sheet, from 1,000 to 400,000.",
        ),
    ],
) -> dict:
    try:
        return measure_counters(rows)
    except (ValueError, BenchmarkError) as exc:
        raise ToolError(str(exc)) from exc
    except OSError as exc:
        raise ToolError(
            f"counters were measured but the record could not be saved: {exc}"
        ) from exc
