//! Compares Lattice's recalculation engine with IronCalc.
//!
//! Run with `cargo run -p lattice-bench --release`. `--quick` uses smaller
//! sheets and three repeats; `--no-write` keeps the run out of
//! `benchmarks/results`. `--repeats=N` changes the sample count.

mod harness;
mod report;
mod scenarios;

use report::ScenarioResult;

struct Config {
    load_rows: u32,
    formula_rows: u32,
    edit_rows: u32,
    chain_rows: u32,
    aggregate_rows: u32,
    aggregates: u32,
    repeats: usize,
    write: bool,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            load_rows: 100_000,
            formula_rows: 20_000,
            edit_rows: 100_000,
            chain_rows: 5_000,
            aggregate_rows: 100_000,
            aggregates: 100,
            repeats: 5,
            write: true,
        }
    }
}

impl Config {
    fn quick() -> Config {
        Config {
            load_rows: 10_000,
            formula_rows: 2_000,
            edit_rows: 10_000,
            chain_rows: 1_000,
            aggregate_rows: 10_000,
            aggregates: 20,
            repeats: 3,
            write: true,
        }
    }
}

fn main() {
    let config = parse_args();
    let repeats = config.repeats;

    let results = vec![
        ScenarioResult::new(
            format!("bulk load ({} cells)", config.load_rows),
            "cell",
            u64::from(config.load_rows),
            scenarios::bulk_load(repeats, config.load_rows),
        ),
        ScenarioResult::new(
            format!("build {} formulas", config.formula_rows),
            "formula",
            u64::from(config.formula_rows),
            scenarios::build_formulas(repeats, config.formula_rows),
        ),
        ScenarioResult::new(
            format!("incremental edit (1 of {})", config.edit_rows),
            "edit",
            1,
            scenarios::incremental_edit(repeats, config.edit_rows),
        ),
        ScenarioResult::new(
            format!("deep chain ({} cells)", config.chain_rows),
            "edit",
            1,
            scenarios::deep_chain(repeats, config.chain_rows),
        ),
        ScenarioResult::new(
            format!(
                "range aggregates ({} x {})",
                config.aggregates,
                config.aggregate_rows / config.aggregates
            ),
            "edit",
            1,
            scenarios::range_aggregates(repeats, config.aggregate_rows, config.aggregates),
        ),
    ];

    report::print(&results, repeats);
    if config.write {
        match report::write(&results, repeats) {
            Ok(directory) => println!(
                "\nwrote {} and {}",
                directory.join("results.json").display(),
                directory.join("results.csv").display()
            ),
            Err(error) => eprintln!("\ncould not write results: {error}"),
        }
    }
}

fn parse_args() -> Config {
    let mut config = Config::default();
    for argument in std::env::args().skip(1) {
        match argument.as_str() {
            "--quick" => config = Config::quick(),
            "--no-write" => config.write = false,
            "--help" | "-h" => {
                println!("usage: bench [--quick] [--no-write] [--repeats=N]");
                std::process::exit(0);
            }
            other => {
                if let Some(value) = other.strip_prefix("--repeats=") {
                    config.repeats = value
                        .parse()
                        .unwrap_or_else(|_| panic!("--repeats needs a number, got {value:?}"));
                    assert!(config.repeats > 0, "at least one repeat is needed");
                } else {
                    panic!("unknown argument {other:?}; try --help");
                }
            }
        }
    }
    config
}
