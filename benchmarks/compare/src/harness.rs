//! Timing helpers shared by the scenarios.
//!
//! Each comparison runs a setup step (building the sheet) outside the clock and
//! an operation inside it. Both engines work on the same inputs and return the
//! same value; a mismatch aborts the run instead of reporting numbers for two
//! different calculations.

use std::time::{Duration, Instant};

pub struct Measurement {
    pub lattice: Duration,
    pub ironcalc: Duration,
    /// The value both engines produced, used as a correctness check.
    pub value: f64,
}

/// Runs `setup` untimed and `op` timed, `repeats` times, and returns the
/// median. One untimed warm-up run goes first, so allocation and page faults
/// from the first touch of the heap do not land in the sample.
///
/// The two engines are alternated so a drifting CPU clock affects both
/// equally.
pub fn compare<L, I>(
    repeats: usize,
    mut setup_lattice: impl FnMut() -> L,
    mut lattice: impl FnMut(&mut L) -> f64,
    mut setup_ironcalc: impl FnMut() -> I,
    mut ironcalc: impl FnMut(&mut I) -> f64,
) -> Measurement {
    let mut warm_lattice = setup_lattice();
    let mut value = lattice(&mut warm_lattice);
    let mut warm_ironcalc = setup_ironcalc();
    let ironcalc_value = ironcalc(&mut warm_ironcalc);
    assert_close(value, ironcalc_value);

    let mut lattice_times = Vec::with_capacity(repeats);
    let mut ironcalc_times = Vec::with_capacity(repeats);

    for _ in 0..repeats {
        let mut state = setup_lattice();
        let start = Instant::now();
        value = lattice(&mut state);
        lattice_times.push(start.elapsed());

        let mut state = setup_ironcalc();
        let start = Instant::now();
        let ironcalc_value = ironcalc(&mut state);
        ironcalc_times.push(start.elapsed());
        assert_close(value, ironcalc_value);
    }

    Measurement {
        lattice: median(&mut lattice_times),
        ironcalc: median(&mut ironcalc_times),
        value,
    }
}

fn median(times: &mut [Duration]) -> Duration {
    times.sort_unstable();
    times[times.len() / 2]
}

#[track_caller]
fn assert_close(lattice: f64, ironcalc: f64) {
    let scale = lattice.abs().max(ironcalc.abs()).max(1.0);
    assert!(
        (lattice - ironcalc).abs() <= 1e-9 * scale,
        "the engines disagree: lattice produced {lattice}, ironcalc produced {ironcalc}"
    );
}
