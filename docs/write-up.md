# Recalculating two cells out of a hundred thousand

*A spreadsheet engine is mostly a story about what it can skip.*

Open a spreadsheet with a hundred thousand rows and change one number. A naive
engine walks every formula in the workbook to discover that almost nothing
depended on what you touched. A better one knows what depends on what, and
recomputes only that. The difference is not a constant factor; it is the
difference between waiting and not waiting.

Lattice is a small spreadsheet engine and desktop app written in Rust. I built
it around that idea, then measured it against [IronCalc](https://github.com/ironcalc/ironcalc),
a mature open-source engine with its own dependency graph and a much larger
feature set. The benchmark suite and the raw numbers are in the repository; this
is what they say, including the parts that are not flattering.

## The design

Cells live in a sparse hash map, so an empty cell costs nothing. A formula is
parsed into an AST, compiled to flat bytecode, and run on a stack machine.
Compiling once and executing many times avoids walking a tree on every
recalculation.

Every formula records its precedents in a directed graph, and an edit walks the
reverse edges to find the cells that need to run again. Those cells are
levelised: anything at level zero can be evaluated immediately, anything that
depends on it waits for the next level. A level with more than one cell is
evaluated in parallel with rayon.

The part that matters most for large sheets is how ranges are represented.
Consider `=SUM(A1:A100000)`. The obvious implementation adds 100,000 edges from
the cells in the range to the formula. Lattice adds none. It stores one pair,
the range and the formula that watches it. When a cell changes, the engine asks
which watched ranges contain it, then dirties those formulas and their
dependents. One range, one entry, no matter how many rows it covers.

That choice has a cost: an edit scans the list of watched ranges. With a hundred
aggregates that is a hundred containment checks, which is nothing. With a
hundred thousand range formulas it would want an interval index. For the shapes
this engine is built for, it is the right trade.

## The test

The suite compares five operations, with both engines given identical cells and
asked for identical results. The harness builds each sheet outside the clock,
warms up once, runs five times and reports the median. The engines alternate so
a drifting CPU clock affects both. If the two engines disagree on a value, the
run stops rather than reporting numbers for two different calculations.

Reference run: Intel Core i5-1240P, Linux, rustc 1.98.1, release build.

| scenario | Lattice | IronCalc | ratio |
| --- | ---: | ---: | ---: |
| bulk load, 100,000 literals | 51.65 ms | 22.56 ms | 2.29x |
| build 20,000 formulas and calculate | 116.47 ms | 55.36 ms | 2.10x |
| edit one cell in a 100,000-row sheet | 1.69 ms | 10.43 ms | 0.16x |
| edit the head of a 5,000-cell chain | 3.13 ms | 1.06 ms | 2.95x |
| edit one cell watched by 100 SUM ranges | 96.16 µs | 10.94 ms | 0.009x |

Below 1.00 means Lattice was faster.

## What the numbers say

The incremental edit is the case the design was for. The sheet holds 100,000
numbers, a `SUM` over all of them, and two formulas hanging off the sum. Change
one number in the middle and Lattice recomputes four cells: the edited cell, the
aggregate, and its two dependents. Everything else is left alone. That takes
1.69 ms, most of which is the aggregate reading its 100,000 inputs. IronCalc
takes 10.43 ms through its `set_user_input` then `evaluate` path.

The range-aggregate case is more extreme. One hundred `SUM` formulas each cover
a different 1,000-row window. Editing a cell disturbs exactly one of them.
Lattice does it in 96 µs; IronCalc's public evaluate path takes 10.94 ms. Some
of that gap is Lattice's range watches, and some is that IronCalc re-evaluates
the workbook rather than the dirty subset. Both are true, and the benchmark
measures the API as documented, not an internal fast path that may exist.

Then there is the other half.

Loading 100,000 literals takes Lattice 51.65 ms against IronCalc's 22.56 ms.
`set_input` does dependency bookkeeping and runs the recalculation path even for
a plain number. Building 20,000 formulas is similarly about twice as slow,
because Lattice parses and calculates each formula as it arrives while IronCalc
defers to a single `evaluate` pass. And a 5,000-cell chain, where every cell
genuinely has to be recomputed, is 2.95x slower: Lattice's per-formula
evaluation costs more.

That last one is the useful result. A benchmark that only showed wins would not
tell me where to work next. The engine is fast when it can skip work and slow
when it cannot. The fixes are clear: a batched insertion path for literals, a
cheaper per-formula evaluator, and perhaps a deferred build mode so a workbook
can be loaded before anything is calculated.

## What this is not

This is one machine and one sample of five runs. It is not a general claim that
Lattice beats IronCalc. IronCalc reads and writes XLSX, carries formatting and
number formats, and implements far more of the function catalogue. None of that
was exercised. The comparison is five operations chosen because they are what
interactive use feels like.

The numbers and methodology, including the caveats in more detail, are in
[`docs/benchmarks.md`](benchmarks.md). The suite is
[`benchmarks/compare`](../benchmarks/compare), and it runs in about a minute:

```sh
cargo run -p lattice-bench --release
```

If you run it on your own machine, trust the ratios more than the milliseconds.
