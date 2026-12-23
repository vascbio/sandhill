//! What a loaded table puts on a project's card (`quick.json`): the same for
//! the window that loads one and the background program that writes a step's
//! result (`step_result`).

use sandhill_proto::{Known, QuickCard, QuickCardTable, QuickFactor, QuickTable};

/// A table's facts as recognised, all marked Found.
pub fn card_table(table: &QuickTable) -> QuickCardTable {
    let r = &table.recognition;
    let found = |v: &Option<String>| v.clone().map(Known::found);
    QuickCardTable {
        name: table.name.clone(),
        file: table.file.clone(),
        sheet: table.sheet.clone(),
        kind: Known::found(r.kind),
        measure: None,
        gene: found(&r.gene),
        gene_ids: r.gene_ids.map(Known::found),
        fc: found(&r.fc),
        padj: found(&r.padj),
        mean: found(&r.mean),
        mean_log: r.mean_log,
        samples: (!r.samples.is_empty()).then(|| Known::found(r.samples.clone())),
        values: r.values.map(Known::found),
        term: found(&r.term),
        count: found(&r.count),
        ratio: found(&r.ratio),
        labels: None,
        differential: None,
        dates: r.dates,
        question: r.question.clone(),
    }
}

/// Adds a loaded table to the card, keeping what the card already says
/// about it.
pub fn merge(card: &mut QuickCard, table: &QuickTable) {
    match card
        .tables
        .iter_mut()
        .find(|t| t.file == table.file && t.sheet == table.sheet)
    {
        Some(known) => known.name = table.name.clone(),
        None => card.tables.push(card_table(table)),
    }
    let r = &table.recognition;
    if card.organism.is_none()
        && let Some(organism) = &r.organism
    {
        card.organism = Some(Known::found(organism.clone()));
    }
    if card.factors.is_none() && !r.groups.is_empty() {
        card.factors = Some(Known::found(vec![QuickFactor::from_pairs(
            "group".into(),
            r.groups.clone(),
        )]));
    }
}
