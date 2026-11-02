//! CSV import and export.
//!
//! The reader follows RFC 4180, with three deliberate concessions: it accepts
//! a bare `\n` as a record separator as well as `\r\n`, it skips blank lines,
//! and it normalises `\r\n` inside a quoted field to `\n`.
//!
//! Quoting carries meaning on import: a quoted field is always text. That is
//! what lets a text cell holding `12` survive a round trip, since the writer
//! quotes text that would otherwise be read back as a number, boolean, error
//! or formula. Unquoted fields are typed by content, the same way the formula
//! bar types what you enter: numbers, `TRUE`/`FALSE`, error literals, and
//! `=`-prefixed formula source.
//!
//! Formulas are written as source when that source has no quote, delimiter or
//! newline in it. A formula that has one is written as its current value
//! instead, because quoting it would turn it into text on the way back in. CSV
//! has no way to say "a formula containing a comma"; trading the formula for
//! its value is the honest choice.

use std::path::Path;

use crate::addr::CellRef;
use crate::sheet::{parse_literal, Formula, Input, Sheet};
use crate::value::Value;
use crate::{MAX_COLS, MAX_ROWS};

pub const DEFAULT_DELIMITER: char = ',';

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CsvError {
    #[error("unterminated quoted field starting on line {line}")]
    UnterminatedQuote { line: usize },
    #[error("unexpected quote on line {line}")]
    UnexpectedQuote { line: usize },
    #[error("CSV is too large for a sheet: {rows} rows by {cols} columns")]
    TooLarge { rows: usize, cols: usize },
}

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("could not read file: {0}")]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Csv(#[from] CsvError),
}

/// One parsed field, with the quoting remembered so import can type it.
struct Field {
    text: String,
    quoted: bool,
}

/// Parses `text` into records of plain strings, discarding quoting.
///
/// Use this when the CSV is only data. [`to_sheet`] keeps the quoted/unquoted
/// distinction, which this function cannot.
pub fn parse(text: &str) -> Result<Vec<Vec<String>>, CsvError> {
    parse_with(text, DEFAULT_DELIMITER)
}

pub fn parse_with(text: &str, delimiter: char) -> Result<Vec<Vec<String>>, CsvError> {
    Ok(parse_fields(text, delimiter)?
        .into_iter()
        .map(|record| record.into_iter().map(|field| field.text).collect())
        .collect())
}

/// Reads CSV text into a new sheet, recalculating it once at the end.
pub fn to_sheet(text: &str) -> Result<Sheet, CsvError> {
    to_sheet_with(text, DEFAULT_DELIMITER)
}

pub fn to_sheet_with(text: &str, delimiter: char) -> Result<Sheet, CsvError> {
    let records = parse_fields(text, delimiter)?;

    let rows = records.len();
    let cols = records.iter().map(Vec::len).max().unwrap_or(0);
    if rows > MAX_ROWS as usize || cols > MAX_COLS as usize {
        return Err(CsvError::TooLarge { rows, cols });
    }

    let mut sheet = Sheet::new();
    for (row, record) in records.iter().enumerate() {
        for (col, field) in record.iter().enumerate() {
            if let Some(input) = input_of(field) {
                // Individual recalculations are cheap while the graph is still
                // small; the single pass at the end computes the real values
                // once every precedent is in place.
                sheet.set_input_value(CellRef::new(row as u32, col as u32), input);
            }
        }
    }
    sheet.recalculate_all();
    Ok(sheet)
}

/// Writes the sheet's used range as CSV, ending each record with `\n`.
pub fn from_sheet(sheet: &Sheet) -> String {
    from_sheet_with(sheet, DEFAULT_DELIMITER)
}

pub fn from_sheet_with(sheet: &Sheet, delimiter: char) -> String {
    let Some(bounds) = sheet.used_bounds() else {
        return String::new();
    };

    let mut out = String::new();
    for row in bounds.min_row..=bounds.max_row {
        let mut first = true;
        for col in bounds.min_col..=bounds.max_col {
            if !first {
                out.push(delimiter);
            }
            first = false;
            let (text, force_quote) = export_field(sheet, CellRef::new(row, col), delimiter);
            push_field(&mut out, &text, force_quote, delimiter);
        }
        out.push('\n');
    }
    out
}

pub fn load(path: impl AsRef<Path>) -> Result<Sheet, LoadError> {
    let text = std::fs::read_to_string(path)?;
    Ok(to_sheet(&text)?)
}

pub fn save(sheet: &Sheet, path: impl AsRef<Path>) -> Result<(), std::io::Error> {
    std::fs::write(path, from_sheet(sheet))
}

fn parse_fields(text: &str, delimiter: char) -> Result<Vec<Vec<Field>>, CsvError> {
    let mut records: Vec<Vec<Field>> = Vec::new();
    let mut record: Vec<Field> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut in_quotes = false;
    let mut closed_quote = false;
    let mut line = 1usize;
    let mut field_line = 1usize;

    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => {
                    in_quotes = false;
                    closed_quote = true;
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    line += 1;
                    field.push('\n');
                }
                '\n' => {
                    line += 1;
                    field.push('\n');
                }
                other => field.push(other),
            }
            continue;
        }

        if closed_quote {
            if c == delimiter {
                record.push(Field {
                    text: take(&mut field),
                    quoted,
                });
                quoted = false;
                closed_quote = false;
                field_line = line;
                continue;
            }
            if c == '\r' || c == '\n' {
                if c == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                line += 1;
                record.push(Field {
                    text: take(&mut field),
                    quoted,
                });
                records.push(take(&mut record));
                quoted = false;
                closed_quote = false;
                field_line = line;
                continue;
            }
            return Err(CsvError::UnexpectedQuote { line });
        }

        if c == delimiter {
            record.push(Field {
                text: take(&mut field),
                quoted,
            });
            quoted = false;
            field_line = line;
            continue;
        }

        if c == '\r' || c == '\n' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            line += 1;
            // A blank line is skipped rather than becoming a one-cell record.
            if !record.is_empty() || !field.is_empty() {
                record.push(Field {
                    text: take(&mut field),
                    quoted,
                });
                records.push(take(&mut record));
            }
            quoted = false;
            field_line = line;
            continue;
        }

        if c == '"' {
            if field.is_empty() && !quoted {
                in_quotes = true;
                quoted = true;
                field_line = line;
            } else {
                return Err(CsvError::UnexpectedQuote { line });
            }
            continue;
        }

        field.push(c);
    }

    if in_quotes {
        return Err(CsvError::UnterminatedQuote { line: field_line });
    }
    if !record.is_empty() || !field.is_empty() || quoted {
        record.push(Field {
            text: field,
            quoted,
        });
        records.push(record);
    }

    Ok(records)
}

fn take<T: Default>(value: &mut T) -> T {
    std::mem::take(value)
}

fn input_of(field: &Field) -> Option<Input> {
    let text = &field.text;
    // An empty field is an empty cell, quoted or not, as in a spreadsheet.
    if text.is_empty() {
        return None;
    }
    if field.quoted {
        return Some(Input::Literal(Value::Text(text.clone())));
    }
    if text.starts_with('=') {
        return Some(Input::Formula(Formula::new(text.clone())));
    }
    // Whitespace is data in CSV; `parse_literal` would trim it away.
    if text.starts_with(char::is_whitespace) || text.ends_with(char::is_whitespace) {
        return Some(Input::Literal(Value::Text(text.clone())));
    }
    Some(Input::Literal(parse_literal(text)))
}

fn export_field(sheet: &Sheet, cell: CellRef, delimiter: char) -> (String, bool) {
    let Some(stored) = sheet.cell(cell) else {
        return (String::new(), false);
    };
    match &stored.input {
        Input::Formula(formula) => {
            if formula.source.contains(delimiter)
                || formula.source.contains('"')
                || formula.source.contains(['\r', '\n'])
            {
                (stored.value.as_text(), false)
            } else {
                (formula.source.clone(), false)
            }
        }
        Input::Literal(Value::Text(text)) => (text.clone(), text_would_be_retyped(text)),
        Input::Literal(value) => (value.as_text(), false),
    }
}

/// True when an unquoted field would come back as something other than text.
fn text_would_be_retyped(text: &str) -> bool {
    if text.is_empty() || text.starts_with('=') {
        return !text.is_empty();
    }
    if text.starts_with(char::is_whitespace) || text.ends_with(char::is_whitespace) {
        return true;
    }
    !matches!(parse_literal(text), Value::Text(_))
}

fn needs_quote(text: &str, delimiter: char) -> bool {
    text.contains(delimiter)
        || text.contains('"')
        || text.contains(['\r', '\n'])
        || text.starts_with(char::is_whitespace)
        || text.ends_with(char::is_whitespace)
}

fn push_field(out: &mut String, text: &str, force_quote: bool, delimiter: char) {
    if force_quote || needs_quote(text, delimiter) {
        out.push('"');
        for c in text.chars() {
            if c == '"' {
                out.push('"');
            }
            out.push(c);
        }
        out.push('"');
    } else {
        out.push_str(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(a1: &str) -> CellRef {
        CellRef::parse_a1(a1).unwrap()
    }

    #[test]
    fn parses_plain_records() {
        let records = parse("a,b,c\n1,2,3\n").unwrap();
        assert_eq!(records, vec![vec!["a", "b", "c"], vec!["1", "2", "3"]]);
    }

    #[test]
    fn accepts_crlf_and_ignores_blank_lines() {
        let records = parse("a,b\r\n\r\n1,2\r\n\r\n").unwrap();
        assert_eq!(records, vec![vec!["a", "b"], vec!["1", "2"]]);
    }

    #[test]
    fn quoted_fields_keep_delimiters_quotes_and_newlines() {
        let records = parse("name,note\n\"Smith, Jane\",\"said \"\"hi\"\"\nsecond line\"").unwrap();
        assert_eq!(records[1][0], "Smith, Jane");
        assert_eq!(records[1][1], "said \"hi\"\nsecond line");
    }

    #[test]
    fn a_final_record_without_a_newline_is_kept() {
        assert_eq!(
            parse("a,b\nc,d").unwrap(),
            vec![vec!["a", "b"], vec!["c", "d"]]
        );
        assert_eq!(parse("\"a\"").unwrap(), vec![vec!["a"]]);
        assert_eq!(parse("").unwrap(), Vec::<Vec<String>>::new());
    }

    #[test]
    fn reports_unterminated_quotes_with_the_line_they_start_on() {
        assert_eq!(
            parse("a,b\nc,\"open\nstill open"),
            Err(CsvError::UnterminatedQuote { line: 2 })
        );
    }

    #[test]
    fn reports_a_quote_in_the_middle_of_an_unquoted_field() {
        assert_eq!(
            parse("a,b\"c").unwrap_err(),
            CsvError::UnexpectedQuote { line: 1 }
        );
        assert_eq!(
            parse("\"a\"x,b").unwrap_err(),
            CsvError::UnexpectedQuote { line: 1 }
        );
    }

    #[test]
    fn a_different_delimiter_and_tab_work() {
        let records = parse_with("a;b;c\n1;\"2;5\";3", ';').unwrap();
        assert_eq!(records, vec![vec!["a", "b", "c"], vec!["1", "2;5", "3"]]);
        assert_eq!(parse_with("a\tb", '\t').unwrap(), vec![vec!["a", "b"]]);
    }

    #[test]
    fn imports_typed_cells() {
        let sheet = to_sheet("name,qty,ok,err,total\nsage,12,TRUE,#N/A,=B2*2\n").unwrap();
        assert_eq!(sheet.value(cell("A1")), Value::Text("name".into()));
        assert_eq!(sheet.value(cell("B2")), Value::Number(12.0));
        assert_eq!(sheet.value(cell("C2")), Value::Bool(true));
        assert_eq!(
            sheet.value(cell("D2")),
            Value::Error(crate::error::ErrorKind::NA)
        );
        assert_eq!(sheet.value(cell("E2")), Value::Number(24.0));
        assert_eq!(sheet.formula_source(cell("E2")), Some("=B2*2"));
    }

    #[test]
    fn quoted_fields_stay_text_even_when_they_look_numeric() {
        let sheet = to_sheet("\"12\",12,\"TRUE\",TRUE\n").unwrap();
        assert_eq!(sheet.value(cell("A1")), Value::Text("12".into()));
        assert_eq!(sheet.value(cell("B1")), Value::Number(12.0));
        assert_eq!(sheet.value(cell("C1")), Value::Text("TRUE".into()));
        assert_eq!(sheet.value(cell("D1")), Value::Bool(true));
    }

    #[test]
    fn whitespace_and_empty_fields_are_preserved_as_data_or_absence() {
        let sheet = to_sheet("  padded  ,,\n").unwrap();
        assert_eq!(sheet.value(cell("A1")), Value::Text("  padded  ".into()));
        assert_eq!(sheet.len(), 1, "empty fields make no cells");
    }

    #[test]
    fn short_rows_leave_the_tail_empty() {
        let sheet = to_sheet("a,b,c\n1\n").unwrap();
        assert_eq!(sheet.value(cell("A2")), Value::Number(1.0));
        assert_eq!(sheet.value(cell("B2")), Value::Empty);
    }

    #[test]
    fn exports_the_used_range_and_quotes_what_needs_it() {
        let mut sheet = Sheet::new();
        sheet.set_input(cell("A1"), "name");
        sheet.set_input(cell("A2"), "Smith, Jane");
        sheet.set_input(cell("B2"), "=LEN(A2)");
        sheet.set_input(cell("C2"), "says \"hi\"");
        sheet.set_input(cell("D2"), "12");

        let csv = from_sheet(&sheet);
        assert_eq!(
            csv,
            "name,,,\n\"Smith, Jane\",=LEN(A2),\"says \"\"hi\"\"\",12\n"
        );
    }

    #[test]
    fn a_text_cell_that_looks_numeric_is_quoted_so_it_comes_back_as_text() {
        let mut sheet = Sheet::new();
        sheet.set_input(cell("A1"), "12");
        sheet.set_input_value(cell("A1"), Input::Literal(Value::Text("12".into())));
        sheet.set_input_value(cell("B1"), Input::Literal(Value::Text("TRUE".into())));

        assert_eq!(from_sheet(&sheet), "\"12\",\"TRUE\"\n");
        let back = to_sheet(&from_sheet(&sheet)).unwrap();
        assert_eq!(back.value(cell("A1")), Value::Text("12".into()));
        assert_eq!(back.value(cell("B1")), Value::Text("TRUE".into()));
    }

    #[test]
    fn formulas_with_delimiters_are_written_as_their_value() {
        let mut sheet = Sheet::new();
        sheet.set_input(cell("A1"), "1");
        sheet.set_input(cell("A2"), "2");
        sheet.set_input(cell("B1"), "=SUM(A1:A2)");
        sheet.set_input(cell("B2"), "=CONCAT(A1, \",\", A2)");

        let csv = from_sheet(&sheet);
        assert!(
            csv.contains("=SUM(A1:A2)"),
            "a simple formula keeps its source"
        );
        assert!(
            csv.contains("1,2"),
            "a formula with a comma falls back to its value"
        );
        assert!(
            !csv.contains("CONCAT"),
            "because quoting would turn it into text"
        );
    }

    #[test]
    fn round_trips_values_and_simple_formulas() {
        let mut sheet = Sheet::new();
        sheet.set_input(cell("A1"), "qty");
        sheet.set_input(cell("A2"), "12");
        sheet.set_input(cell("B1"), "=A2*2");
        sheet.set_input(cell("B2"), "TRUE");
        sheet.set_input(cell("C2"), "a text cell");
        sheet.set_input_value(cell("D2"), Input::Literal(Value::Text("0042".into())));

        let back = to_sheet(&from_sheet(&sheet)).unwrap();
        assert_eq!(back.value(cell("A2")), Value::Number(12.0));
        assert_eq!(back.formula_source(cell("B1")), Some("=A2*2"));
        assert_eq!(back.value(cell("B1")), Value::Number(24.0));
        assert_eq!(back.value(cell("B2")), Value::Bool(true));
        assert_eq!(back.value(cell("C2")), Value::Text("a text cell".into()));
        assert_eq!(back.value(cell("D2")), Value::Text("0042".into()));
    }

    #[test]
    fn an_empty_sheet_writes_nothing() {
        assert_eq!(from_sheet(&Sheet::new()), "");
        assert!(to_sheet("").unwrap().is_empty());
    }

    #[test]
    fn refuses_csv_larger_than_a_sheet() {
        let wide = "x,".repeat(MAX_COLS as usize);
        match to_sheet(&wide) {
            Err(CsvError::TooLarge { cols, .. }) => assert_eq!(cols, MAX_COLS as usize + 1),
            other => panic!("expected a too-large error, got {other:?}"),
        }
    }

    #[test]
    fn saves_and_loads_through_the_filesystem() {
        let dir = std::env::temp_dir().join(format!("lattice-csv-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sheet.csv");

        let sheet = to_sheet("bed,crop\nsouth,tomato\n").unwrap();
        save(&sheet, &path).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.value(cell("B2")), Value::Text("tomato".into()));

        std::fs::remove_file(&path).ok();
        std::fs::remove_dir(&dir).ok();
    }
}
