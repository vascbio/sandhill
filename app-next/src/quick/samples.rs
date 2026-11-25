//! Your samples (`app/src/quick/samples.rs`): the parts the card's edits
//! need. The rest of Your samples (the sample sheet, its table and edits)
//! joins this file with the guided analyses.

use sandhill_proto::{QuickCard, QuickFactor};

use super::factors;

/// The R variable Your samples shows the sample sheet as.
pub const TABLE: &str = "samples";

pub fn available_factor_name(card: &QuickCard, name: &str) -> bool {
    !name.is_empty() && name != "." && factors(card).iter().all(|f| f.name != name)
}

#[derive(Clone)]
pub struct SheetColumn {
    pub table: String,
    pub key: String,
    pub name: String,
}

#[derive(Clone)]
pub enum FactorPart {
    Existing(String),
    Sheet(SheetColumn, Option<QuickFactor>),
}

#[derive(Clone)]
pub struct FactorChoice {
    pub part: FactorPart,
    pub selected: bool,
}

impl FactorChoice {
    pub fn name(&self) -> &str {
        match &self.part {
            FactorPart::Existing(name) => name,
            FactorPart::Sheet(column, _) => &column.name,
        }
    }
}

pub fn combined_factor(card: &QuickCard, choices: &[FactorChoice]) -> Option<QuickFactor> {
    let parts = choices
        .iter()
        .filter(|choice| choice.selected)
        .map(|choice| match &choice.part {
            FactorPart::Existing(name) => factors(card).iter().find(|factor| factor.name == *name),
            FactorPart::Sheet(_, factor) => factor.as_ref(),
        })
        .collect::<Option<Vec<_>>>()?;
    QuickFactor::combine(&parts)
}
