//! The comparison scenarios. Lattice is on the left, IronCalc on the right.

use engine::{CellRef, Sheet, Value};
use ironcalc_base::cell::CellValue;
use ironcalc_base::Model;

use crate::harness::{compare, Measurement};

pub const IRONCALC_VERSION: &str = "0.9.1";

fn lattice_number(sheet: &Sheet, row: u32, col: u32) -> f64 {
    match sheet.value(CellRef::new(row, col)) {
        Value::Number(n) => n,
        other => panic!("lattice: expected a number at ({row}, {col}), got {other:?}"),
    }
}

fn workbook() -> Model<'static> {
    Model::new_empty("bench", "en", "UTC", "en").expect("ironcalc could not build a workbook")
}

/// One-based rows and columns, which is what IronCalc's API takes.
fn set(model: &mut Model<'static>, row: u32, col: u32, input: &str) {
    model
        .set_user_input(0, row as i32 + 1, col as i32 + 1, input.to_string())
        .unwrap_or_else(|error| panic!("ironcalc could not set ({row}, {col}) to {input:?}: {error}"));
}

fn ironcalc_number(model: &Model<'static>, row: u32, col: u32) -> f64 {
    match model.get_cell_value_by_index(0, row as i32 + 1, col as i32 + 1) {
        Ok(CellValue::Number(n)) => n,
        other => panic!("ironcalc: expected a number at ({row}, {col}), got {other:?}"),
    }
}

/// Loads a column of plain numbers. This is the cost of opening a data-only
/// sheet, with no formulas to parse or dependencies to track.
pub fn bulk_load(repeats: usize, rows: u32) -> Measurement {
    compare(
        repeats,
        || (),
        |_| {
            let mut sheet = Sheet::new();
            for row in 0..rows {
                sheet.set_input(CellRef::new(row, 0), "1");
            }
            lattice_number(&sheet, rows - 1, 0)
        },
        || (),
        |_| {
            let mut model = workbook();
            for row in 0..rows {
                set(&mut model, row, 0, "1");
            }
            model.evaluate();
            ironcalc_number(&model, rows - 1, 0)
        },
    )
}
