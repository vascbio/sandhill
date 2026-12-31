//! The choices on the pages of an agent's card's steps. The record has them
//! only once a step has run, and a page's form goes with its window: so the
//! card can't run once they changed under it, keeps those that Run was
//! pressed with, and brings them to whichever window goes on
//! (`docs/design/done/guide-background-plan.md`, section 7).

use nsh_core::prelude::*;
use sandhill_proto::{
    GroupFigureOptions, GuideChanges, GuideStepForm, GuidedKind, GuidedStepId, ImageGroupTest,
    ImageMeasureAdjustment,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, from_value, to_value};

use super::ai;
use super::images::cells::{CellsGuide, EngineChoice};
use crate::quick::Inputs;
use crate::quick::differential::DeForm;
use crate::quick::single_cell::{ScGuide, python};
use crate::workbench::Workbench;

/// Find changed genes' form, with what is typed in it.
#[derive(Serialize, Deserialize)]
struct Changed {
    form: DeForm,
    typed: [String; 4],
}

fn typed(inputs: Inputs) -> [Signal<String>; 4] {
    [
        inputs.formula,
        inputs.reduced,
        inputs.filter_min_count,
        inputs.filter_min_samples,
    ]
}

/// Immunofluorescence's Compare groups.
#[derive(Serialize, Deserialize)]
struct Groups {
    measures: Option<Vec<String>>,
    test_anyway: Vec<String>,
    region_pairs: Option<Vec<[String; 2]>>,
    within_regions: Vec<String>,
    test: ImageGroupTest,
    engine: EngineChoice,
    figure: Option<GroupFigureOptions>,
    adjustment: ImageMeasureAdjustment,
    min_fields: u32,
    min_cells: u32,
}

/// What the pages of `steps` hold now, those that hold anything of their
/// own, with `changes` made to them (tracked).
pub(super) fn held(
    wb: &Workbench,
    changes: &GuideChanges,
    steps: impl IntoIterator<Item = GuidedStepId>,
) -> Vec<GuideStepForm> {
    let kind = wb.with_quick(|q| q.analysis.as_ref().map(|analysis| analysis.kind));
    let Some(kind) = kind.flatten() else {
        return Vec::new();
    };
    let held = |step| {
        let form = match kind {
            GuidedKind::SingleCell => wb.guide.sc.with(|sc| cells(sc, step)),
            GuidedKind::Immunofluorescence => wb.guide.images.with(|g| images(&g.cells, step)),
            // RT-qPCR's and Western blot's are saved as they are made.
            GuidedKind::Rtqpcr
            | GuidedKind::WesternBlot
            | GuidedKind::Brightfield
            | GuidedKind::SampleSize => None,
            GuidedKind::BulkRnaseq | GuidedKind::BulkAtacseq | GuidedKind::ChipCut => {
                (step == GuidedStepId::Changed).then(|| changed(wb, changes))?
            }
        };
        form.map(|form| GuideStepForm { step, form })
    };
    steps.into_iter().filter_map(held).collect()
}

fn changed(wb: &Workbench, changes: &GuideChanges) -> Option<Value> {
    wb.with_quick(|q| {
        let mut form = q.de.clone();
        ai::apply(&mut form, changes);
        let typed = typed(q.inputs?).map(|field| field.get());
        to_value(Changed { form, typed }).ok()
    })?
}

fn cells(sc: &ScGuide, step: GuidedStepId) -> Option<Value> {
    use GuidedStepId::{Clusters, Compare, Normalise, Pathways, Quality};
    let form = match (step, &sc.py) {
        (Quality, Some(py)) => to_value(py.cutoffs),
        (Quality, None) => to_value(sc.form.as_ref()?.cutoffs),
        (Normalise, Some(py)) => to_value((py.variable_genes.get(), py.dims.get(), py.integrate)),
        (Clusters, Some(py)) => to_value((py.automatic, py.resolution.get())),
        (Clusters, None) => {
            let form = sc.form.as_ref()?;
            to_value((form.dims.get(), form.resolution.get(), form.integrate))
        }
        (Compare, _) => to_value(sc.compare.as_ref()?.settings),
        (Pathways, Some(_)) => {
            let form = sc.py_pathways.as_ref()?;
            let sizes = (form.min_size.get(), form.max_size.get());
            to_value((form.method, form.library, form.term_padj.get(), sizes))
        }
        (Pathways, None) => {
            let form = sc.pathways.as_ref()?;
            let sizes = (form.min_size.get(), form.max_size.get());
            let terms = (&form.db, form.simplify);
            to_value((form.method, terms, form.term_padj.get(), sizes))
        }
        _ => return None,
    };
    form.ok()
}

fn images(cells: &CellsGuide, step: GuidedStepId) -> Option<Value> {
    let form = match step {
        GuidedStepId::FindCells => to_value(&cells.settings),
        // Until its page has been open, it has only Sandhill's own.
        GuidedStepId::CompareGroups if cells.compare_read => to_value(Groups {
            measures: cells.measures.clone(),
            test_anyway: cells.test_anyway.clone(),
            region_pairs: cells.region_pairs.clone(),
            within_regions: cells.within_regions.clone(),
            test: cells.test,
            engine: cells.engine.clone(),
            figure: cells.figure.clone(),
            adjustment: cells.adjustment,
            min_fields: cells.min_fields,
            min_cells: cells.min_cells,
        }),
        _ => return None,
    };
    form.ok()
}

/// The first step of `was` that holds something else in `now`. One that has
/// nothing there has only not been read yet.
pub(super) fn other(was: &[GuideStepForm], now: &[GuideStepForm]) -> Option<GuidedStepId> {
    let differs = |was: &&GuideStepForm| {
        let mut now = now.iter().filter(|form| form.step == was.step);
        now.any(|form| form.form != was.form)
    };
    was.iter().find(differs).map(|form| form.step)
}

/// `form` as this Sandhill has it, if it reads all of it: what it doesn't
/// know, or finds missing, would go quietly as if nobody had chosen it.
fn read<T: Serialize + DeserializeOwned>(form: Value) -> Option<T> {
    let read = from_value(form.clone()).ok()?;
    (to_value(&read).ok()? == form).then_some(read)
}

/// Puts `held` on its step's page. `None` when this Sandhill can't read it,
/// or has no such page.
pub(super) fn put_back(wb: &Workbench, held: &GuideStepForm) -> Option<()> {
    let (step, form) = (held.step, held.form.clone());
    match wb.guided_analysis()?.kind {
        GuidedKind::SingleCell => {
            let mut put = None;
            wb.guide.sc.update(|sc| put = put_cells(sc, step, form));
            put
        }
        GuidedKind::Immunofluorescence => {
            let mut put = None;
            let images = wb.guide.images;
            images.update(|g| put = put_images(&mut g.cells, step, form));
            put
        }
        _ => {
            let held: Changed = read(form)?;
            let inputs = wb.with_quick_untracked(|q| q.inputs)??;
            for (field, text) in typed(inputs).into_iter().zip(held.typed) {
                field.set(text);
            }
            wb.update_quick(|q| q.de = held.form);
            Some(())
        }
    }
}

fn put_cells(sc: &mut ScGuide, step: GuidedStepId, form: Value) -> Option<()> {
    use GuidedStepId::{Clusters, Compare, Normalise, Pathways, Quality};
    let python = sc.py.is_some();
    match step {
        Quality if python => sc.py.as_mut()?.cutoffs = read(form)?,
        Quality => sc.form.as_mut()?.cutoffs = read(form)?,
        Normalise => {
            let (genes, dims, integrate): (String, String, _) = read(form)?;
            let py: &mut python::PyForm = sc.py.as_mut()?;
            py.variable_genes.set(genes);
            py.dims.set(dims);
            py.integrate = integrate;
        }
        Clusters if python => {
            let (automatic, resolution): (_, String) = read(form)?;
            let py = sc.py.as_mut()?;
            py.automatic = automatic;
            py.resolution.set(resolution);
        }
        Clusters => {
            let (dims, resolution, integrate): (String, String, _) = read(form)?;
            let form = sc.form.as_mut()?;
            form.dims.set(dims);
            form.resolution.set(resolution);
            form.integrate = integrate;
        }
        Compare => sc.compare.as_mut()?.settings = read(form)?,
        Pathways if python => {
            let form_now = sc.py_pathways.as_mut()?;
            let sizes: (String, String);
            let padj: String;
            (form_now.method, form_now.library, padj, sizes) = read(form)?;
            form_now.term_padj.set(padj);
            form_now.min_size.set(sizes.0);
            form_now.max_size.set(sizes.1);
        }
        Pathways => {
            let form_now = sc.pathways.as_mut()?;
            let sizes: (String, String);
            let padj: String;
            let terms;
            (form_now.method, terms, padj, sizes) = read(form)?;
            (form_now.db, form_now.simplify) = terms;
            form_now.term_padj.set(padj);
            form_now.min_size.set(sizes.0);
            form_now.max_size.set(sizes.1);
        }
        _ => return None,
    }
    Some(())
}

fn put_images(cells: &mut CellsGuide, step: GuidedStepId, form: Value) -> Option<()> {
    match step {
        GuidedStepId::FindCells => {
            cells.settings = read(form)?;
            cells.settings_set = true;
        }
        GuidedStepId::CompareGroups => {
            let held: Groups = read(form)?;
            cells.measures = held.measures;
            cells.test_anyway = held.test_anyway;
            cells.region_pairs = held.region_pairs;
            cells.within_regions = held.within_regions;
            cells.test = held.test;
            cells.engine = held.engine;
            cells.figure = held.figure;
            cells.adjustment = held.adjustment;
            cells.min_fields = held.min_fields;
            cells.min_cells = held.min_cells;
            cells.compare_read = true;
        }
        _ => return None,
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use nsh_core::element::Runtime;
    use proptest::prelude::*;
    use sandhill_proto::{
        CellFinder, GuidedAnalysis, GuidedLanguage, QuickDeMethod, ScCutoffs, ScEnrichMethod,
        ScPathwayLibrary,
    };
    use serde_json::json;

    use super::*;
    use crate::quick::differential::{BatchChoice, Question};
    use crate::quick::single_cell::ScForm;
    use crate::quick::single_cell::compare::CompareForm;
    use crate::quick::single_cell::pathways::PathwaysForm;
    use crate::quick::single_cell::python::PyForm;
    use crate::quick::single_cell::python::pathways::PyPathwaysForm;

    const CELLS: [GuidedStepId; 5] = [
        GuidedStepId::Quality,
        GuidedStepId::Normalise,
        GuidedStepId::Clusters,
        GuidedStepId::Compare,
        GuidedStepId::Pathways,
    ];

    /// The pages of single-cell as they open.
    fn pages(python: bool) -> ScGuide {
        let language = [GuidedLanguage::R, GuidedLanguage::Python][usize::from(python)];
        let analysis: GuidedAnalysis = serde_json::from_value(json!({
            "version": 1, "kind": "single-cell", "language": language, "name": "PBMC",
            "inputs": [], "steps": [],
        }))
        .unwrap();
        ScGuide {
            form: Some(ScForm {
                cutoffs: ScCutoffs::default(),
                cutoff_fields: None,
                dims: signal("30".into()),
                resolution: signal("0.5".into()),
                integrate: false,
            }),
            py: python.then(|| PyForm::new(&analysis)),
            compare: Some(CompareForm::new(&analysis)),
            pathways: Some(PathwaysForm::new(&analysis)),
            py_pathways: python.then(|| PyPathwaysForm::new(&analysis)),
            ..ScGuide::default()
        }
    }

    /// Anything typed and ticked on every page.
    fn typed_in(sc: &mut ScGuide, [a, b, c]: [&str; 3], on: bool, number: f64) {
        let form = sc.form.as_mut().unwrap();
        form.cutoffs.max_mito = number;
        form.dims.set(a.into());
        form.resolution.set(b.into());
        form.integrate = on;
        if let Some(py) = &mut sc.py {
            py.cutoffs.max_mito = number;
            py.variable_genes.set(a.into());
            py.dims.set(b.into());
            py.resolution.set(c.into());
            (py.integrate, py.automatic) = (on, !on);
        }
        let compare = sc.compare.as_mut().unwrap();
        compare.settings.min_cells = 7;
        compare.settings.cutoffs.lfc = number;
        let pathways = sc.pathways.as_mut().unwrap();
        pathways.method = [ScEnrichMethod::Ora, ScEnrichMethod::Gsea][usize::from(on)];
        (pathways.db, pathways.simplify) = (c.into(), on);
        pathways.term_padj.set(a.into());
        pathways.min_size.set(b.into());
        pathways.max_size.set(c.into());
        if let Some(pathways) = &mut sc.py_pathways {
            pathways.method = [ScEnrichMethod::Ora, ScEnrichMethod::Gsea][usize::from(on)];
            pathways.library = ScPathwayLibrary::default();
            pathways.term_padj.set(a.into());
            pathways.min_size.set(b.into());
            pathways.max_size.set(c.into());
        }
    }

    fn all(sc: &ScGuide) -> Vec<Option<Value>> {
        CELLS.iter().map(|step| cells(sc, *step)).collect()
    }

    proptest! {
        /// Whatever a step's page held, readable or not, another window's
        /// holds the same once it is put back, and no other step's changes.
        #[test]
        fn what_a_page_held_is_put_back(
            texts in any::<[String; 3]>(),
            on: bool,
            number in -1e6f64..1e6,
            python: bool,
            which in 0..CELLS.len(),
        ) {
            let runtime = Runtime::default();
            let _entered = runtime.enter();
            let texts = texts.each_ref().map(String::as_str);
            let (mut here, mut there) = (pages(python), pages(python));
            typed_in(&mut here, texts, on, number);
            let before = all(&there);
            let step = CELLS[which];
            let Some(held) = cells(&here, step) else {
                prop_assert!(step == GuidedStepId::Normalise && !python);
                return Ok(());
            };
            // On its way through the background program and its file.
            let held = serde_json::from_str(&held.to_string()).unwrap();
            prop_assert!(put_cells(&mut there, step, held).is_some());
            let after = all(&there);
            for (n, step) in CELLS.iter().enumerate() {
                let expected = if n == which { cells(&here, *step) } else { before[n].clone() };
                prop_assert_eq!(&after[n], &expected, "{:?}", step);
            }
        }
    }

    #[test]
    fn what_another_version_held_is_not_read() {
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        let mut sc = pages(false);
        let before = all(&sc);
        for step in CELLS {
            assert!(put_cells(&mut sc, step, json!({"newer": 1})).is_none());
        }
        assert_eq!(all(&sc), before);
    }

    #[test]
    fn find_changed_genes_form_is_kept_whole() {
        let mut form = DeForm {
            method: QuickDeMethod::Limma,
            first: Some("treatment".into()),
            question: Some(Question::EachReference),
            pairs: Some(Vec::new()),
            batch: BatchChoice::Model,
            batch_factor: Some("donor".into()),
            custom_low_expression: true,
            by_order: true,
            ..DeForm::default()
        };
        form.shrink = false;
        let text = to_value(&form).unwrap().to_string();
        let back: DeForm = serde_json::from_str(&text).unwrap();
        assert_eq!(to_value(&back).unwrap(), to_value(&form).unwrap());
        assert!(back.pairs == Some(Vec::new()) && !back.shrink && back.by_order);
    }

    #[test]
    fn immunofluorescences_pages_are_put_back() {
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        let mut here = CellsGuide::default();
        assert!(images(&here, GuidedStepId::CompareGroups).is_none());
        here.settings.finder = CellFinder::Cellpose;
        here.compare_read = true;
        here.measures = Some(vec!["positive_1".into()]);
        here.engine.pairs = vec![["b".into(), "a".into()]];
        here.min_cells = 12;
        let mut there = CellsGuide::default();
        for step in [GuidedStepId::FindCells, GuidedStepId::CompareGroups] {
            let held = images(&here, step).unwrap();
            assert!(put_images(&mut there, step, json!({"newer": 1})).is_none());
            assert!(put_images(&mut there, step, held.clone()).is_some());
            assert_eq!(images(&there, step), Some(held));
        }
        // Not taken from the record again.
        assert!(there.settings_set && there.compare_read);
    }

    #[test]
    fn a_page_that_was_not_read_yet_has_not_changed() {
        let held = |step, form: &str| GuideStepForm {
            step,
            form: form.into(),
        };
        let (quality, clusters) = (GuidedStepId::Quality, GuidedStepId::Clusters);
        let was = [held(quality, "a"), held(clusters, "b")];
        assert_eq!(other(&was, &was), None);
        assert_eq!(other(&was, &was[1..]), None);
        assert_eq!(other(&[], &was), None);
        assert_eq!(other(&was, &[held(clusters, "c")]), Some(clusters));
    }
}
