//! Human-readable and machine-readable results.
//!
//! Absolute timings belong to the machine that produced them. The ratio and
//! the per-operation cost are the parts that travel, so both are reported
//! alongside the totals, and the metadata says which toolchain and commit
//! produced the numbers.

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use serde_json::json;

use crate::harness::Measurement;
use crate::scenarios::IRONCALC_VERSION;

pub struct ScenarioResult {
    pub scenario: String,
    pub unit: &'static str,
    pub ops: u64,
    pub lattice: Duration,
    pub ironcalc: Duration,
}

impl ScenarioResult {
    pub fn new(
        scenario: impl Into<String>,
        unit: &'static str,
        ops: u64,
        measurement: Measurement,
    ) -> ScenarioResult {
        ScenarioResult {
            scenario: scenario.into(),
            unit,
            ops,
            lattice: measurement.lattice,
            ironcalc: measurement.ironcalc,
        }
    }

    fn ratio(&self) -> f64 {
        self.lattice.as_secs_f64() / self.ironcalc.as_secs_f64()
    }

    fn per_op(&self, total: Duration) -> f64 {
        total.as_secs_f64() * 1e9 / self.ops as f64
    }

    pub fn json(&self) -> serde_json::Value {
        json!({
            "scenario": self.scenario,
            "unit": self.unit,
            "ops": self.ops,
            "lattice_ms": round(self.lattice.as_secs_f64() * 1e3, 3),
            "ironcalc_ms": round(self.ironcalc.as_secs_f64() * 1e3, 3),
            "lattice_ns_per_op": round(self.per_op(self.lattice), 1),
            "ironcalc_ns_per_op": round(self.per_op(self.ironcalc), 1),
            "ratio": round(self.ratio(), 3),
        })
    }

    fn csv_line(&self) -> String {
        format!(
            "{},{},{},{:.3},{:.3},{:.1},{:.1},{:.3}",
            self.scenario,
            self.unit,
            self.ops,
            self.lattice.as_secs_f64() * 1e3,
            self.ironcalc.as_secs_f64() * 1e3,
            self.per_op(self.lattice),
            self.per_op(self.ironcalc),
            self.ratio()
        )
    }
}

pub fn print(results: &[ScenarioResult], repeats: usize) {
    println!("Lattice benchmark suite");
    println!(
        "lattice {} ({}) · ironcalc_base {IRONCALC_VERSION} · {}",
        env!("CARGO_PKG_VERSION"),
        commit(),
        platform()
    );
    println!("{repeats} repeats, median, one warm-up each; ratio is lattice / ironcalc");
    println!();
    println!(
        "{:<34} {:>12} {:>12} {:>18} {:>8}",
        "scenario", "lattice", "ironcalc", "per op (lat / ic)", "ratio"
    );
    println!("{}", "-".repeat(88));
    for result in results {
        let per_op = format!(
            "{} / {}",
            rate(result.per_op(result.lattice)),
            rate(result.per_op(result.ironcalc))
        );
        println!(
            "{:<34} {:>12} {:>12} {:>18} {:>8}",
            result.scenario,
            duration(result.lattice),
            duration(result.ironcalc),
            per_op,
            format!("{:.2}x", result.ratio())
        );
    }
    println!();
    println!("A ratio below 1.00 means Lattice was faster.");
}

pub fn write(results: &[ScenarioResult], repeats: usize) -> std::io::Result<PathBuf> {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("results");
    std::fs::create_dir_all(&directory)?;

    let json_path = directory.join("results.json");
    let document = json!({
        "suite": "lattice-bench",
        "lattice": {
            "version": env!("CARGO_PKG_VERSION"),
            "commit": commit(),
        },
        "ironcalc_base": IRONCALC_VERSION,
        "toolchain": {
            "rustc": rustc(),
            "platform": platform(),
        },
        "repeats": repeats,
        "results": results.iter().map(ScenarioResult::json).collect::<Vec<_>>(),
    });
    std::fs::write(
        &json_path,
        serde_json::to_string_pretty(&document).unwrap() + "\n",
    )?;

    let csv_path = directory.join("results.csv");
    let mut csv = String::from(
        "scenario,unit,ops,lattice_ms,ironcalc_ms,lattice_ns_per_op,ironcalc_ns_per_op,ratio\n",
    );
    for result in results {
        csv.push_str(&result.csv_line());
        csv.push('\n');
    }
    std::fs::write(&csv_path, csv)?;

    Ok(directory)
}

fn round(value: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    (value * scale).round() / scale
}

/// A per-operation cost, in whatever unit keeps it readable.
fn rate(nanos: f64) -> String {
    if nanos < 1_000.0 {
        format!("{nanos:.1} ns")
    } else if nanos < 1_000_000.0 {
        format!("{:.2} µs", nanos / 1e3)
    } else {
        format!("{:.2} ms", nanos / 1e6)
    }
}

fn duration(duration: Duration) -> String {
    let nanos = duration.as_nanos();
    if nanos < 1_000 {
        format!("{nanos} ns")
    } else if nanos < 1_000_000 {
        format!("{:.2} µs", nanos as f64 / 1e3)
    } else if nanos < 1_000_000_000 {
        format!("{:.2} ms", nanos as f64 / 1e6)
    } else {
        format!("{:.2} s", nanos as f64 / 1e9)
    }
}

fn platform() -> String {
    let mut command = Command::new("rustc");
    command.arg("-vV");
    let info = output(&mut command).unwrap_or_default();
    info.lines()
        .find_map(|line| line.strip_prefix("host: "))
        .map(str::to_string)
        .unwrap_or_else(|| format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS))
}

fn rustc() -> String {
    output(Command::new("rustc").arg("--version")).unwrap_or_else(|| "unknown rustc".into())
}

fn commit() -> String {
    let mut command = Command::new("git");
    command
        .args(["rev-parse", "--short", "HEAD"])
        .current_dir(env!("CARGO_MANIFEST_DIR"));
    output(&mut command).unwrap_or_else(|| "unknown commit".into())
}

fn output(command: &mut Command) -> Option<String> {
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!text.is_empty()).then_some(text)
}
