//! What a loaded table puts on a project's card (`quick.json`): the same for
//! the window that loads one and the background program that writes a step's
//! result (`step_result`).

use sandhill_proto::{
    GeneIds, Known, QuickCard, QuickCardTable, QuickComparison, QuickDifferentialTable,
    QuickFactor, QuickSettings, QuickTable, QuickValues, StepRunFirst,
};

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
    // New cutoffs, and the gene sets that Pathways copied.
    card.cutoffs = stored.cutoffs;
    card.enrichment.gmt.clone_from(&stored.enrichment.gmt);
    for table in &stored.tables {
        let known = |t: &&mut QuickCardTable| t.file == table.file && t.sheet == table.sheet;
        match card.tables.iter_mut().find(known) {
            // What a run says of its own results.
            Some(known) if table.differential.is_some() => known.clone_from(table),
            Some(_) => {}
            None => card.tables.push(table.clone()),
        }
    }
    if card.organism.is_none() {
        card.organism = stored.organism.clone();
    }
    if card.factors.is_none() {
        card.factors = stored.factors.clone();
    }
}

/// Puts a results table of Find changed genes on the card, in place of the
/// one that its file had. `gene_ids` is what the count table's genes are.
pub fn put_differential(
    card: &mut QuickCard,
    output: &QuickDifferentialTable,
    gene_ids: Option<GeneIds>,
) {
    let mut made = card_table(&output.table);
    made.gene = Some(Known::found(output.gene.clone()));
    made.gene_ids = gene_ids.map(Known::found).or(made.gene_ids);
    made.labels = output.label.clone().map(Known::found);
    made.samples = Some(Known::found(output.samples.clone()));
    made.values = Some(Known::found(QuickValues::Logged));
    made.differential = Some(output.info.clone());
    made.question = None;
    let there = |t: &&mut QuickCardTable| t.file == made.file && t.sheet == made.sheet;
    match card.tables.iter_mut().find(there) {
        Some(known) => *known = made,
        None => card.tables.push(made),
    }
}

/// What the first part of a run in two put into the project: the same for
/// the background program that writes the card and for a window that has
/// it open.
pub fn take_first(card: &mut QuickCard, first: &StepRunFirst) {
    for output in &first.differential {
        put_differential(card, output, first.gene_ids);
    }
    for table in &first.tables {
        merge(card, table);
    }
    if let Some(cutoffs) = first.cutoffs {
        card.cutoffs = cutoffs;
    }
    if first.gmt.is_some() {
        card.enrichment.gmt.clone_from(&first.gmt);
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

fn usable<T: Clone>(known: &Option<Known<T>>) -> Option<T> {
    known.as_ref().and_then(|k| k.usable().cloned())
}

pub fn factors(card: &QuickCard) -> &[QuickFactor] {
    card.factors
        .as_ref()
        .and_then(Known::usable)
        .map_or(&[], Vec::as_slice)
}

pub fn comparison<'a>(
    card: &'a QuickCard,
    table: &'a QuickCardTable,
) -> Option<&'a Known<QuickComparison>> {
    match &table.differential {
        Some(info) => info.comparison.as_ref(),
        None => card.comparison.as_ref(),
    }
}

pub fn colour_factor<'a>(
    card: &'a QuickCard,
    table: &QuickCardTable,
    chosen: Option<&str>,
) -> Option<&'a QuickFactor> {
    let samples = table.samples.as_ref()?.usable()?;
    let choices = || {
        factors(card).iter().filter(|f| {
            f.assignments
                .iter()
                .any(|(sample, _)| samples.contains(sample))
        })
    };
    choices()
        .find(|f| Some(f.name.as_str()) == chosen)
        .or_else(|| choices().next())
}

pub fn apply_colour(settings: &mut QuickSettings, factor: Option<&QuickFactor>) {
    if let Some(factor) = factor {
        settings.groups = factor
            .assignments
            .iter()
            .filter(|(sample, _)| settings.samples.contains(sample))
            .cloned()
            .collect();
        settings.group_levels.clone_from(&factor.levels);
        settings.group_name = Some(factor.name.clone());
    }
}

/// What a template is told: the card's usable facts only.
pub fn settings(card: &QuickCard, table: &QuickCardTable, show_gene: &str) -> QuickSettings {
    let info = table.differential.as_ref();
    let expression = info
        .and_then(|i| i.expression_table.as_ref())
        .and_then(|name| card.tables.iter().find(|t| &t.name == name));
    let plotted = expression.unwrap_or(table).differential.as_ref();
    let mut settings = QuickSettings {
        gene: usable(&table.gene),
        fc: usable(&table.fc),
        padj: usable(&table.padj),
        mean: usable(&table.mean),
        mean_log: table.mean.as_ref().and_then(Known::usable).is_some() && table.mean_log,
        samples: usable(&table.samples).unwrap_or_default(),
        values: usable(&table.values),
        comparison: comparison(card, table).and_then(Known::usable).cloned(),
        expression_table: expression.map(|t| t.name.clone()),
        plot_batch: plotted.and_then(|i| i.plot_batch.clone()),
        batch_note: plotted.and_then(|i| i.batch_note.clone()),
        omnibus: info.is_some_and(|i| i.omnibus),
        cutoffs: card.cutoffs,
        term: usable(&table.term),
        count: usable(&table.count),
        ratio: usable(&table.ratio),
        show_gene: (!show_gene.trim().is_empty()).then(|| show_gene.trim().to_string()),
        label: usable(&table.labels),
        ..QuickSettings::default()
    };
    apply_colour(&mut settings, colour_factor(card, table, None));
    settings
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
