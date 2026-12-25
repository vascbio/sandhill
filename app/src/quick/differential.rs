//! Find Changed Genes (`docs/design/find-changed-genes-plan.md`): the
//! form's choices, its ready-made designs, and the request it sends.
//! Ported from `app/src/quick/differential.rs`; `view::differential` draws
//! it.

use sandhill_proto::{
    QuickCard, QuickCardTable, QuickComparison, QuickDeBatch, QuickDeCombined, QuickDeContrast,
    QuickDeDesign, QuickDeMethod, QuickDeOutput, QuickDeSettings, QuickFactor, QuickRequest,
};
use serde::{Deserialize, Serialize};

use super::{factors, file_safe, usable, variable_name, variable_name_with_limit};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Question {
    ChosenPairs,
    EachReference,
    AnyGroup,
    WithinGenotype,
    GenotypePerDose,
    SameAtEveryDose,
    Interaction,
    RespondAtAll,
    Trend,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BatchChoice {
    #[default]
    None,
    Model,
    Pairs,
    Sva,
    Ruv,
    CombatSeq,
    CombatRef,
}

impl BatchChoice {
    pub const ALL: [Self; 7] = [
        Self::None,
        Self::Model,
        Self::Pairs,
        Self::Sva,
        Self::Ruv,
        Self::CombatSeq,
        Self::CombatRef,
    ];

    pub const fn labels(self) -> (&'static str, &'static str) {
        match self {
            Self::None => ("None", "No batch correction."),
            Self::Model => (
                "Batch in the model",
                "Recommended when batches were recorded. The test separates batch from the comparison.",
            ),
            Self::Pairs => (
                "Pairs or donors in the model",
                "For measurements before and after, or matched samples.",
            ),
            Self::Sva => (
                "Unknown batches: SVA",
                "svaseq estimates hidden factors when batches were not recorded.",
            ),
            Self::Ruv => (
                "Unknown batches: RUVSeq",
                "RUVg estimates hidden factors using the least changed genes from a first pass.",
            ),
            Self::CombatSeq => (
                "ComBat-seq",
                "Corrects the counts before testing. Batch in the model is usually preferred.",
            ),
            Self::CombatRef => (
                "ComBat-ref",
                "Corrects the counts toward the batch with the least dispersion, which is kept unchanged.",
            ),
        }
    }

    /// The choice a recorded or suggested Batch handling shows as.
    pub const fn of(batch: &QuickDeBatch) -> Self {
        match batch {
            QuickDeBatch::None => Self::None,
            QuickDeBatch::Model { .. } => Self::Model,
            QuickDeBatch::Pairs { .. } => Self::Pairs,
            QuickDeBatch::Sva => Self::Sva,
            QuickDeBatch::Ruv => Self::Ruv,
            QuickDeBatch::CombatSeq { .. } => Self::CombatSeq,
            QuickDeBatch::CombatRef { .. } => Self::CombatRef,
        }
    }

    pub const fn named(self) -> bool {
        matches!(
            self,
            Self::Model | Self::Pairs | Self::CombatSeq | Self::CombatRef
        )
    }

    pub(super) fn request(self, factor: Option<&str>) -> Option<QuickDeBatch> {
        Some(match self {
            Self::None => QuickDeBatch::None,
            Self::Model => QuickDeBatch::Model {
                factor: factor?.into(),
            },
            Self::Pairs => QuickDeBatch::Pairs {
                factor: factor?.into(),
            },
            Self::Sva => QuickDeBatch::Sva,
            Self::Ruv => QuickDeBatch::Ruv,
            Self::CombatSeq => QuickDeBatch::CombatSeq {
                factor: factor?.into(),
            },
            Self::CombatRef => QuickDeBatch::CombatRef {
                factor: factor?.into(),
            },
        })
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct DeForm {
    pub method: QuickDeMethod,
    pub first: Option<String>,
    pub second: Option<String>,
    pub question: Option<Question>,
    pub effect: Option<QuickDeContrast>,
    /// `None` uses the first pair; an empty list means every pair was unticked.
    pub pairs: Option<Vec<QuickDeContrast>>,
    pub own: bool,
    pub own_lrt: bool,
    pub by_coefficient: bool,
    #[serde(skip)]
    pub coefficients: Option<(QuickRequest, Vec<String>)>,
    pub batch: BatchChoice,
    pub batch_factor: Option<String>,
    pub shrink: bool,
    pub quality_weights: bool,
    pub custom_low_expression: bool,
    /// A guided analysis with three or more groups starts with each group
    /// against the reference, so no group is left out (Juanjose, 2026-11-21).
    pub each_by_default: bool,
    /// ATAC-seq: usable fragments (DiffBind's default) or the counts in the
    /// regions; CUT&RUN and CUT&Tag with E. coli DNA named also the spike-in.
    /// `None` until chosen: the analysis's own default
    /// (`atac_steps::normalise`).
    pub normalise: Option<sandhill_proto::QuickNormalise>,
    /// A guided analysis compares its first factor unless one is chosen
    /// here (Juanjose, 2026-12-14, Q1362: the first factor groups the
    /// samples); Explore a Table guesses one by its name.
    pub by_order: bool,
}

impl Default for DeForm {
    fn default() -> Self {
        Self {
            method: QuickDeMethod::Deseq2,
            first: None,
            second: None,
            question: None,
            effect: None,
            pairs: None,
            own: false,
            own_lrt: false,
            by_coefficient: false,
            coefficients: None,
            batch: BatchChoice::default(),
            batch_factor: None,
            shrink: true,
            quality_weights: false,
            custom_low_expression: false,
            each_by_default: false,
            normalise: None,
            by_order: false,
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct Effect {
    pub contrast: QuickDeContrast,
    pub comparison: QuickComparison,
}

impl Effect {
    pub fn label(&self) -> String {
        format!("{} vs {}", self.comparison.higher, self.comparison.lower)
    }

    fn levels(factor: &str, higher: &str, lower: &str) -> Self {
        Self {
            comparison: QuickComparison {
                higher: higher.into(),
                lower: lower.into(),
            },
            contrast: QuickDeContrast::Levels {
                factor: factor.into(),
                higher: higher.into(),
                lower: lower.into(),
                at: vec![],
            },
        }
    }

    pub fn coefficient(name: &str) -> Self {
        Self {
            contrast: QuickDeContrast::Coefficient { name: name.into() },
            comparison: QuickComparison {
                higher: name.into(),
                lower: "zero".into(),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectChoice {
    All,
    One,
    Pairs,
}

pub struct ReadyDesign {
    pub question: Question,
    /// Its name, made from the factors and their levels (Juanjose,
    /// 2026-12-15, F4): "dexamethasone vs untreated within each cell_line".
    pub title: String,
    /// When to use it, in the same words.
    pub note: String,
    pub formula: String,
    pub reduced: Option<String>,
    pub combined: Option<QuickDeCombined>,
    pub numeric: Option<String>,
    pub effects: Vec<Effect>,
    pub effect_choice: EffectChoice,
}

impl ReadyDesign {
    fn new(
        question: Question,
        title: impl Into<String>,
        note: impl Into<String>,
        formula: String,
        effects: Vec<Effect>,
    ) -> Self {
        Self {
            question,
            title: title.into(),
            note: note.into(),
            formula,
            reduced: None,
            combined: None,
            numeric: None,
            effects,
            effect_choice: EffectChoice::All,
        }
    }

    fn design(&self, card: &QuickCard) -> QuickDeDesign {
        QuickDeDesign {
            formula: self.formula.clone(),
            factors: factors(card).to_vec(),
            combined: self.combined.clone(),
            numeric: self.numeric.clone(),
        }
    }
}

pub fn r_term(name: &str) -> String {
    let mut chars = name.chars();
    if chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_'))
        && !matches!(
            name,
            "if" | "else"
                | "repeat"
                | "while"
                | "function"
                | "for"
                | "in"
                | "next"
                | "break"
                | "TRUE"
                | "FALSE"
                | "NULL"
                | "Inf"
                | "NaN"
                | "NA"
                | "NA_integer_"
                | "NA_real_"
                | "NA_complex_"
                | "NA_character_"
        )
    {
        name.into()
    } else {
        format!("`{}`", name.replace('\\', "\\\\").replace('`', "\\`"))
    }
}

/// A level of `factor` renamed from `old` to `new` in `contrast`. A
/// coefficient is R's own name and is left as it is.
pub fn rename_level(contrast: &mut QuickDeContrast, factor: &str, old: &str, new: &str) {
    let swap = |level: &mut String| {
        if level == old {
            *level = new.to_string();
        }
    };
    match contrast {
        QuickDeContrast::Levels {
            factor: of,
            higher,
            lower,
            at,
        } => {
            if of == factor {
                swap(higher);
                swap(lower);
            }
            for (of, level) in at {
                if of == factor {
                    swap(level);
                }
            }
        }
        QuickDeContrast::Interaction {
            first,
            second,
            first_higher,
            second_higher,
        } => {
            if first == factor {
                swap(first_higher);
            }
            if second == factor {
                swap(second_higher);
            }
        }
        QuickDeContrast::Coefficient { .. } => {}
    }
}

/// Every ordered pair, starting with the comparisons against the reference.
pub fn all_pairs(factor: &QuickFactor) -> Vec<Effect> {
    factor
        .levels
        .iter()
        .flat_map(|lower| {
            factor
                .levels
                .iter()
                .filter(move |higher| *higher != lower)
                .map(move |higher| Effect::levels(&factor.name, higher, lower))
        })
        .collect()
}

pub fn ready_designs(
    first: &QuickFactor,
    second: Option<&QuickFactor>,
    card: &QuickCard,
) -> Vec<ReadyDesign> {
    let a = r_term(&first.name);
    let form = |terms: &str| format!("~ {terms}");
    let reference = |factor: &QuickFactor| {
        factor
            .levels
            .iter()
            .skip(1)
            .map(|higher| Effect::levels(&factor.name, higher, &factor.levels[0]))
            .collect()
    };
    let mut designs = Vec::new();
    if let Some(second) = second {
        let b = r_term(&second.name);
        let mut group = "group".to_string();
        let mut i = 2;
        while factors(card).iter().any(|f| f.name == group) {
            group = format!("group_{i}");
            i += 1;
        }
        let combined = QuickDeCombined {
            name: group.clone(),
            first: first.name.clone(),
            second: second.name.clone(),
        };
        let pair = |a: &str, b: &str| format!("{a}_{b}");
        let within: Vec<_> = first
            .levels
            .iter()
            .flat_map(|a| {
                second.levels.iter().skip(1).map(|higher| {
                    Effect::levels(&group, &pair(a, higher), &pair(a, &second.levels[0]))
                })
            })
            .collect();
        let across = second
            .levels
            .iter()
            .flat_map(|b| {
                first.levels.iter().skip(1).map(|higher| {
                    Effect::levels(&group, &pair(higher, b), &pair(&first.levels[0], b))
                })
            })
            .collect();
        // "Compare treatment within each cell_line": the first factor's
        // levels compared in each level of the second, first and chosen
        // unless another is (Juanjose, 2026-12-15: the recommended start of
        // 2026-11-19, the drug within each genotype, with the drug under
        // Compare).
        let mut across_design = ReadyDesign::new(
            Question::GenotypePerDose,
            format!("{} within each {}", versus(first), second.name),
            format!(
                "Recommended start: {} compared separately in each {}, so each can respond differently.",
                first.name, second.name
            ),
            form(&group),
            across,
        );
        across_design.combined = Some(combined.clone());
        designs.push(across_design);
        let mut within_design = ReadyDesign::new(
            Question::WithinGenotype,
            format!("{} within each {}", versus(second), first.name),
            format!(
                "The other way round: {} compared separately in each {}.",
                second.name, first.name
            ),
            form(&group),
            within,
        );
        within_design.combined = Some(combined);
        designs.push(within_design);
        let mut additive = ReadyDesign::new(
            Question::SameAtEveryDose,
            format!("{}, the same in every {}", versus(first), second.name),
            format!(
                "Use when {} is expected to change genes the same way in every {}; {} is accounted for.",
                first.name, second.name, second.name
            ),
            form(&format!("{b} + {a}")),
            all_pairs(first),
        );
        additive.effect_choice = EffectChoice::One;
        designs.push(additive);
        let full = form(&format!("{a} + {b} + {a}:{b}"));
        let interaction = first
            .levels
            .iter()
            .skip(1)
            .flat_map(|a| {
                second.levels.iter().skip(1).map(move |b| Effect {
                    contrast: QuickDeContrast::Interaction {
                        first: first.name.clone(),
                        second: second.name.clone(),
                        first_higher: a.clone(),
                        second_higher: b.clone(),
                    },
                    comparison: QuickComparison {
                        higher: format!("{b} effect in {a}"),
                        lower: format!("{b} effect in {}", first.levels[0]),
                    },
                })
            })
            .collect();
        let mut interact = ReadyDesign::new(
            Question::Interaction,
            match first.levels.as_slice() {
                [_, higher] => format!("Does {higher} act differently by {}?", second.name),
                _ => format!("Does the {} effect differ by {}?", first.name, second.name),
            },
            format!(
                "Tests whether the response to {} differs between {} levels.",
                first.name, second.name
            ),
            full.clone(),
            interaction,
        );
        if second.levels.len() > 2 {
            interact.reduced = Some(form(&format!("{a} + {b}")));
            interact.effect_choice = EffectChoice::One;
        }
        designs.push(interact);
        let respond = first
            .levels
            .iter()
            .flat_map(|a| {
                second.levels.iter().skip(1).map(|dose| {
                    let mut effect = Effect::levels(&second.name, dose, &second.levels[0]);
                    effect.comparison = QuickComparison {
                        higher: pair(a, dose),
                        lower: pair(a, &second.levels[0]),
                    };
                    if let QuickDeContrast::Levels { at, .. } = &mut effect.contrast {
                        at.push((first.name.clone(), a.clone()));
                    }
                    effect
                })
            })
            .collect();
        let mut response = ReadyDesign::new(
            Question::RespondAtAll,
            format!(
                "Genes that differ by {}, in {} {} group",
                second.name,
                if first.levels.len() == 2 {
                    "either"
                } else {
                    "any"
                },
                first.name
            ),
            format!(
                "Finds a difference between {} levels whether or not {} changes it.",
                second.name, first.name
            ),
            full,
            respond,
        );
        response.reduced = Some(form(&a));
        response.effect_choice = EffectChoice::One;
        designs.push(response);
        let numeric = if is_numeric(second) {
            Some((second, Some(&a)))
        } else if is_numeric(first) {
            Some((first, Some(&b)))
        } else {
            None
        };
        if let Some((dose, covariate)) = numeric {
            designs.push(trend(dose, covariate.map(String::as_str)));
        }
    } else {
        let mut pairs = ReadyDesign::new(
            Question::ChosenPairs,
            "Compare chosen pairs",
            "Use for one or more specific comparisons, such as treated vs control. Each ticked pair gets its own results table.",
            form(&a),
            all_pairs(first),
        );
        pairs.effect_choice = EffectChoice::Pairs;
        designs.push(pairs);
        designs.push(ReadyDesign::new(
            Question::EachReference,
            format!("Each {} against {}", first.name, first.levels[0]),
            format!(
                "One table for each {} compared with {}, the first level.",
                first.name, first.levels[0]
            ),
            form(&a),
            reference(first),
        ));
        if first.levels.len() >= 3 {
            let mut any = ReadyDesign::new(
                Question::AnyGroup,
                format!("Any difference among the {} levels", first.name),
                format!(
                    "Use to find whether any of the {} {} levels differ.",
                    first.levels.len(),
                    first.name
                ),
                form(&a),
                all_pairs(first),
            );
            any.reduced = Some("~ 1".into());
            any.effect_choice = EffectChoice::One;
            designs.push(any);
        }
        if is_numeric(first) {
            designs.push(trend(first, None));
        }
    }
    designs
}

/// The chosen ready-made design's name when it makes one table per
/// comparison, for the Guide's comparisons line past two and the line of
/// what runs (Juanjose, 2026-12-15, part 3): "dexamethasone vs untreated
/// within each cell_line".
pub fn summary_title(form: &DeForm, card: &QuickCard, table: &QuickCardTable) -> Option<String> {
    if form.own {
        return None;
    }
    let choices = form.choices(card, table);
    let (first, second) = form.chosen(&choices);
    let designs = ready_designs(first?, second, card);
    form.ready(&designs)
        .filter(|design| design.effect_choice == EffectChoice::All)
        .map(|design| design.title.clone())
}

/// A factor's levels against its first, as a design's name says them:
/// "dexamethasone vs untreated" for two, "each dose against 0" for more.
fn versus(factor: &QuickFactor) -> String {
    match factor.levels.as_slice() {
        [lower, higher] => format!("{higher} vs {lower}"),
        [lower, ..] => format!("each {} against {lower}", factor.name),
        [] => factor.name.clone(),
    }
}

fn is_numeric(factor: &QuickFactor) -> bool {
    let parsed: Vec<_> = factor
        .levels
        .iter()
        .filter_map(|level| level.parse::<f64>().ok().filter(|x| x.is_finite()))
        .collect();
    parsed.len() == factor.levels.len()
        && parsed
            .iter()
            .enumerate()
            .all(|(i, x)| !parsed[..i].contains(x))
}

fn trend(dose: &QuickFactor, covariate: Option<&str>) -> ReadyDesign {
    let name = r_term(&dose.name);
    let formula = match covariate {
        Some(covariate) => format!("~ {covariate} + {name}"),
        None => format!("~ {name}"),
    };
    let mut effect = Effect::coefficient(&name);
    effect.comparison.higher = format!("one more unit of {}", dose.name);
    effect.comparison.lower = "the starting dose".into();
    let mut design = ReadyDesign::new(
        Question::Trend,
        format!("Genes that rise or fall with {}", dose.name),
        format!(
            "Use when a steady increase or decrease per unit of {} is plausible.",
            dose.name
        ),
        formula,
        vec![effect],
    );
    design.numeric = Some(dose.name.clone());
    design
}

pub fn batch_formula(formula: &str, choice: BatchChoice, factor: Option<&str>) -> String {
    match (choice, factor, formula.trim().strip_prefix('~')) {
        (BatchChoice::Model | BatchChoice::Pairs, Some(factor), Some(rhs)) => {
            format!("~ {} + {}", r_term(factor), rhs.trim())
        }
        _ => formula.to_string(),
    }
}

pub fn test_label(method: QuickDeMethod, lrt: bool) -> &'static str {
    match (method, lrt) {
        (QuickDeMethod::Deseq2, false) => "Wald test",
        (QuickDeMethod::Deseq2, true) => "Likelihood ratio test (LRT)",
        (QuickDeMethod::Edger, _) => "Quasi-likelihood F-test",
        (QuickDeMethod::Limma, false) => "Moderated t-test",
        (QuickDeMethod::Limma, true) => "Moderated F-test",
    }
}

impl DeForm {
    pub fn ready_problem(
        &self,
        ready: &ReadyDesign,
        card: &QuickCard,
        table: &QuickCardTable,
        samples: &[String],
        batch: &QuickDeBatch,
    ) -> Option<String> {
        use sandhill_daemon::quick::differential_design::problem;
        let mut message = problem(
            samples,
            &ready.design(card),
            ready.reduced.as_deref(),
            batch,
        )?;
        let choices = self.choices(card, table);
        if let (Some(first), Some(second)) = self.chosen(&choices) {
            let mut alternatives: Vec<_> = choices
                .into_iter()
                .filter(|factor| {
                    factor.name != first.name
                        && factor.name != second.name
                        && batch.factor() != Some(factor.name.as_str())
                })
                .collect();
            alternatives.sort_by_key(|factor| !factor.name.eq_ignore_ascii_case("treatment"));
            if let Some(other) = alternatives.into_iter().find(|other| {
                ready_designs(first, Some(other), card)
                    .into_iter()
                    .find(|option| option.question == ready.question)
                    .is_some_and(|option| {
                        problem(
                            samples,
                            &option.design(card),
                            option.reduced.as_deref(),
                            batch,
                        )
                        .is_none()
                    })
            }) {
                message.push_str(&format!(" Pick {} as the second factor.", other.name));
            }
        }
        Some(message)
    }

    pub fn selected_problem(
        &self,
        card: &QuickCard,
        table: &QuickCardTable,
        formula: &str,
        reduced: &str,
        samples: &[String],
    ) -> Option<String> {
        let choices = self.choices(card, table);
        let (first, second) = self.chosen(&choices);
        let batch = self
            .batch
            .request(self.batch_factor(&choices, first, second))?;
        if self.own {
            return sandhill_daemon::quick::differential_design::problem(
                samples,
                &self.own_design(card, formula),
                self.own_lrt.then_some(reduced),
                &batch,
            );
        }
        let designs = ready_designs(first?, second, card);
        self.ready_problem(self.ready(&designs)?, card, table, samples, &batch)
    }

    pub fn choices<'a>(&self, card: &'a QuickCard, table: &QuickCardTable) -> Vec<&'a QuickFactor> {
        let samples = table.samples.as_ref().and_then(|k| k.usable());
        factors(card)
            .iter()
            .filter(|f| {
                f.levels.len() >= 2
                    && samples.is_some_and(|samples| {
                        f.assignments.iter().any(|(s, _)| samples.contains(s))
                    })
            })
            .collect()
    }

    pub fn chosen<'a>(
        &self,
        choices: &[&'a QuickFactor],
    ) -> (Option<&'a QuickFactor>, Option<&'a QuickFactor>) {
        let first = choices
            .iter()
            .copied()
            .find(|f| Some(&f.name) == self.first.as_ref())
            .or_else(|| self.by_order.then(|| choices.first().copied()).flatten())
            .or_else(|| {
                choices.iter().copied().find(|f| {
                    ["condition", "genotype", "treatment", "group"]
                        .iter()
                        .any(|name| f.name.eq_ignore_ascii_case(name))
                })
            })
            .or_else(|| choices.first().copied());
        let second = choices.iter().copied().find(|f| {
            Some(&f.name) == self.second.as_ref()
                && Some(f.name.as_str()) != first.map(|f| f.name.as_str())
        });
        (first, second)
    }

    /// A level of `factor` renamed from `old` to `new` (Q1361): the
    /// comparisons chosen for the next run follow it.
    pub fn rename_level(&mut self, factor: &str, old: &str, new: &str) {
        for contrast in self
            .effect
            .iter_mut()
            .chain(self.pairs.iter_mut().flatten())
        {
            rename_level(contrast, factor, old, new);
        }
    }

    /// Another factor groups the samples (Q1362): the comparisons chosen
    /// for the old grouping go, so the next run compares the new first
    /// factor as it would by default. A formula of one's own stays.
    pub fn regrouped(&mut self) {
        self.first = None;
        self.second = None;
        self.question = None;
        self.effect = None;
        self.pairs = None;
        self.batch_factor = None;
    }

    /// The ready-made design picked, else the first; see `each_by_default`.
    pub fn ready<'a>(&self, designs: &'a [ReadyDesign]) -> Option<&'a ReadyDesign> {
        self.ready_index(designs).map(|index| &designs[index])
    }

    fn ready_index(&self, designs: &[ReadyDesign]) -> Option<usize> {
        designs
            .iter()
            .position(|d| Some(d.question) == self.question)
            .or_else(|| {
                designs.iter().position(|d| {
                    self.each_by_default
                        && d.question == Question::EachReference
                        && d.effects.len() > 1
                })
            })
            .or_else(|| (!designs.is_empty()).then_some(0))
    }

    pub fn batch_factor<'a>(
        &self,
        choices: &[&'a QuickFactor],
        first: Option<&QuickFactor>,
        second: Option<&QuickFactor>,
    ) -> Option<&'a str> {
        if !self.batch.named() {
            return None;
        }
        let candidates = || {
            choices.iter().copied().filter(|f| {
                self.own
                    || (Some(f.name.as_str()) != first.map(|f| f.name.as_str())
                        && Some(f.name.as_str()) != second.map(|f| f.name.as_str()))
            })
        };
        candidates()
            .find(|f| Some(&f.name) == self.batch_factor.as_ref())
            .or_else(|| {
                candidates().find(|f| match self.batch {
                    BatchChoice::Pairs => ["donor", "pair", "subject"]
                        .iter()
                        .any(|word| f.name.to_ascii_lowercase().contains(word)),
                    _ => f.name.to_ascii_lowercase().contains("batch"),
                })
            })
            .or_else(|| candidates().next())
            .map(|f| f.name.as_str())
    }

    pub fn pick<'a>(&self, effects: &'a [Effect]) -> Option<&'a Effect> {
        effects
            .iter()
            .find(|e| Some(&e.contrast) == self.effect.as_ref())
            .or_else(|| effects.first())
    }

    pub fn pair_checked(&self, effect: &Effect, index: usize) -> bool {
        self.pairs
            .as_ref()
            .map_or(index == 0, |pairs| pairs.contains(&effect.contrast))
    }

    pub fn set_pair(&mut self, card: &QuickCard, contrast: &QuickDeContrast, checked: bool) {
        let pairs = self.pairs.get_or_insert_with(|| {
            let QuickDeContrast::Levels {
                factor,
                higher,
                lower,
                ..
            } = contrast
            else {
                return Vec::new();
            };
            let Some(factor) = factors(card).iter().find(|f| &f.name == factor) else {
                return Vec::new();
            };
            match factor.levels.as_slice() {
                [reference, other, ..] if higher != other || lower != reference => {
                    vec![QuickDeContrast::Levels {
                        factor: factor.name.clone(),
                        higher: other.clone(),
                        lower: reference.clone(),
                        at: Vec::new(),
                    }]
                }
                _ => Vec::new(),
            }
        });
        if checked {
            if !pairs.contains(contrast) {
                pairs.push(contrast.clone());
            }
        } else {
            pairs.retain(|pair| pair != contrast);
        }
    }

    pub fn reset_pairs(&mut self) {
        self.pairs = None;
    }

    pub fn own_design(&self, card: &QuickCard, formula: &str) -> QuickDeDesign {
        QuickDeDesign {
            formula: formula.trim().into(),
            factors: factors(card).to_vec(),
            numeric: None,
            combined: None,
        }
    }

    pub fn coefficients_request(
        &self,
        card: &QuickCard,
        table: &QuickCardTable,
        formula: &str,
        batch: Option<&str>,
    ) -> Option<QuickRequest> {
        Some(QuickRequest::DeCoefficients {
            samples: usable(&table.samples)?,
            design: Box::new(self.own_design(card, formula)),
            batch: self.batch.request(batch)?,
        })
    }

    pub fn coefficients_for(&self, request: &Option<QuickRequest>) -> &[String] {
        self.coefficients
            .as_ref()
            .filter(|(old, _)| Some(old) == request.as_ref())
            .map_or(&[], |(_, names)| names)
    }

    pub fn active_design(
        &self,
        card: &QuickCard,
        table: &QuickCardTable,
        formula: &str,
    ) -> Option<(QuickDeDesign, Option<String>)> {
        let choices = self.choices(card, table);
        let (first, second) = self.chosen(&choices);
        let batch = self
            .batch_factor(&choices, first, second)
            .map(str::to_owned);
        let design = if self.own {
            if formula.trim().is_empty() {
                return None;
            }
            self.own_design(card, formula)
        } else {
            self.ready(&ready_designs(first?, second, card))?
                .design(card)
        };
        Some((design, batch))
    }

    pub fn request(
        &self,
        card: &QuickCard,
        table: &QuickCardTable,
        formula: &str,
        reduced: &str,
        taken: &mut Vec<String>,
    ) -> Option<QuickRequest> {
        let choices = self.choices(card, table);
        let (first, second) = self.chosen(&choices);
        let batch_name = self.batch_factor(&choices, first, second);
        let batch = self.batch.request(batch_name)?;
        let (design, reduced, effects) = if self.own {
            if formula.trim().is_empty() || (self.own_lrt && reduced.trim().is_empty()) {
                return None;
            }
            let effects = if self.by_coefficient {
                self.coefficients_for(&self.coefficients_request(card, table, formula, batch_name))
                    .iter()
                    .map(|name| Effect::coefficient(name))
                    .collect()
            } else {
                all_pairs(first?)
            };
            (
                self.own_design(card, formula),
                self.own_lrt.then(|| reduced.trim().into()),
                vec![self.pick(&effects)?.clone()],
            )
        } else {
            let mut designs = ready_designs(first?, second, card);
            let index = self.ready_index(&designs)?;
            let ready = designs.swap_remove(index);
            let design = ready.design(card);
            let effects = match ready.effect_choice {
                EffectChoice::All => ready.effects,
                EffectChoice::One => vec![self.pick(&ready.effects)?.clone()],
                EffectChoice::Pairs => ready
                    .effects
                    .into_iter()
                    .enumerate()
                    .filter(|(index, effect)| self.pair_checked(effect, *index))
                    .map(|(_, effect)| effect)
                    .collect(),
            };
            if effects.is_empty() {
                return None;
            }
            (design, ready.reduced, effects)
        };
        let samples = usable(&table.samples)?;
        if samples.len() < 3 {
            return None;
        }
        let gene = usable(&table.gene)?;
        let method = match self.method {
            QuickDeMethod::Deseq2 => "deseq2",
            QuickDeMethod::Edger => "edger",
            QuickDeMethod::Limma => "limma",
        };
        // Reserve room for the method and comparison even with a long input name.
        let short = |name: &str, width: usize| -> String { name.chars().take(width).collect() };
        let stem = format!("{}_{method}", short(&table.name, 20));
        let outputs = effects
            .into_iter()
            .map(|effect| {
                let base = file_safe(&format!(
                    "{stem}_{}_vs_{}.csv",
                    short(&effect.comparison.higher, 14),
                    short(&effect.comparison.lower, 14)
                ));
                let name = variable_name_with_limit(&base, None, taken, 60);
                taken.push(name.clone());
                QuickDeOutput {
                    name,
                    contrast: effect.contrast,
                    comparison: effect.comparison,
                }
            })
            .collect();
        let normalized = variable_name(&format!("{stem}_normalized.csv"), None, taken);
        Some(QuickRequest::Differential {
            table: table.name.clone(),
            settings: Box::new(QuickDeSettings {
                method: self.method,
                chip: false,
                fragments: false,
                design,
                reduced,
                batch,
                shrink: self.shrink && self.method == QuickDeMethod::Deseq2,
                quality_weights: self.quality_weights && self.method == QuickDeMethod::Limma,
                low_expression: None,
                gene,
                label: usable(&table.labels),
                samples,
                cutoffs: card.cutoffs,
                outputs,
                normalized,
                directory: "results".into(),
                library_sizes: None,
                normalise: None,
                annotation_file: None,
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::Known;

    #[test]
    fn confounded_ready_design_suggests_a_second_factor_that_works() {
        let samples: Vec<_> = (1..=18).map(|i| format!("Human_{i:02}")).collect();
        let make = |name: &str, level: &dyn Fn(usize) -> &'static str| {
            QuickFactor::from_pairs(
                name.into(),
                samples
                    .iter()
                    .enumerate()
                    .map(|(i, s)| (s.clone(), level(i).into()))
                    .collect(),
            )
        };
        let first = make("siZeb2os", &|i| if i < 6 { "Control" } else { "siZeb2os" });
        let second = make("group", &|i| match i {
            0..=5 => "mfM",
            6..=9 => "mfM0Z",
            10..=13 => "mfM1Z",
            _ => "mfM2Z",
        });
        let treatment = make("treatment", &|i| {
            if i % 2 == 0 { "vehicle" } else { "drug" }
        });
        let card = QuickCard {
            factors: Some(Known::told(vec![first.clone(), second.clone(), treatment])),
            ..Default::default()
        };
        let table: QuickCardTable = serde_json::from_value(serde_json::json!({
            "name": "airway", "file": "airway.csv", "samples": Known::told(samples.clone()),
            "kind": Known::told(sandhill_proto::QuickTableKind::Counts)
        }))
        .unwrap();
        let form = DeForm {
            first: Some(first.name.clone()),
            second: Some(second.name.clone()),
            ..Default::default()
        };
        let designs = ready_designs(&first, Some(&second), &card);
        assert!(designs.iter().all(|design| {
            form.ready_problem(design, &card, &table, &samples, &QuickDeBatch::None)
                .is_some()
        }));
        let reason = form
            .selected_problem(&card, &table, "", "", &samples)
            .unwrap();
        assert!(
            reason.starts_with("Every mfM sample is Control"),
            "{reason}"
        );
        assert!(
            reason.ends_with("Pick treatment as the second factor."),
            "{reason}"
        );
        let corrected = DeForm {
            second: Some("treatment".into()),
            ..form
        };
        assert_eq!(
            corrected.selected_problem(&card, &table, "", "", &samples),
            None
        );
    }
}
