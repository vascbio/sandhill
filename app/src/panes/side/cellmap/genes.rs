//! The genes a map can be coloured by, and finding one by its name. The
//! names are read once, so typing never asks the session.

use sandhill_proto::{CellMapGeneNames, CellMapMatrix};

use super::reads::Colouring;

/// The genes of one matrix, in its order.
#[derive(Debug, PartialEq)]
pub struct Genes {
    pub matrix: CellMapMatrix,
    genes: Vec<Gene>,
}

#[derive(Debug, PartialEq)]
pub struct Gene {
    /// The name the object knows it by.
    pub name: String,
    /// Its symbol, when the name is an Ensembl ID.
    pub symbol: Option<String>,
    /// Which of the genes that share the name, and how many do.
    pub twin: Option<(u32, u32)>,
    /// The name and the symbol in small letters, to look in.
    folded: [String; 2],
}

/// The genes a few letters find: the best of them, and how many more.
#[derive(Debug, Default, PartialEq)]
pub struct Found {
    pub genes: Vec<usize>,
    pub more: usize,
}

impl Gene {
    /// The name people know: the symbol when the name is an ID.
    pub fn said(&self) -> &str {
        self.symbol.as_deref().unwrap_or(&self.name)
    }

    /// What tells it from others that are said the same: "1 of 2", or the
    /// ID behind a symbol.
    pub fn beside(&self) -> Option<String> {
        match (self.twin, &self.symbol) {
            (Some((nth, of)), _) => Some(format!("{nth} of {of}")),
            (None, Some(_)) => Some(self.name.clone()),
            (None, None) => None,
        }
    }

    pub fn colouring(&self, matrix: &CellMapMatrix) -> Colouring {
        Colouring::Gene {
            name: self.name.clone(),
            nth: self.twin.map(|(nth, _)| nth),
            matrix: matrix.clone(),
        }
    }

    /// How well `needle` (in small letters) names it: 0 its whole name, 1
    /// how it begins, 2 anywhere in it.
    fn rank(&self, needle: &str) -> Option<u8> {
        let words = || self.folded.iter().filter(|w| !w.is_empty());
        if words().any(|w| w == needle) {
            Some(0)
        } else if words().any(|w| w.starts_with(needle)) {
            Some(1)
        } else {
            words().any(|w| w.contains(needle)).then_some(2)
        }
    }
}

impl Genes {
    pub fn new(matrix: CellMapMatrix, names: CellMapGeneNames) -> Self {
        let mut shared = std::collections::HashMap::<&str, u32>::new();
        for name in names.names.iter().flatten() {
            *shared.entry(name).or_default() += 1;
        }
        shared.retain(|_, n| *n > 1);
        let mut nth = std::collections::HashMap::<&str, u32>::new();
        let mut genes = Vec::with_capacity(names.names.len());
        for (i, name) in names.names.iter().enumerate() {
            let Some(name) = name.as_ref().filter(|n| !n.is_empty()) else {
                continue;
            };
            let twin = shared.get(name.as_str()).map(|of| {
                let k = nth.entry(name).or_default();
                *k += 1;
                (*k, *of)
            });
            let symbol = names
                .symbols
                .as_ref()
                .and_then(|s| s.get(i).cloned().flatten())
                .filter(|s| !s.is_empty() && s != name);
            genes.push(Gene {
                folded: [
                    name.to_lowercase(),
                    symbol.as_deref().unwrap_or_default().to_lowercase(),
                ],
                name: name.clone(),
                symbol,
                twin,
            });
        }
        Genes { matrix, genes }
    }

    pub fn len(&self) -> usize {
        self.genes.len()
    }

    pub fn get(&self, i: usize) -> Option<&Gene> {
        self.genes.get(i)
    }

    /// The gene a colouring names, when it is one of these.
    pub fn of(&self, colouring: &Colouring) -> Option<&Gene> {
        let Colouring::Gene { name, nth, matrix } = colouring else {
            return None;
        };
        if *matrix != self.matrix {
            return None;
        }
        self.genes
            .iter()
            .find(|g| g.name == *name && g.twin.map(|(k, _)| k) == *nth)
    }

    /// The genes whose name or symbol has `query` in it, in any case: a
    /// whole name first, then the names that begin with it, the shortest
    /// first; at most `most`, and how many more there are.
    pub fn find(&self, query: &str, most: usize) -> Found {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return Found::default();
        }
        let mut found: Vec<(u8, usize, &str, usize)> = self
            .genes
            .iter()
            .enumerate()
            .filter_map(|(i, g)| Some((g.rank(&needle)?, g.said().len(), g.said(), i)))
            .collect();
        found.sort_unstable();
        Found {
            more: found.len().saturating_sub(most),
            genes: found.into_iter().take(most).map(|f| f.3).collect(),
        }
    }

    /// The gene that `query` names outright, when only one is called so.
    pub fn named(&self, query: &str) -> Option<&Gene> {
        let found = self.find(query, 2);
        let whole = |i: usize| self.genes[i].rank(&query.trim().to_lowercase()) == Some(0);
        match found.genes[..] {
            [one] if whole(one) => Some(&self.genes[one]),
            [one, two] if whole(one) && !whole(two) => Some(&self.genes[one]),
            _ => None,
        }
    }
}

/// Where a matrix is in its object, as people write it: "raw", "X", a
/// layer's name, "RNA · data", "logcounts".
pub fn matrix_said(matrix: &CellMapMatrix) -> String {
    match matrix {
        CellMapMatrix::Raw => "raw".into(),
        CellMapMatrix::X => "X".into(),
        CellMapMatrix::Layer { name } | CellMapMatrix::Assay { name } => name.clone(),
        CellMapMatrix::SeuratLayer { assay, layer } => format!("{assay} · {layer}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn genes(names: &[&str]) -> Genes {
        Genes::new(
            CellMapMatrix::X,
            CellMapGeneNames {
                names: names.iter().map(|n| Some(n.to_string())).collect(),
                symbols: None,
            },
        )
    }

    fn said(genes: &Genes, query: &str) -> Vec<String> {
        genes
            .find(query, 5)
            .genes
            .iter()
            .map(|i| genes.get(*i).unwrap().said().to_string())
            .collect()
    }

    #[test]
    fn a_gene_is_found_by_its_name_in_any_case() {
        let genes = genes(&[
            "CD3EAP",
            "CD3E",
            "CD3D",
            "LINC-CD3E",
            "MS4A1",
            "HLA-DRA",
            "CD300E",
        ]);
        assert_eq!(said(&genes, "cd3e"), ["CD3E", "CD3EAP", "LINC-CD3E"]);
        assert_eq!(
            said(&genes, " CD3 "),
            ["CD3D", "CD3E", "CD300E", "CD3EAP", "LINC-CD3E"]
        );
        assert_eq!(said(&genes, "dra"), ["HLA-DRA"]);
        assert!(said(&genes, "GAPDH").is_empty() && said(&genes, "").is_empty());
        assert_eq!(genes.named("cd3e").unwrap().name, "CD3E");
        assert_eq!(genes.named("CD3"), None, "several begin with it");
        assert_eq!(genes.named("ms4a"), None, "not its whole name");
        let few = genes.find("CD3", 2);
        assert_eq!((few.genes.len(), few.more), (2, 3));
    }

    #[test]
    fn genes_that_share_a_name_are_told_apart() {
        let genes = genes(&["TBCE", "MATR3", "TBCE", "CD3E"]);
        let both: Vec<_> = genes
            .find("TBCE", 5)
            .genes
            .iter()
            .map(|i| genes.get(*i).unwrap())
            .map(|g| (g.beside(), g.colouring(&genes.matrix)))
            .collect();
        assert_eq!(both[0].0.as_deref(), Some("1 of 2"));
        assert_eq!(both[1].0.as_deref(), Some("2 of 2"));
        assert_ne!(both[0].1, both[1].1);
        assert_eq!(genes.of(&both[1].1).unwrap().twin, Some((2, 2)));
        assert_eq!(genes.named("TBCE"), None, "neither is picked for you");
        assert_eq!(genes.get(3).unwrap().beside(), None);
    }

    #[test]
    fn a_symbol_finds_the_gene_behind_an_ensembl_id() {
        let genes = Genes::new(
            CellMapMatrix::X,
            CellMapGeneNames {
                names: ["ENSG00000198851", "ENSG00000284770", "ENSG00000284771"]
                    .map(|n| Some(n.to_string()))
                    .to_vec(),
                symbols: Some(vec![Some("CD3E".into()), Some("TBCE".into()), None]),
            },
        );
        let cd3e = genes.named("cd3e").unwrap();
        assert_eq!(
            (cd3e.said(), cd3e.name.as_str()),
            ("CD3E", "ENSG00000198851")
        );
        assert_eq!(cd3e.beside().as_deref(), Some("ENSG00000198851"));
        assert_eq!(genes.named("ENSG00000198851"), Some(cd3e));
        assert_eq!(genes.get(2).unwrap().said(), "ENSG00000284771");
        assert!(matches!(
            cd3e.colouring(&genes.matrix),
            Colouring::Gene { name, nth: None, .. } if name == "ENSG00000198851"
        ));
    }

    proptest! {
        /// What a few letters find is what looking at every name finds;
        /// whole names come first, and every gene can be asked for by a
        /// name and a place that no other gene has.
        #[test]
        fn finding_agrees_with_looking_at_every_gene(
            names in prop::collection::vec(prop::option::weighted(0.95, "[A-Ca-c1-2-]{0,4}"), 0..40),
            query in "[A-Ca-c1-2-]{0,3}",
            most in 0usize..50,
        ) {
            let list = Genes::new(
                CellMapMatrix::Raw,
                CellMapGeneNames { names: names.clone(), symbols: None },
            );
            let named: Vec<&String> = names.iter().flatten().filter(|n| !n.is_empty()).collect();
            prop_assert_eq!(list.len(), named.len());
            let found = list.find(&query, most);
            let needle = query.to_lowercase();
            let has = |n: &str| !needle.is_empty() && n.to_lowercase().contains(&needle);
            prop_assert_eq!(found.genes.len() + found.more, named.iter().filter(|n| has(n)).count());
            prop_assert!(found.genes.len() <= most);
            let whole: Vec<bool> = found
                .genes
                .iter()
                .map(|i| list.get(*i).unwrap().name.to_lowercase() == needle)
                .collect();
            prop_assert!(whole.windows(2).all(|w| w[0] >= w[1]));
            let mut all: Vec<_> = (0..list.len())
                .map(|i| format!("{:?}", list.get(i).unwrap().colouring(&list.matrix)))
                .collect();
            all.sort();
            all.dedup();
            prop_assert_eq!(all.len(), list.len());
        }
    }
}
