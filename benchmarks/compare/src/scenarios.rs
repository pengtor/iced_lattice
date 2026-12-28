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
