# Lattice benchmark MCP server

This package exposes two MCP tools: `run_benchmark(rows)` and
`read_counters(rows)`.

## Run

```sh
cd /home/tori/lattice
python3 -m venv .venv
.venv/bin/python -m pip install -e 'mcp_server[test]'
.venv/bin/python -m lattice_bench_mcp
```

The last command serves MCP over stdio. DSH launches it through
[`mcp_bundle/cordis.patch.yml`](../mcp_bundle/cordis.patch.yml).

## Test

```sh
cd /home/tori/lattice/mcp_server
/home/tori/lattice/.venv/bin/python -m pytest
```

The tests replace Cargo with a fake subprocess and `perf` with a fake command.
They check the exact argv, parsers, persistence, failed and missing Cargo,
invalid rows, missing `perf`, unsupported counters, and the MCP layer.

## What run_benchmark does

1. Validates `rows` as an integer in `[1000, 400000]`.
2. Runs the fixed command `cargo run --release -p engine --example recalc_bench -- <rows>` from the repository root, without a shell.
3. Requires the example's three edit rounds, converts each Rust duration to nanoseconds, and takes the median as the headline edit time.
4. Derives `time_per_row_ns` from that median, records the subprocess wall time separately, and saves the complete record.
5. Returns a compact JSON result with its `run_id`, UTC timestamp, and measurement file path.

The example's edit timing covers one `set_input` call and its incremental
recalculation. It excludes filling the sheet; the reported `process_time_ms`
includes Cargo and the whole benchmark process.

## What read_counters does

1. Validates `rows` as an integer in `[1000, 400000]`.
2. Checks that `perf` is on `PATH`.
3. Builds with `cargo build --release -p engine --example recalc_bench`.
4. Runs the compiled example directly under:
   `perf stat --field-separator=; -e cycles,instructions,cache-misses,dTLB-load-misses -- <binary> <rows>`.
5. Parses all four raw counters and computes IPC as instructions divided by cycles.
6. Saves the complete record and returns the raw counts and IPC.

Building first keeps Cargo out of the counters. The counters cover the whole
program, including filling the sheet and the other benchmark operations, not
just the edit. If `perf` is missing, any event is unsupported, or the output
does not contain usable counts, the tool returns a clear error and saves no
record. It never estimates a counter or IPC.

## Records

Each successful call writes `measurements/<run_id>.json`. The file keeps the
commands, cwd, parsed results, full stdout/stderr, and the generated run ID and
UTC timestamp. A returned claim should cite the run ID. The directory is
gitignored; keep local copies of records you need to cite.

## DSH connection

`mcp_bundle/` is a configuration-only DSH bundle that registers this server as
`mcp__lattice_bench__run_benchmark` and
`mcp__lattice_bench__read_counters`. On this NixOS host, `pnpm` was missing from
the harness PATH and Corepack's native pnpm could not run, so the profile's
`plugin-manager` row points at a JS-only pnpm 10.28.2 installed under
`/home/tori/.cache/lattice-pnpm`. That is only needed to install or update the
bundle, not to run the benchmark tools.
