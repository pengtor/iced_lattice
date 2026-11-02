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
        .unwrap_or_else(|error| {
            panic!("ironcalc could not set ({row}, {col}) to {input:?}: {error}")
        });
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

/// Builds a sheet where every row has a literal and a formula reading it.
/// This is the "open a calculated workbook" path: parse N formulas, link
/// them, and produce N values.
pub fn build_formulas(repeats: usize, rows: u32) -> Measurement {
    compare(
        repeats,
        || (),
        |_| {
            let mut sheet = Sheet::new();
            for row in 0..rows {
                sheet.set_input(CellRef::new(row, 0), "1");
                sheet.set_input(CellRef::new(row, 1), &format!("=A{}+1", row + 1));
            }
            lattice_number(&sheet, rows - 1, 1)
        },
        || (),
        |_| {
            let mut model = workbook();
            for row in 0..rows {
                set(&mut model, row, 0, "1");
                set(&mut model, row, 1, &format!("=A{}+1", row + 1));
            }
            model.evaluate();
            ironcalc_number(&model, rows - 1, 1)
        },
    )
}

/// A large sheet with one aggregate at the top and a short chain hanging off
/// it. The edit is a single literal in the middle of the column; the question
/// is how much either engine recomputes for it.
pub fn incremental_edit(repeats: usize, rows: u32) -> Measurement {
    let setup_lattice = || {
        let mut sheet = Sheet::new();
        for row in 0..rows {
            sheet.set_input(CellRef::new(row, 0), "1");
        }
        sheet.set_input(CellRef::new(0, 1), &format!("=SUM(A1:A{rows})"));
        sheet.set_input(CellRef::new(0, 2), "=B1*2");
        sheet.set_input(CellRef::new(0, 3), "=C1+1");
        sheet
    };

    let setup_ironcalc = || {
        let mut model = workbook();
        for row in 0..rows {
            set(&mut model, row, 0, "1");
        }
        set(&mut model, 0, 1, &format!("=SUM(A1:A{rows})"));
        set(&mut model, 0, 2, "=B1*2");
        set(&mut model, 0, 3, "=C1+1");
        model.evaluate();
        model
    };

    compare(
        repeats,
        setup_lattice,
        |sheet| {
            sheet.set_input(CellRef::new(rows / 2, 0), "2");
            lattice_number(sheet, 0, 3)
        },
        setup_ironcalc,
        |model| {
            set(model, rows / 2, 0, "2");
            model.evaluate();
            ironcalc_number(model, 0, 3)
        },
    )
}

/// A chain where each cell reads the one above it. Editing the head dirties
/// every cell in the chain; there is no way to be incremental about that.
pub fn deep_chain(repeats: usize, rows: u32) -> Measurement {
    let setup_lattice = || {
        let mut sheet = Sheet::new();
        sheet.set_input(CellRef::new(0, 0), "1");
        for row in 1..rows {
            sheet.set_input(CellRef::new(row, 0), &format!("=A{}+1", row));
        }
        sheet
    };

    let setup_ironcalc = || {
        let mut model = workbook();
        set(&mut model, 0, 0, "1");
        for row in 1..rows {
            set(&mut model, row, 0, &format!("=A{}+1", row));
        }
        model.evaluate();
        model
    };

    compare(
        repeats,
        setup_lattice,
        |sheet| {
            sheet.set_input(CellRef::new(0, 0), "2");
            lattice_number(sheet, rows - 1, 0)
        },
        setup_ironcalc,
        |model| {
            set(model, 0, 0, "2");
            model.evaluate();
            ironcalc_number(model, rows - 1, 0)
        },
    )
}

/// One column of numbers covered by many non-overlapping SUM ranges. Editing
/// a cell in one window should only disturb that window's aggregate, so this
/// exercises range watching rather than deep dependency chains.
pub fn range_aggregates(repeats: usize, rows: u32, aggregates: u32) -> Measurement {
    let window = rows / aggregates;
    assert!(
        window > 0,
        "range_aggregates needs at least one row per aggregate"
    );

    let setup_lattice = || {
        let mut sheet = Sheet::new();
        for row in 0..rows {
            sheet.set_input(CellRef::new(row, 1), "1");
        }
        for aggregate in 0..aggregates {
            let start = aggregate * window + 1;
            let end = (aggregate + 1) * window;
            sheet.set_input(
                CellRef::new(aggregate, 2),
                &format!("=SUM(B{start}:B{end})"),
            );
        }
        sheet
    };

    let setup_ironcalc = || {
        let mut model = workbook();
        for row in 0..rows {
            set(&mut model, row, 1, "1");
        }
        for aggregate in 0..aggregates {
            let start = aggregate * window + 1;
            let end = (aggregate + 1) * window;
            set(&mut model, aggregate, 2, &format!("=SUM(B{start}:B{end})"));
        }
        model.evaluate();
        model
    };

    let edited_row = rows / 2;
    let touched = edited_row / window;
    compare(
        repeats,
        setup_lattice,
        |sheet| {
            sheet.set_input(CellRef::new(edited_row, 1), "2");
            lattice_number(sheet, touched, 2)
        },
        setup_ironcalc,
        |model| {
            set(model, edited_row, 1, "2");
            model.evaluate();
            ironcalc_number(model, touched, 2)
        },
    )
}
