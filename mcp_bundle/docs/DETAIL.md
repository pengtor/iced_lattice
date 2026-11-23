# Lattice benchmark measurements

This bundle connects the local `lattice-bench-mcp` stdio server to the agent.

It exposes `run_benchmark(rows)`:

- `rows` must be an integer from 1,000 to 400,000.
- It runs exactly `cargo run --release -p engine --example recalc_bench -- <rows>` and accepts no other shell command.
- It returns the median of the three edit rounds, the time per row, each round's timing, and the process wall time.
- The edit timing covers one `set_input` call and its incremental recalculation. It excludes filling the sheet.
- Every successful measurement is saved as JSON under `measurements/` with a UTC timestamp and a unique run ID.

Requirements and limits: the server uses this checkout's `.venv`, Cargo, and the release build cache. Only `run_benchmark` is exposed in this version.
