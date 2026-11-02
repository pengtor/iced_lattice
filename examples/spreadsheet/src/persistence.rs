
use std::path::{Path, PathBuf};

use iced::advanced::widget::operation::focusable;
use iced::advanced::widget::operation::text_input as text_ops;
use iced::advanced::widget::operate;
use iced::{Task, Vector};

use engine::Sheet;

use crate::application::NAME_PROMPT;
use crate::grid::CellRef;
use crate::state::{Lattice, Message, Notice, Selection};

const DEFAULT_NAME: &str = "Sheet1";
const NAME_LIMIT: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    Save,
    Open,
    ImportCsv,
    ExportCsv,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dialog {
    pub purpose: Purpose,
    pub text: String,
    pub error: Option<String>,
}

impl Dialog {
    pub(crate) fn verb(&self) -> &'static str {
        match self.purpose {
            Purpose::Save => "Save",
            Purpose::Open => "Open",
            Purpose::ImportCsv => "Import",
            Purpose::ExportCsv => "Export",
        }
    }

    pub(crate) fn title(&self) -> &'static str {
        match self.purpose {
            Purpose::Save => "Name this spreadsheet",
            Purpose::Open => "Open a spreadsheet",
            Purpose::ImportCsv => "Import a CSV file",
            Purpose::ExportCsv => "Export as CSV",
        }
    }

    pub(crate) fn placeholder(&self) -> &'static str {
        match self.purpose {
            Purpose::Save | Purpose::Open => "spreadsheet name",
            Purpose::ImportCsv | Purpose::ExportCsv => "CSV file name",
        }
    }

    pub(crate) fn hint(&self) -> String {
        let folder = "from the folder the program was started in";
        match self.purpose {
            Purpose::Save => {
                "Saved as <name>.json, next to the program. Ctrl+Shift+S renames it later.".to_string()
            }
            Purpose::Open => format!("Reads <name>.json {folder}."),
            Purpose::ImportCsv => format!(
                "Reads <name>.csv {folder}. The first row becomes row 1; quoted fields stay text."
            ),
            Purpose::ExportCsv => {
                "Writes <name>.csv with the sheet's used range, next to the program.".to_string()
            }
        }
    }
}

impl Lattice {
    fn file_path(&self, name: &str, extension: &str) -> PathBuf {
        self.folder.join(format!("{name}.{extension}"))
    }

    pub(crate) fn workbook_path(&self, name: &str) -> PathBuf {
        self.file_path(name, "json")
    }

    pub(crate) fn csv_path(&self, name: &str) -> PathBuf {
        self.file_path(name, "csv")
    }

    pub(crate) fn saved_workbooks(&self) -> Vec<String> {
        self.files_with_extension("json")
    }

    pub(crate) fn saved_csv_files(&self) -> Vec<String> {
        self.files_with_extension("csv")
    }

    fn files_with_extension(&self, extension: &str) -> Vec<String> {
        // read_dir needs "."; an empty path errors
        let folder = if self.folder.as_os_str().is_empty() {
            Path::new(".")
        } else {
            self.folder.as_path()
        };
        let Ok(entries) = std::fs::read_dir(folder) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let is_file = entry.file_type().map(|kind| kind.is_file()).unwrap_or(false);
                if !is_file || path.extension()? != extension {
                    return None;
                }
                // The settings file is a preference, not a workbook.
                if extension == "json"
                    && path.file_name().and_then(|name| name.to_str())
                        == Some(crate::settings::SETTINGS_FILE)
                {
                    return None;
                }
                Some(path.file_stem()?.to_string_lossy().into_owned())
            })
            .collect();
        names.sort();
        names.dedup();
        names.truncate(6);
        names
    }

    pub(crate) fn save(&mut self) -> Task<Message> {
        let settled = self.commit_edit(false);
        match self.name.clone() {
            Some(name) => {
                self.write_workbook(&name);
                settled
            }
            None => Task::batch([settled, self.open_dialog(Purpose::Save)]),
        }
    }

    pub(crate) fn save_as(&mut self) -> Task<Message> {
        let settled = self.commit_edit(false);
        Task::batch([settled, self.open_dialog(Purpose::Save)])
    }

    pub(crate) fn open(&mut self) -> Task<Message> {
        let settled = self.commit_edit(false);
        Task::batch([settled, self.open_dialog(Purpose::Open)])
    }

    pub(crate) fn import_csv(&mut self) -> Task<Message> {
        let settled = self.commit_edit(false);
        Task::batch([settled, self.open_dialog(Purpose::ImportCsv)])
    }

    pub(crate) fn export_csv(&mut self) -> Task<Message> {
        let settled = self.commit_edit(false);
        match self.name.clone() {
            Some(name) => {
                self.write_csv(&name);
                settled
            }
            None => Task::batch([settled, self.open_dialog(Purpose::ExportCsv)]),
        }
    }

    fn write_workbook(&mut self, name: &str) {
        let path = self.workbook_path(name);
        match engine::io::save(&self.sheet, &path, name) {
            Ok(()) => {
                self.name = Some(name.to_string());
                self.notice = Some(Notice::Info(format!(
                    "saved {} cells to {}",
                    self.sheet.len(),
                    path.display()
                )));
            }
            Err(error) => self.notice = Some(Notice::Problem(format!("save failed: {error}"))),
        }
    }

    fn write_csv(&mut self, name: &str) {
        let path = self.csv_path(name);
        match engine::csv::save(&self.sheet, &path) {
            Ok(()) => {
                self.name = Some(name.to_string());
                self.notice = Some(Notice::Info(format!(
                    "exported {} cells to {}",
                    self.sheet.len(),
                    path.display()
                )));
            }
            Err(error) => self.notice = Some(Notice::Problem(format!("export failed: {error}"))),
        }
    }

    fn read_csv(&mut self, name: &str) -> Result<(), engine::csv::LoadError> {
        let path = self.csv_path(name);
        let sheet = engine::csv::load(&path)?;
        let cells = sheet.len();

        self.sheet = sheet;
        self.grid.selection = Selection::single(CellRef::new(0, 0));
        self.editing = None;
        self.grid.scroll = Vector::new(0.0, 0.0);
        self.name = Some(name.to_string());
        self.notice = Some(Notice::Info(format!("imported {cells} cells from {}", path.display())));
        Ok(())
    }

    fn read_workbook(&mut self, name: &str) -> Result<(), engine::io::LoadError> {
        let path = self.workbook_path(name);
        let (sheet, saved_name) = engine::io::load_workbook(&path)?;
        let cells = sheet.len();

        self.sheet = sheet;
        self.grid.selection = Selection::single(CellRef::new(0, 0));
        self.editing = None;
        self.grid.scroll = Vector::new(0.0, 0.0);
        // File's own name wins; empty falls back to typed name
        self.name = Some(if saved_name.is_empty() { name.to_string() } else { saved_name });
        self.notice = Some(Notice::Info(format!("opened {} ({cells} cells)", path.display())));
        Ok(())
    }

    pub(crate) fn new_sheet(&mut self) {
        self.sheet = Sheet::new();
        self.grid.selection = Selection::single(CellRef::new(0, 0));
        self.editing = None;
        self.grid.scroll = Vector::new(0.0, 0.0);
        self.name = None;
        self.notice = Some(Notice::Info("new sheet".into()));
    }

    fn open_dialog(&mut self, purpose: Purpose) -> Task<Message> {
        self.dialog = Some(Dialog {
            purpose,
            text: self.name.clone().unwrap_or_else(|| DEFAULT_NAME.to_string()),
            error: None,
        });
        self.notice = None;
        Self::focus_dialog()
    }

    fn focus_dialog() -> Task<Message> {
        let id = iced::widget::Id::new(NAME_PROMPT);
        Task::batch([
            operate(focusable::focus(id.clone())),
            operate(text_ops::select_all(id)),
        ])
    }

    pub(crate) fn cancel_dialog(&mut self) -> Task<Message> {
        self.dialog = None;
        Self::unfocus()
    }

    fn set_dialog_error(&mut self, message: impl Into<String>) {
        if let Some(dialog) = &mut self.dialog {
            dialog.error = Some(message.into());
        }
    }

    pub(crate) fn submit_dialog(&mut self) -> Task<Message> {
        let Some(dialog) = self.dialog.clone() else {
            return Task::none();
        };
        let Some(name) = Self::sanitize_name(&dialog.text) else {
            self.set_dialog_error("a spreadsheet needs a name");
            return Task::none();
        };

        match dialog.purpose {
            Purpose::Save => {
                self.dialog = None;
                self.write_workbook(&name);
                Self::unfocus()
            }
            // Failed open keeps the prompt open to fix the name
            Purpose::Open => match self.read_workbook(&name) {
                Ok(()) => {
                    self.dialog = None;
                    Self::unfocus()
                }
                Err(error) => {
                    self.set_dialog_error(error.to_string());
                    Task::none()
                }
            },
            Purpose::ImportCsv => match self.read_csv(&name) {
                Ok(()) => {
                    self.dialog = None;
                    Self::unfocus()
                }
                Err(error) => {
                    self.set_dialog_error(error.to_string());
                    Task::none()
                }
            },
            Purpose::ExportCsv => {
                self.dialog = None;
                self.write_csv(&name);
                Self::unfocus()
            }
        }
    }

    // Unsafe characters fold to '-' instead of erroring
    fn sanitize_name(raw: &str) -> Option<String> {
        let trimmed = raw.trim();
        let stem = trimmed.strip_suffix(".json").unwrap_or(trimmed);
        let cleaned: String = stem
            .chars()
            .map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '-' } else { c })
            .take(NAME_LIMIT)
            .collect();
        // Trim dots: avoid hidden files and ".." segments
        let cleaned = cleaned.trim().trim_matches('.').trim();
        if cleaned.eq_ignore_ascii_case(crate::settings::SETTINGS_STEM) {
            return None;
        }
        (!cleaned.is_empty()).then(|| cleaned.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::test_support::{cell, gcell};
    use engine::Value;
    use iced::keyboard::key::Named;
    use iced::keyboard::{Key, Modifiers};

    #[test]
    fn the_new_sheet_button_clears_the_grid() {
        let mut app = Lattice::new();
        let _ = app.update(Message::Key {
            key: Key::Character("5".into()),
            modifiers: Modifiers::default(),
        });
        let _ = app.update(Message::EditSubmitted);
        assert!(!app.sheet().is_empty(), "typing should create a cell");

        let _ = app.update(Message::NewSheet);
        assert_eq!(app.sheet().len(), 0, "New should clear the grid");
        assert_eq!(app.selection().active, gcell("A1"));
    }

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lattice-app-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn saving_asks_for_a_name_the_first_time_and_not_again() {
        let mut app = Lattice::empty();
        let dir = scratch("save");
        app.folder = dir.clone();
        app.sheet.set_input(cell("A1"), "7");

        let _ = app.update(Message::Save);
        let dialog = app.dialog().expect("saving an untitled workbook opens the prompt");
        assert_eq!(dialog.purpose, Purpose::Save);
        assert_eq!(dialog.text, DEFAULT_NAME, "and suggests a name");
        assert!(!dir.join("Sheet1.json").exists(), "nothing is written before the name is accepted");

        let _ = app.update(Message::DialogSubmitted);
        assert!(app.dialog().is_none());
        assert_eq!(app.name(), Some("Sheet1"));
        assert!(dir.join("Sheet1.json").exists());

        app.sheet.set_input(cell("A1"), "99");
        let _ = app.update(Message::Save);
        assert!(app.dialog().is_none(), "a named workbook saves straight to its own file");
        let written = std::fs::read_to_string(dir.join("Sheet1.json")).unwrap();
        assert!(written.contains("99"), "and the new value went with it");

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_workbook_can_be_renamed_and_reopened_by_name() {
        let mut app = Lattice::empty();
        let dir = scratch("open");
        app.folder = dir.clone();

        app.sheet.set_input(cell("A1"), "garden");
        let _ = app.update(Message::SaveAs);
        let _ = app.update(Message::DialogChanged("planting plan".into()));
        let _ = app.update(Message::DialogSubmitted);
        assert_eq!(app.name(), Some("planting plan"));
        assert!(dir.join("planting plan.json").exists());

        let _ = app.update(Message::NewSheet);
        assert_eq!(app.name(), None, "a new spreadsheet has no file yet");
        assert_eq!(app.sheet().len(), 0);

        let _ = app.update(Message::Load);
        assert_eq!(app.dialog().unwrap().purpose, Purpose::Open);
        let _ = app.update(Message::DialogChanged("planting plan".into()));
        let _ = app.update(Message::DialogSubmitted);
        assert!(app.dialog().is_none());
        assert_eq!(app.name(), Some("planting plan"));
        assert_eq!(app.sheet().value(cell("A1")), Value::Text("garden".into()));

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn opening_a_missing_file_keeps_the_prompt_open_with_an_explanation() {
        let mut app = Lattice::empty();
        let dir = scratch("missing");
        app.folder = dir.clone();

        let _ = app.update(Message::Load);
        let _ = app.update(Message::DialogChanged("nowhere".into()));
        let _ = app.update(Message::DialogSubmitted);

        let dialog = app.dialog().expect("the prompt stays open so the name can be corrected");
        assert!(dialog.error.is_some(), "and says what was wrong");
        assert!(app.notice.is_none(), "the failure belongs to the prompt, not the status bar");
        assert_eq!(app.name(), None, "a failed open does not rename the workbook");

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_naming_prompt_owns_the_keyboard_while_it_is_open() {
        let mut app = Lattice::empty();
        let dir = scratch("modal");
        app.folder = dir.clone();

        let _ = app.update(Message::Save);
        assert!(app.dialog().is_some());

        let _ = app.update(Message::Key {
            key: Key::Named(Named::ArrowDown),
            modifiers: Modifiers::default(),
        });
        assert_eq!(app.selection(), Selection::single(gcell("A1")), "the grid is out of reach");

        let _ = app.update(Message::Key {
            key: Key::Named(Named::Escape),
            modifiers: Modifiers::default(),
        });
        assert!(app.dialog().is_none());
        assert_eq!(app.name(), None);
        assert!(!dir.join("Sheet1.json").exists(), "a cancelled save writes nothing");

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_open_prompt_offers_the_workbooks_already_saved() {
        let mut app = Lattice::empty();
        let dir = scratch("listing");
        app.folder = dir.clone();
        std::fs::write(dir.join("first.json"), "{}").unwrap();
        std::fs::write(dir.join("second.json"), "{}").unwrap();
        std::fs::write(dir.join("notes.txt"), "not a workbook").unwrap();

        assert_eq!(app.saved_workbooks(), vec!["first".to_string(), "second".to_string()]);

        let default = Lattice::empty();
        assert!(default.folder.as_os_str().is_empty(), "the default folder is 'here'");
        let _ = default.saved_workbooks(); // must not panic
        assert_eq!(default.workbook_path("sheet"), PathBuf::from("sheet.json"));
        assert_eq!(default.workbook_path("sheet").display().to_string(), "sheet.json");

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_settings_file_is_not_offered_as_a_workbook() {
        let mut app = Lattice::empty();
        let dir = scratch("settings-listing");
        app.folder = dir.clone();
        std::fs::write(dir.join("budget.json"), "{}").unwrap();
        std::fs::write(crate::settings::Settings::path(&dir), r#"{"theme":"dark"}"#).unwrap();

        assert_eq!(app.saved_workbooks(), vec!["budget".to_string()]);

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_settings_file_name_is_reserved() {
        assert_eq!(Lattice::sanitize_name("lattice-settings"), None);
        assert_eq!(Lattice::sanitize_name("Lattice-Settings.json"), None);
        assert_eq!(Lattice::sanitize_name("lattice-settings-2"), Some("lattice-settings-2".into()));
        assert_eq!(Lattice::sanitize_name("settings"), Some("settings".into()));
    }

    #[test]
    fn a_name_is_tidied_into_something_a_file_system_will_take() {
        assert_eq!(Lattice::sanitize_name("  budget  "), Some("budget".into()));
        assert_eq!(Lattice::sanitize_name("budget.json"), Some("budget".into()), "no doubled extension");
        assert_eq!(
            Lattice::sanitize_name("q1/q2\\q3"),
            Some("q1-q2-q3".into()),
            "separators cannot steer the write out of the folder"
        );
        assert_eq!(Lattice::sanitize_name(".."), None, "nor can a parent reference");
        assert_eq!(Lattice::sanitize_name(".hidden"), Some("hidden".into()), "no hidden files");
        assert_eq!(Lattice::sanitize_name("   "), None);
        assert!(Lattice::sanitize_name(&"x".repeat(200)).unwrap().chars().count() <= NAME_LIMIT);
    }

    #[test]
    fn csv_export_and_import_round_trip_through_the_file_system() {
        let mut app = Lattice::empty();
        let dir = scratch("csv-round-trip");
        app.folder = dir.clone();
        app.name = Some("garden".into());

        app.sheet.set_input(cell("A1"), "12");
        app.sheet.set_input(cell("B1"), "=A1*2");
        app.sheet.set_input(cell("C1"), "two, with a comma");
        let _ = app.update(Message::ExportCsv);

        assert!(dir.join("garden.csv").exists(), "export writes next to the app");
        assert!(matches!(app.notice, Some(Notice::Info(_))), "and says so");
        let written = std::fs::read_to_string(dir.join("garden.csv")).unwrap();
        assert!(written.contains("=A1*2"), "formulas keep their source");

        let _ = app.update(Message::NewSheet);
        assert_eq!(app.sheet().len(), 0);
        let _ = app.update(Message::ImportCsv);
        let dialog = app.dialog().expect("import asks which file");
        assert_eq!(dialog.purpose, Purpose::ImportCsv);
        assert!(dialog.hint().contains(".csv"));
        let _ = app.update(Message::DialogChanged("garden".into()));
        let _ = app.update(Message::DialogSubmitted);

        assert!(app.dialog().is_none());
        assert_eq!(app.sheet().value(cell("A1")), Value::Number(12.0));
        assert_eq!(app.sheet().value(cell("B1")), Value::Number(24.0));
        assert_eq!(app.sheet().value(cell("C1")), Value::Text("two, with a comma".into()));
        assert_eq!(app.name(), Some("garden"), "the CSV name becomes the workbook name");
        assert_eq!(app.selection(), Selection::single(gcell("A1")));

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn exporting_an_unnamed_sheet_asks_for_a_name_first() {
        let mut app = Lattice::empty();
        let dir = scratch("csv-export-unnamed");
        app.folder = dir.clone();
        app.sheet.set_input(cell("A1"), "7");

        let _ = app.update(Message::ExportCsv);
        let dialog = app.dialog().expect("exporting an untitled sheet opens the prompt");
        assert_eq!(dialog.purpose, Purpose::ExportCsv);
        assert_eq!(dialog.text, DEFAULT_NAME);
        assert!(!dir.join("Sheet1.csv").exists(), "nothing is written before the name is accepted");

        let _ = app.update(Message::DialogSubmitted);
        assert!(app.dialog().is_none());
        assert_eq!(app.name(), Some("Sheet1"));
        assert_eq!(std::fs::read_to_string(dir.join("Sheet1.csv")).unwrap(), "7\n");

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn importing_a_missing_csv_keeps_the_prompt_open_with_an_explanation() {
        let mut app = Lattice::empty();
        let dir = scratch("csv-missing");
        app.folder = dir.clone();
        app.sheet.set_input(cell("A1"), "kept");

        let _ = app.update(Message::ImportCsv);
        let _ = app.update(Message::DialogChanged("nowhere".into()));
        let _ = app.update(Message::DialogSubmitted);

        assert!(app.dialog().unwrap().error.is_some(), "the prompt explains the failure");
        assert_eq!(app.sheet().value(cell("A1")), Value::Text("kept".into()), "and the sheet is untouched");
        assert_eq!(app.name(), None, "a failed import does not rename the workbook");

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_csv_prompt_lists_csv_files_not_workbooks() {
        let mut app = Lattice::empty();
        let dir = scratch("csv-listing");
        app.folder = dir.clone();
        std::fs::write(dir.join("plants.csv"), "a,b\n").unwrap();
        std::fs::write(dir.join("budget.json"), "{}").unwrap();
        std::fs::write(crate::settings::Settings::path(&dir), r#"{"theme":"dark"}"#).unwrap();

        assert_eq!(app.saved_csv_files(), vec!["plants".to_string()]);
        assert_eq!(app.saved_workbooks(), vec!["budget".to_string()]);

        let _ = app.update(Message::ImportCsv);
        assert_eq!(app.dialog().unwrap().purpose, Purpose::ImportCsv);

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn saving_and_loading_round_trips_through_the_file_system() {
        let mut app = Lattice::empty();
        let dir = scratch("round-trip");
        app.folder = dir.clone();
        app.name = Some("sheet".into());

        app.sheet.set_input(cell("A1"), "7");
        let _ = app.update(Message::Save);
        assert!(matches!(app.notice, Some(Notice::Info(_))));

        app.sheet.set_input(cell("A1"), "99");
        let _ = app.update(Message::Load);
        let _ = app.update(Message::DialogSubmitted);
        assert_eq!(app.sheet().value(cell("A1")), Value::Number(7.0), "load should restore the file");
        assert_eq!(app.selection(), Selection::single(gcell("A1")));

        std::fs::remove_dir_all(&dir).ok();
    }
}
