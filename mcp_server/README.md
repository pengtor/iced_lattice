# Lattice benchmark MCP server

This package exposes one MCP tool today: `run_benchmark(rows)`.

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

The tests replace Cargo with a fake subprocess. They check the exact argv, the
parser, persistence, a failed Cargo run, a missing Cargo executable, and that
invalid rows are rejected before `subprocess.run` is reached.

## What a successful call does

1. Validates `rows` as an integer in `[1000, 400000]`.
2. Runs the fixed command `cargo run --release -p engine --example recalc_bench -- <rows>` from the repository root, without a shell.
3. Requires the example's three edit rounds, converts each Rust duration to nanoseconds, and takes the median as the headline edit time.
4. Derives `time_per_row_ns` from that median, records the subprocess wall time separately, and saves the complete record.
5. Returns a compact JSON result with its `run_id`, UTC timestamp, and measurement file path.

The example's edit timing covers one `set_input` call and its incremental
recalculation. It excludes filling the sheet; the reported `process_time_ms`
includes Cargo and the whole benchmark process.

## Records

Each successful call writes `measurements/<run_id>.json`. The file keeps the
command, cwd, parsed rounds, full stdout/stderr, and the generated run ID and
UTC timestamp. A returned claim should cite the run ID. The directory is
gitignored; keep local copies of records you need to cite.

## DSH connection

`mcp_bundle/` is a configuration-only DSH bundle that registers this server as
`mcp__lattice_bench__run_benchmark`. On this NixOS host, `pnpm` was missing from
the harness PATH and Corepack's native pnpm could not run, so the profile's
`plugin-manager` row points at a JS-only pnpm 10.28.2 installed under
`/home/tori/.cache/lattice-pnpm`. That is only needed to install or update the
bundle, not to run the benchmark tool.
