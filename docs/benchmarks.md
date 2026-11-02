# Benchmarks

Lattice's engine, measured against [IronCalc](https://github.com/ironcalc/ironcalc),
another open-source spreadsheet engine written in Rust. The comparison lives in
[`benchmarks/compare`](../benchmarks/compare); the numbers below come from
[`results.json`](../benchmarks/compare/results/results.json), which records the
commit, compiler and platform that produced them.

This is a measurement of five specific operations, not a verdict on either
engine. IronCalc is older, supports XLSX, formatting and a much larger function
set; Lattice is a small engine built around one idea, described below.

## Summary

Reference run: Intel Core i5-1240P, 16 threads, Linux 7.1.3, rustc 1.98.1,
`--release`, five repeats, median after one warm-up.

| scenario | Lattice | IronCalc | ratio |
| --- | ---: | ---: | ---: |
| bulk load, 100,000 literal cells | 46.26 ms | 19.09 ms | 2.42x |
| build 20,000 formulas and calculate | 105.10 ms | 50.71 ms | 2.07x |
| edit one cell in a 100,000-row sheet | 1.49 ms | 9.53 ms | 0.16x |
| edit the head of a 5,000-cell chain | 2.83 ms | 0.97 ms | 2.92x |
| edit one cell watched by 100 SUM ranges | 90.51 µs | 9.74 ms | 0.009x |

Ratio is Lattice divided by IronCalc, so **below 1.00 means Lattice was
faster**. Lattice wins when an edit touches few cells, and by a wide margin
when the few cells are aggregates over ranges. IronCalc wins when the whole
workbook has to be built or evaluated.

## What the harness does

Each scenario supplies both engines with the same cells and the same edit, and
asks both for the same resulting value. If the values differ, the run aborts
instead of reporting numbers for two different calculations.

The sheet is built in an untimed setup step, with two exceptions: the two
"build" scenarios time construction, because getting from an empty process to a
calculated workbook is the operation being measured. Each engine then gets one
untimed warm-up. The timed part runs five times and the **median** is reported.
The engines alternate so a drifting CPU clock hits both.

Only wall-clock time in the public API is measured. That includes string
allocation where the API takes an owned `String`, parsing, dependency
bookkeeping and evaluation. It excludes file I/O and drawing.

## Scenarios

| scenario | sheet | timed operation |
| --- | --- | --- |
| bulk load | 100,000 rows, column A all `1` | create the workbook, insert every literal, calculate |
| build formulas | 20,000 rows, A literal, B `=A<row>+1` | create the workbook, insert 40,000 cells, calculate |
| incremental edit | 100,000 literals in A; `B1=SUM(A1:A100000)`, `C1=B1*2`, `D1=C1+1` | set `A50001` to `2`, read `D1` |
| deep chain | `A1=1`, `A2=A1+1`, ... through `A5000` | set `A1` to `2`, read `A5000` |
| range aggregates | 100,000 literals in B; 100 `SUM` formulas over consecutive 1,000-row windows | set `B50001` to `2`, read that window's sum |

The first two measure throughput. The last three measure recalculation after a
single edit, which is the case a spreadsheet spends most of its interactive
life in.

## Reading the numbers

### Bulk load: IronCalc is about twice as fast

Inserting a literal into Lattice still goes through `set_input`, which clears
and rebuilds that cell's precedents in the dependency graph and runs the
recalculation path. IronCalc's literal insertion does less bookkeeping. This is
a real cost of Lattice's design, not a timing artifact. A batched insertion API
that skips the per-cell recalculation would close much of the gap, and is the
obvious next improvement.

### Build formulas: the split between load and calculate matters

Lattice parses and evaluates each formula as it is entered, so the 105 ms
already contains the calculation. IronCalc stores formulas and does one
`evaluate()` pass at the end, so its 51 ms is the same end-to-end job with a
different internal schedule. The honest comparison is time to a calculated
workbook, and on that Lattice is about 2x slower.

### Incremental edit: the reason Lattice exists

The edit changes one cell. Lattice's dirty set is four cells: the edited cell,
the `SUM` that watches the range, and its two dependents. The aggregate still
has to read its 100,000 inputs, and that scan is where most of the 1.49 ms goes.
IronCalc's `set_user_input` followed by `evaluate()` takes 9.53 ms, about six
times longer.

The separate `engine` example makes the same point without the comparison:

```
edit A50001: 1.51ms — dirty 2, levels 2, recomputed 2
```

That sheet has one aggregate and no dependent chain, so exactly two cells are
recomputed in a 100,001-cell workbook.

### Deep chain: all the work is unavoidable, and IronCalc does it faster

Editing the head of a 5,000-cell chain dirties every cell in it. There is no
incrementality to win. Lattice evaluates the 5,000 formulas in about 2.83 ms;
IronCalc does the same in 0.97 ms. Lattice's per-formula evaluation is roughly
three times more expensive, and this scenario isolates that cost. It is the
clearest place where the engine needs work.

### Range aggregates: the widest gap

Each `SUM` watches a 1,000-row range. Lattice records one range watch per
formula instead of 1,000 individual dependency edges, and the edited cell only
dirties the one aggregate whose window contains it. The result is 91 µs against
IronCalc's 9.74 ms.

Two things are being measured here at once: Lattice's range watches and the
fact that IronCalc's public `evaluate()` path re-evaluates the workbook rather
than the dirty subset. The scenario is a fair comparison of the documented
API, but it is not a claim that IronCalc cannot be incremental internally.

## Caveats

- **One machine, one sample.** Medians of five runs on a desktop that was doing
  other things. No confidence intervals, no pinned CPU frequency. A second run
  of the same suite at the same commit moved every absolute time by 6 to 15
  percent and no ratio by more than 0.05x, which is the expected spread for a
  machine that is not pinned. Rerun before drawing conclusions about small
  differences.
- **Different APIs.** IronCalc's `set_user_input` takes an owned `String`;
  Lattice's `set_input` takes `&str`. Each engine's own API cost is included.
- **IronCalc is doing more in general.** It reads and writes XLSX, carries cell
  styles and number formats, and implements a much larger function catalogue.
  None of that is exercised here.
- **`evaluate()` is the comparison point.** That is IronCalc's documented way to
  recalculate after a change. If it has a cheaper internal incremental path,
  this harness does not use it.
- **Lattice's eager recalculation is a choice.** `set_input` calculates
  immediately. A deferred API would move work from the "build" scenario into an
  explicit recalculation call without changing the total.
- **Threads.** Lattice evaluates levels with more than one cell in parallel with
  rayon. IronCalc runs single-threaded in this harness. The scenarios where
  Lattice loses are not explained by thread count; the dirty sets are small.
- **Release build, thin LTO.** The workspace's `[profile.release]` is used.

## Reproducing

```sh
cargo run -p lattice-bench --release                 # full sizes
cargo run -p lattice-bench --release -- --quick      # smaller sheets, 3 repeats
cargo run -p lattice-bench --release -- --repeats=9  # more samples
cargo run -p lattice-bench --release -- --no-write   # print only
```

The suite writes `results.json` and `results.csv` next to its `Cargo.toml`. The
scenario sizes are in `benchmarks/compare/src/main.rs`; the operations
themselves are in `benchmarks/compare/src/scenarios.rs`.

Machine-independent output is limited to the ratio and per-operation cost. The
JSON also records the commit, compiler and platform so a result can be tied to
the code that produced it.
