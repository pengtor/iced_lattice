use std::time::{Duration, Instant};

pub struct Measurement {
    pub lattice: Duration,
    pub ironcalc: Duration,
}

pub fn compare<L, I>(
    repeats: usize,
    mut setup_lattice: impl FnMut() -> L,
    mut lattice: impl FnMut(&mut L) -> f64,
    mut setup_ironcalc: impl FnMut() -> I,
    mut ironcalc: impl FnMut(&mut I) -> f64,
) -> Measurement {
    let mut warm_lattice = setup_lattice();
    let value = lattice(&mut warm_lattice);
    let mut warm_ironcalc = setup_ironcalc();
    let ironcalc_value = ironcalc(&mut warm_ironcalc);
    assert_close(value, ironcalc_value);

    let mut lattice_times = Vec::with_capacity(repeats);
    let mut ironcalc_times = Vec::with_capacity(repeats);

    for _ in 0..repeats {
        let mut state = setup_lattice();
        let start = Instant::now();
        let value = lattice(&mut state);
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
