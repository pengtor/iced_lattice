mod harness;
mod scenarios;

fn main() {
    let measurement = scenarios::bulk_load(3, 10_000);
    println!("lattice   {:?}", measurement.lattice);
    println!("ironcalc  {:?}", measurement.ironcalc);
    println!("value     {}", measurement.value);
}
