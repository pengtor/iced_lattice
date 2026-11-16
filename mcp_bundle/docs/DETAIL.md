# Lattice benchmark measurements

This bundle connects the local `lattice-bench-mcp` stdio server to the agent.

It exposes two tools. Both accept `rows` as an integer from 1,000 to 400,000.

`run_benchmark(rows)`:

- Runs exactly `cargo run --release -p engine --example recalc_bench -- <rows>` and accepts no other shell command.
- Returns the median of the three edit rounds, the time per row, each round's timing, and the process wall time.
- The edit timing covers one `set_input` call and its incremental recalculation. It excludes filling the sheet.

`read_counters(rows)`:

- Builds the example first, then runs the compiled binary directly under `perf stat`.
- Collects cycles, instructions, cache-misses and dTLB-load-misses, and returns the raw counts and IPC.
- The counters cover the whole program, including filling the sheet, not just the edit.
- A missing `perf` executable or an unsupported counter returns a clear error; no value is estimated.

Every successful measurement is saved as JSON under `measurements/` with a UTC
timestamp and a unique run ID. Requirements and limits: the server uses this
checkout's `.venv`, Cargo, and the release build cache. `read_counters` also
needs Linux `perf` on `PATH`.
