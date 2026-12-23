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

/// Puts back what `stored` got from a run that the window whose card this
/// is hadn't read when it saved it: its tables, and what they said of the
/// organism and the groups.
pub fn keep_written(card: &mut QuickCard, stored: &QuickCard) {
    if card.written >= stored.written {
        return;
    }
    card.written = stored.written;
    for table in &stored.tables {
        let known = |t: &QuickCardTable| t.file == table.file && t.sheet == table.sheet;
        if !card.tables.iter().any(known) {
            card.tables.push(table.clone());
        }
    }
    if card.organism.is_none() {
        card.organism = stored.organism.clone();
    }
    if card.factors.is_none() {
        card.factors = stored.factors.clone();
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

#[cfg(test)]
mod tests {
    use super::*;

    fn table(file: &str) -> QuickCardTable {
        serde_json::from_value(serde_json::json!({
            "name": file, "file": file, "kind": {"value": "unknown", "from": "found"},
        }))
        .unwrap()
    }

    fn files(card: &QuickCard) -> Vec<&str> {
        card.tables
            .iter()
            .map(|table| table.file.as_str())
            .collect()
    }

    #[test]
    fn a_card_saved_without_a_runs_tables_gets_them_back_once() {
        let mut stored = QuickCard {
            tables: vec![table("samples.csv"), table("sc_markers.csv")],
            organism: Some(Known::found("human".into())),
            written: Some(7),
            ..QuickCard::default()
        };
        let mut old = QuickCard {
            tables: vec![table("samples.csv"), table("mine.csv")],
            ..QuickCard::default()
        };
        keep_written(&mut old, &stored);
        assert_eq!(files(&old), ["samples.csv", "mine.csv", "sc_markers.csv"]);
        assert_eq!((old.written, old.organism.is_some()), (Some(7), true));
        // Read since: what the window leaves out stays out.
        stored = old;
        let mut read = stored.clone();
        read.tables.pop();
        keep_written(&mut read, &stored);
        assert_eq!(files(&read), ["samples.csv", "mine.csv"]);
    }
}
