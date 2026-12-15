//! Checks the grouping that a differential design can prove invalid before R.

use std::collections::{BTreeSet, HashMap};

use sandhill_proto::{QuickDeBatch, QuickDeDesign, QuickFactor, QuickRequest};

/// The same check used by the panel and by the daemon before contacting R.
pub fn request_problem(request: &QuickRequest) -> Option<String> {
    match request {
        QuickRequest::Differential { settings, .. } => problem(
            &settings.samples,
            &settings.design,
            settings.reduced.as_deref(),
            &settings.batch,
        ),
        QuickRequest::DeCoefficients {
            samples,
            design,
            batch,
        } => problem(samples, design, None, batch),
        _ => None,
    }
}

/// Only analyse formula terms whose meaning can be determined without R.
pub fn problem(
    samples: &[String],
    design: &QuickDeDesign,
    reduced: Option<&str>,
    batch: &QuickDeBatch,
) -> Option<String> {
    if samples.len() < 3 {
        return Some("At least three samples are needed to test a difference.".into());
    }
    check(samples, design, &design.formula, batch)
        .or_else(|| reduced.and_then(|formula| check(samples, design, formula, batch)))
}

#[derive(Default)]
struct Terms<'a> {
    main: Vec<&'a str>,
    crossed: Vec<(&'a str, &'a str)>,
}

/// These are the ready-made designs and straightforward written formulas.
/// Parentheses, subtraction and nested terms in written formulas go to R.
fn terms(formula: &str) -> Option<Terms<'_>> {
    let text = formula.trim().strip_prefix('~')?.trim();
    let mut out = Terms::default();
    let mut token_start = 0;
    let mut tick = false;
    let mut interaction = None;

    for (end, operator) in text
        .char_indices()
        .chain(std::iter::once((text.len(), '+')))
    {
        if operator == '`' {
            tick = !tick;
        }
        if tick || !matches!(operator, '+' | '*' | ':') {
            continue;
        }
        let atom = text[token_start..end].trim();
        let next = end + 1;
        let name = if let Some(quoted) = atom.strip_prefix('`').and_then(|s| s.strip_suffix('`')) {
            if quoted.is_empty() || quoted.contains(['`', '\\']) {
                return None;
            }
            quoted
        } else {
            if atom.is_empty()
                || !atom
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == '.')
            {
                return None;
            }
            atom
        };
        if operator == '+' {
            if let Some((op, left)) = interaction.take() {
                if left != name {
                    out.crossed.push((left, name));
                }
                if op == '*' || left == name {
                    out.main.extend([left, name]);
                }
            } else if name != "0" && name != "1" {
                out.main.push(name);
            }
        } else if interaction.replace((operator, name)).is_some() {
            return None;
        }
        token_start = next;
    }
    (!tick).then_some(out)
}

struct Axis<'a> {
    factor: &'a QuickFactor,
    values: Vec<&'a str>,
    numeric: bool,
}

fn check(
    samples: &[String],
    design: &QuickDeDesign,
    formula: &str,
    batch: &QuickDeBatch,
) -> Option<String> {
    let mut terms = terms(formula)?;
    let mut names: Vec<_> = terms
        .main
        .iter()
        .copied()
        .chain(terms.crossed.iter().flat_map(|&(a, b)| [a, b]))
        .collect();
    let mut crossed: Vec<_> = terms
        .crossed
        .into_iter()
        .filter(|(a, b)| terms.main.contains(a) && terms.main.contains(b))
        .collect();
    if let Some(join) = &design.combined
        && let Some(at) = names.iter().position(|name| *name == join.name)
    {
        names.retain(|name| *name != join.name);
        names.splice(at..at, [join.first.as_str(), join.second.as_str()]);
        terms
            .main
            .extend([join.first.as_str(), join.second.as_str()]);
        crossed.push((&join.first, &join.second));
    }
    let batch_name = batch.factor();
    if let Some(name) = batch_name {
        if names.contains(&name) {
            return Some(format!(
                "{name} is already in the design. Choose a different batch factor or turn batch handling off."
            ));
        }
        names.push(name);
        terms.main.push(name);
    }

    let mut axes: Vec<Axis<'_>> = Vec::new();
    let mut seen = BTreeSet::new();
    for name in names.into_iter().filter(|name| seen.insert(*name)) {
        let Some(factor) = design.factors.iter().find(|factor| factor.name == name) else {
            return Some(format!(
                "There is no sample factor named {name}. Pick a factor from the sample table."
            ));
        };
        let matched: HashMap<_, _> = factor
            .assignments
            .iter()
            .map(|(sample, level)| (sample.as_str(), level.as_str()))
            .collect();
        let values: Vec<_> = samples
            .iter()
            .filter_map(|sample| matched.get(sample.as_str()).copied())
            .collect();
        if values.len() != samples.len() {
            return Some(format!(
                "Some samples have no value for {name}. Fill in their values in the sample table."
            ));
        }
        axes.push(Axis {
            factor,
            values,
            numeric: design.numeric.as_deref() == Some(name),
        });
    }

    for (index, a) in axes.iter().enumerate() {
        for b in &axes[index + 1..] {
            // Without both main effects, a written interaction may be a
            // valid way to fit nested groups. Its missing cells are checked
            // separately. Batch always has a main effect.
            let same_cell_design = crossed.iter().any(|&(x, y)| {
                [x, y].contains(&a.factor.name.as_str()) && [x, y].contains(&b.factor.name.as_str())
            });
            let main = |axis: &Axis<'_>| terms.main.contains(&axis.factor.name.as_str());
            if (same_cell_design || (main(a) && main(b)))
                && let Some(reason) = confounded(a, b)
            {
                return Some(reason);
            }
        }
    }
    for axis in &axes {
        if axis.numeric {
            continue;
        }
        for level in &axis.factor.levels {
            let total = axis.values.iter().filter(|&&value| value == level).count();
            if total < 2 {
                return Some(too_few(level, &axis.factor.name, total));
            }
        }
    }
    for (first, second) in crossed {
        let a = axes.iter().find(|axis| axis.factor.name == first)?;
        let b = axes.iter().find(|axis| axis.factor.name == second)?;
        for x in &a.factor.levels {
            for y in &b.factor.levels {
                let total = a
                    .values
                    .iter()
                    .zip(&b.values)
                    .filter(|&(ax, by)| ax == x && by == y)
                    .count();
                if total < 2 {
                    let who = if total == 0 {
                        "No samples have"
                    } else {
                        "Only one sample has"
                    };
                    return Some(format!(
                        "{who} both {first} = {x} and {second} = {y}. This design needs at least two samples in every combination."
                    ));
                }
            }
        }
    }
    None
}

fn too_few(level: &str, factor: &str, total: usize) -> String {
    let count = if total == 0 {
        "has no samples"
    } else {
        "has only one sample"
    };
    format!("{level} ({factor}) {count}. This design needs at least two samples in each group.")
}

fn confounded(a: &Axis<'_>, b: &Axis<'_>) -> Option<String> {
    let a_to_b = (!a.numeric).then(|| nested(a, b)).flatten();
    let b_to_a = (!b.numeric).then(|| nested(b, a)).flatten();
    if a_to_b.is_some() && b_to_a.is_some() {
        return Some(format!(
            "{} and {} split the samples into the same groups, so they can't be used together in this design.",
            a.factor.name, b.factor.name
        ));
    }
    let (narrow, wide, (group, parent)) = if let Some(pair) = b_to_a {
        (b, a, pair)
    } else {
        (a, b, a_to_b?)
    };
    Some(format!(
        "Every {group} sample is {parent}, and every group in {} belongs to just one group in {}, so these factors can't be used together in this design.",
        narrow.factor.name, wide.factor.name
    ))
}

/// Is each observed level of `narrow` contained in one level of `wide`?
fn nested<'a>(narrow: &Axis<'a>, wide: &Axis<'a>) -> Option<(&'a str, &'a str)> {
    let mut parents = HashMap::new();
    for (&level, &parent) in narrow.values.iter().zip(&wide.values) {
        if parents
            .insert(level, parent)
            .is_some_and(|old| old != parent)
        {
            return None;
        }
    }
    narrow.factor.levels.iter().find_map(|level| {
        parents
            .get_key_value(level.as_str())
            .map(|(&level, &parent)| (level, parent))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::QuickDeCombined;

    fn factors() -> (Vec<String>, QuickDeDesign) {
        let samples: Vec<_> = (1..=18).map(|i| format!("Human_{i:02}")).collect();
        let groups = ["mfM", "mfM0Z", "mfM1Z", "mfM2Z"];
        let split = [0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3];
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
        let design = QuickDeDesign {
            formula: "~ group_2".into(),
            combined: Some(QuickDeCombined {
                name: "group_2".into(),
                first: "siZeb2os".into(),
                second: "group".into(),
            }),
            numeric: None,
            factors: vec![
                make("siZeb2os", &|i| {
                    if split[i] == 0 { "Control" } else { "siZeb2os" }
                }),
                make("group", &|i| groups[split[i]]),
                make("treatment", &|i| {
                    if i % 2 == 0 { "vehicle" } else { "drug" }
                }),
            ],
        };
        (samples, design)
    }

    #[test]
    fn blocked_group_2_explains_the_si_zeb2os_split() {
        let (samples, design) = factors();
        let issue = problem(&samples, &design, None, &QuickDeBatch::None).unwrap();
        assert!(issue.starts_with("Every mfM sample is Control"), "{issue}");
        assert!(issue.contains("group in siZeb2os"), "{issue}");
    }

    #[test]
    fn nested_batch_cannot_be_fit_with_its_group() {
        let (samples, mut design) = factors();
        design.combined = None;
        design.formula = "~ siZeb2os".into();
        let batch = QuickDeBatch::Model {
            factor: "group".into(),
        };
        let issue = problem(&samples, &design, None, &batch).unwrap();
        assert!(issue.contains("can't be used together"), "{issue}");
    }

    #[test]
    fn a_single_sample_in_a_level_has_a_plain_reason() {
        let (mut samples, mut design) = factors();
        samples.retain(|sample| {
            !["Human_02", "Human_03", "Human_04", "Human_05", "Human_06"].contains(&sample.as_str())
        });
        design.combined = None;
        design.formula = "~ siZeb2os".into();
        let issue = problem(&samples, &design, None, &QuickDeBatch::None).unwrap();
        assert!(
            issue.contains("Control (siZeb2os) has only one sample"),
            "{issue}"
        );
    }

    #[test]
    fn crossed_design_and_straightforward_own_formula_pass() {
        let (samples, mut design) = factors();
        design.combined.as_mut().unwrap().second = "treatment".into();
        assert_eq!(problem(&samples, &design, None, &QuickDeBatch::None), None);
        design.combined = None;
        design.formula = "~ siZeb2os * treatment".into();
        assert_eq!(
            problem(
                &samples,
                &design,
                Some("~ siZeb2os + treatment"),
                &QuickDeBatch::None
            ),
            None
        );
    }

    #[test]
    fn a_missing_cell_blocks_an_interaction_but_not_an_additive_design() {
        let (mut samples, mut design) = factors();
        samples.retain(|sample| !["Human_08", "Human_10"].contains(&sample.as_str()));
        design.combined = None;
        design.formula = "~ group * treatment".into();
        let issue = problem(&samples, &design, None, &QuickDeBatch::None).unwrap();
        assert!(
            issue.contains("No samples have both group = mfM0Z and treatment = drug"),
            "{issue}"
        );
        design.formula = "~ group + treatment".into();
        assert_eq!(problem(&samples, &design, None, &QuickDeBatch::None), None);
    }
}
