//! Excel sample sheets for a Guide kernel without an installed Excel reader.

use std::path::Path;

use anyhow::{Context, Result};
use calamine::{Data, Reader, open_workbook_auto};
use tempfile::NamedTempFile;

pub(crate) fn is_excel(file: &str) -> bool {
    Path::new(file)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("xls") || ext.eq_ignore_ascii_case("xlsx"))
}

pub(crate) fn sheets(file: &str) -> Result<Vec<String>> {
    Ok(open_workbook_auto(file)
        .context("Could not read the workbook.")?
        .sheet_names())
}

/// Stage values for the Python kernel. The original file and sheet stay
/// in the returned table and the temporary file lives only for the call.
pub(crate) fn stage_sheet(file: &str, sheet: Option<&str>) -> Result<NamedTempFile> {
    let rows = values(file, sheet)?;
    let mut staged = tempfile::Builder::new().suffix(".json").tempfile()?;
    serde_json::to_writer(staged.as_file_mut(), &rows)?;
    Ok(staged)
}

pub(super) fn values(file: &str, sheet: Option<&str>) -> Result<Vec<Vec<Option<String>>>> {
    let mut book = open_workbook_auto(file).context("Could not read the workbook.")?;
    let cells = match sheet {
        Some(sheet) => book.worksheet_range(sheet),
        None => book
            .worksheet_range_at(0)
            .context("The workbook has no sheets.")?,
    }
    .context("Could not read the selected sheet.")?;
    Ok(cells
        .rows()
        .map(|row| {
            row.iter()
                .map(|cell| match cell {
                    Data::Empty | Data::Error(_) => None,
                    _ => Some(cell.to_string()),
                })
                .collect()
        })
        .collect())
}
