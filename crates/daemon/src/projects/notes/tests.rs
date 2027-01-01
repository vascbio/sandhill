//! The notes file and its record (`docs/design/rho-ideas-plan.md`,
//! Q1436–Q1440), on real files in temporary folders. Every example is from
//! GEO's GSE52778, airway smooth muscle cells from four human donors
//! treated with dexamethasone.

use std::path::Path;

use proptest::prelude::*;

use super::*;

fn dex() -> NotesSection {
    NotesSection {
        title: "Dexamethasone against untreated".into(),
        found: vec![
            "1,163 genes changed (adjusted p below 0.05) with ~ cell_line + dex, in results/deseq2_dex.csv"
                .into(),
            "PC1 splits treated from untreated; PC2 the four donors".into(),
        ],
        decided: vec!["Compare within each donor's cells (~ cell_line + dex)".into()],
        files: vec!["analysis.qmd".into(), "results/deseq2_dex.csv".into()],
        still_open: vec![
            "Check pathways for the genes that go up".into(),
            "Is donor N61311 an outlier on PC2?".into(),
        ],
    }
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("analysis.qmd"),
        "# Dexamethasone against untreated\n",
    )
    .unwrap();
    std::fs::create_dir(dir.path().join("results")).unwrap();
    std::fs::write(
        dir.path().join("results/deseq2_dex.csv"),
        "gene,log2FoldChange,padj\nFKBP5,4.1,1e-80\n",
    )
    .unwrap();
    dir
}

fn root(dir: &tempfile::TempDir) -> PathBuf {
    PathBuf::from(
        crate::projects::normalize(dir.path().canonicalize().unwrap().to_str().unwrap()).unwrap(),
    )
}

#[test]
fn a_section_is_written_in_sandhills_words_and_read_back() {
    let section = dex().tidy();
    let text = render(
        &section,
        "Codex · 2026-12-17 · from “Compare dex and untreated”",
    );
    assert!(text.starts_with("## Dexamethasone against untreated\n\nCodex · 2026-12-17"));
    assert!(text.contains("\n**Found**\n\n- 1,163 genes changed"));
    assert!(text.contains("\n**Files**\n\n- `analysis.qmd`\n- `results/deseq2_dex.csv`\n"));
    assert!(text.contains("\n**Still open**\n\n- Check pathways"));
    let (head, sections) = split(&text);
    assert_eq!(head, "");
    assert_eq!(sections.len(), 1);
    assert_eq!(parse(&sections[0].0, sections[0].1), section);
}

#[test]
fn hand_written_parts_are_read_however_they_are_marked() {
    let text = "# Project notes\n\n## Batch\n\nMy own words.\n\n### Still open:\n\n\
                1. Ask the facility about lane 2\n   and its index hopping\n* Rerun\n\n\
                ```r\n- not an item\n## not a section\n```\n\n**Found:**\n- DUSP1 up\n";
    let (head, sections) = split(text);
    assert_eq!(head, "# Project notes\n\n");
    assert_eq!(sections.len(), 1, "a heading in a code fence is no section");
    let section = parse(&sections[0].0, sections[0].1);
    assert_eq!(section.title, "Batch");
    assert_eq!(
        section.still_open,
        [
            "Ask the facility about lane 2 and its index hopping",
            "Rerun"
        ]
    );
    assert_eq!(section.found, ["DUSP1 up"]);
}

#[test]
fn the_drawings_own_style_is_read_too() {
    // As `docs/design/ui/rho-ideas/a-file` drew it: each part's name in
    // bold at the start of its line.
    let text = "## The samples\n\nClaude Code · 2026-12-16 · from “Read the samples”\n\n\
                - **Found:** GEO's GSE52778 has 16 samples from four airway cell lines\n\
                - **Decided**: the eight samples given albuterol are left out\n\
                - __Files:__ samples.csv, `analysis.qmd`\n\
                **Still open:** draw the volcano plot\n  with the top 20 genes named\n\
                - **Found:**\n  - DUSP1 up\n  - FKBP5 up\n";
    let section = parse("The samples", text);
    assert_eq!(
        section.found,
        [
            "GEO's GSE52778 has 16 samples from four airway cell lines",
            "DUSP1 up",
            "FKBP5 up"
        ]
    );
    assert_eq!(
        section.decided,
        ["the eight samples given albuterol are left out"]
    );
    assert_eq!(section.files, ["samples.csv", "analysis.qmd"]);
    assert_eq!(
        section.still_open,
        ["draw the volcano plot with the top 20 genes named"]
    );
    // Items that would read as a part's name are written so they don't.
    let tricky = NotesSection {
        title: "Words".into(),
        found: vec![
            "Found".into(),
            "still open:".into(),
            "**Decided:** x".into(),
        ],
        decided: vec!["__Files__: y".into(), "Files: z".into()],
        ..NotesSection::default()
    }
    .tidy();
    let written = render(&tricky, "");
    assert_eq!(parse("Words", &written), tricky, "{written}");
}

#[test]
fn a_section_with_the_same_title_takes_the_old_ones_place() {
    let text = "# Project notes\n\nMine, kept.\n\n## PCA\n\n**Found**\n\n- PC1 is dex\n\n\
                ## Dexamethasone against untreated\n\n**Found**\n\n- 988 genes\n\n\
                ## Pathways\n\nTyped by hand  \n";
    let section = dex().tidy();
    let new = render(&section, "");
    let written = upsert(text, &section.title, &new);
    let (head, sections) = split(&written);
    assert_eq!(head, "# Project notes\n\nMine, kept.\n\n");
    let titles: Vec<&str> = sections.iter().map(|(t, _)| t.as_str()).collect();
    assert_eq!(
        titles,
        ["PCA", "Dexamethasone against untreated", "Pathways"]
    );
    assert_eq!(sections[0].1, "## PCA\n\n**Found**\n\n- PC1 is dex\n\n");
    assert_eq!(sections[1].1, format!("{new}\n"));
    assert_eq!(sections[2].1, "## Pathways\n\nTyped by hand  \n");
    // A new title goes after the last, a blank line before it.
    let other = NotesSection {
        title: "Donors".into(),
        found: vec!["Four donors".into()],
        ..NotesSection::default()
    };
    let more = upsert(&written, "Donors", &render(&other, ""));
    assert!(more.starts_with(&written));
    assert!(more.ends_with("Typed by hand  \n\n## Donors\n\n**Found**\n\n- Four donors\n"));
}

/// Proptest's first counterexample (2026-12-17), in the property's
/// expectation, not the code: words of the user's own and no section yet
/// gain the blank line before the first section, and nothing else.
#[test]
fn a_first_section_after_words_of_ones_own_follows_a_blank_line() {
    let new = NotesSection {
        title: "a".into(),
        found: vec!["b".into()],
        ..NotesSection::default()
    };
    let written = upsert("a\n", "a", &render(&new, ""));
    assert_eq!(written, "a\n\n## a\n\n**Found**\n\n- b\n");
    let (head, sections) = split(&written);
    assert_eq!(head, "a\n\n");
    assert_eq!(parse(&sections[0].0, sections[0].1), new);
}

#[test]
fn nothing_but_add_writes_in_the_project() {
    let dir = project();
    let root = root(&dir);
    let state = tempfile::tempdir().unwrap();
    assert!(!exist(&root));
    let summary = summary(&root, state.path()).unwrap();
    assert!(summary.titles.is_empty() && summary.open.is_empty());
    assert!(
        for_agent(&root, true)
            .unwrap()
            .starts_with("This project has no notes yet.")
    );
    assert!(
        suggestion(&root, &dex())
            .unwrap()
            .contains("Nothing is written unless")
    );
    dismiss(&root, state.path(), "chat-1/item-7").unwrap();
    assert!(
        !root.join(".sandhill").exists(),
        "reading, suggesting and dismissing leave no .sandhill/"
    );
    let summary = super::summary(&root, state.path()).unwrap();
    assert_eq!(
        summary.decided.get("chat-1/item-7"),
        Some(&NotesDecision::Dismissed)
    );
}

#[test]
fn add_writes_the_section_its_record_and_the_git_ignore() {
    let dir = project();
    let root = root(&dir);
    let state = tempfile::tempdir().unwrap();
    add(
        &root,
        "chat-1/item-7",
        &dex(),
        Some("Codex"),
        Some("Compare dex and untreated"),
    )
    .unwrap();
    let text = std::fs::read_to_string(file(&root)).unwrap();
    assert!(text.starts_with("# Project notes\n\n"));
    assert!(text.contains("## Dexamethasone against untreated\n\nCodex · "));
    assert!(text.contains(" · from “Compare dex and untreated”\n"));
    let ignored = std::fs::read_to_string(root.join(".sandhill/.gitignore")).unwrap();
    assert!(ignored.lines().any(|l| l == "notes.md"));
    assert!(ignored.lines().any(|l| l == "notes.json"));
    assert!(exist(&root));

    let summary = summary(&root, state.path()).unwrap();
    assert_eq!(summary.titles, ["Dexamethasone against untreated"]);
    assert_eq!(summary.latest.as_ref().unwrap().agent, "Codex");
    assert_eq!(
        summary.open,
        [
            "Check pathways for the genes that go up",
            "Is donor N61311 an outlier on PC2?"
        ]
    );
    assert!(summary.stale.is_empty());
    assert_eq!(
        summary.decided.get("chat-1/item-7"),
        Some(&NotesDecision::Added)
    );

    // The agent reads the notes as written.
    let read = for_agent(&root, true).unwrap();
    assert!(read.contains("1,163 genes changed") && !read.contains("May be out of date"));

    // Suggested again, the section would take the old one's place.
    assert!(
        suggestion(&root, &dex())
            .unwrap()
            .contains("takes the place of the section “Dexamethasone against untreated”")
    );
    let mut newer = dex();
    newer.still_open = vec!["Check pathways for the genes that go down".into()];
    add(&root, "chat-2/item-3", &newer, Some("Claude Code"), None).unwrap();
    let summary = super::summary(&root, state.path()).unwrap();
    assert_eq!(summary.titles.len(), 1);
    assert_eq!(summary.latest.unwrap().agent, "Claude Code");
    assert_eq!(summary.open, ["Check pathways for the genes that go down"]);
    assert_eq!(summary.decided.len(), 2);
}

#[test]
fn a_section_may_be_out_of_date_when_a_file_it_names_changes() {
    let dir = project();
    let root = root(&dir);
    let state = tempfile::tempdir().unwrap();
    let mut section = dex();
    // Outside the project and in .sandhill/: written, never fingerprinted.
    section.files.push("/etc/hosts".into());
    section.files.push(".sandhill/notes.md".into());
    add(&root, "chat-1/item-7", &section, Some("Codex"), None).unwrap();
    let kept = read_kept(&root);
    let paths: Vec<&str> = kept.sections[0]
        .files
        .iter()
        .map(|f| f.path.as_str())
        .collect();
    assert_eq!(paths, ["analysis.qmd", "results/deseq2_dex.csv"]);

    // The same words written again: unchanged.
    let qmd = root.join("analysis.qmd");
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&qmd, "# Dexamethasone against untreated\n").unwrap();
    assert!(summary(&root, state.path()).unwrap().stale.is_empty());

    // Other words of the same length: changed.
    std::fs::write(&qmd, "# Dexamethasone against untreatex\n").unwrap();
    let summary = super::summary(&root, state.path()).unwrap();
    assert_eq!(
        summary.stale,
        [NotesStale {
            title: "Dexamethasone against untreated".into(),
            files: vec!["analysis.qmd".into()],
        }]
    );
    assert!(for_agent(&root, true).unwrap().contains(
        "May be out of date: these sections name files that changed, or went, after they \
         were added."
    ));
    assert!(
        for_agent(&root, true)
            .unwrap()
            .contains("- “Dexamethasone against untreated”: analysis.qmd\n")
    );

    // A file that went is out of date too.
    std::fs::remove_file(root.join("results/deseq2_dex.csv")).unwrap();
    let stale = super::summary(&root, state.path()).unwrap().stale;
    assert_eq!(stale[0].files, ["analysis.qmd", "results/deseq2_dex.csv"]);
}

#[test]
fn a_section_needs_a_title_and_something_to_keep() {
    let dir = project();
    let root = root(&dir);
    let untitled = NotesSection {
        title: " ## ".into(),
        ..dex()
    };
    assert!(suggestion(&root, &untitled).is_err());
    let empty = NotesSection {
        title: "Files only".into(),
        files: vec!["analysis.qmd".into()],
        ..NotesSection::default()
    };
    assert!(suggestion(&root, &empty).is_err());
    assert!(add(&root, "chat-1/item-1", &empty, None, None).is_err());
    assert!(add(&root, " ", &dex(), None, None).is_err());
    assert!(!root.join(".sandhill").exists());
}

#[test]
fn hand_removed_sections_leave_the_record() {
    let dir = project();
    let root = root(&dir);
    add(&root, "a/1", &dex(), Some("Codex"), None).unwrap();
    std::fs::write(file(&root), "# Project notes\n\nCleared by hand.\n").unwrap();
    let other = NotesSection {
        title: "Donors".into(),
        found: vec!["Four donors, each treated and untreated".into()],
        ..NotesSection::default()
    };
    add(&root, "a/2", &other, Some("Codex"), None).unwrap();
    let kept = read_kept(&root);
    let titles: Vec<&str> = kept.sections.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles, ["Donors"]);
    let text = std::fs::read_to_string(file(&root)).unwrap();
    assert!(text.starts_with("# Project notes\n\nCleared by hand.\n\n## Donors\n"));
}

/// Text an agent might send: words, Markdown marks, line breaks and
/// characters beyond ASCII, or a part's name, alone or in bold at the
/// start.
fn words() -> impl Strategy<Value = String> {
    let any =
        proptest::string::string_regex("[a-zA-Z0-9 #>*+\\-_.)(`\\\\~\n\t“”é,:]{0,40}").unwrap();
    let named = (
        proptest::sample::select(vec!["Found", "decided", "Files", "Still open"]),
        proptest::sample::select(vec!["", ":", "**", "**:", ":**", "__", ":__"]),
        proptest::string::string_regex("[a-z :]{0,8}").unwrap(),
    )
        .prop_map(|(name, mark, rest)| match mark {
            "" | ":" => format!("{name}{mark}{rest}"),
            _ => format!("{}{name}{mark}{rest}", &mark[mark.len() - 2..]),
        });
    prop_oneof![3 => any, 1 => named]
}

fn sections() -> impl Strategy<Value = NotesSection> {
    let list = || proptest::collection::vec(words(), 0..4);
    (words(), list(), list(), list(), list()).prop_map(
        |(title, found, decided, files, still_open)| NotesSection {
            title,
            found,
            decided,
            files,
            still_open,
        },
    )
}

/// A line of the user's own, never a `## ` heading or a fence.
fn own_line() -> impl Strategy<Value = String> {
    proptest::string::string_regex("[a-zA-Z0-9 #*\\-.]{0,30}")
        .unwrap()
        .prop_filter("not a heading or a fence", |line| {
            heading(line.trim_start_matches(' ')).is_none() && !line.contains("```")
        })
}

proptest! {
    /// Whatever an agent sends, the section written reads back as tidied:
    /// no part of it can start a section of its own.
    #[test]
    fn a_tidied_section_reads_back_as_written(section in sections()) {
        let section = section.tidy();
        prop_assume!(!section.title.is_empty());
        let text = render(&section, "Codex · 2026-12-17");
        let (head, parsed) = split(&text);
        prop_assert_eq!(head, "");
        prop_assert_eq!(parsed.len(), 1);
        prop_assert_eq!(parse(&parsed[0].0, parsed[0].1), section);
    }

    /// Adding or replacing a section keeps every other byte of the notes.
    #[test]
    fn upsert_keeps_everything_else(
        head in proptest::collection::vec(own_line(), 0..4),
        bodies in proptest::collection::vec((words(), proptest::collection::vec(own_line(), 0..4)), 0..4),
        new in sections(),
        replace in any::<bool>(),
    ) {
        let mut text = head.iter().map(|l| format!("{l}\n")).collect::<String>();
        let mut titles = Vec::new();
        for (title, lines) in &bodies {
            let title = NotesSection { title: title.clone(), ..NotesSection::default() }.tidy().title;
            prop_assume!(!title.is_empty());
            text.push_str(&format!("## {title}\n"));
            for line in lines {
                text.push_str(line);
                text.push('\n');
            }
            titles.push(title);
        }
        let mut new = new.tidy();
        if replace && let Some(first) = titles.first() {
            new.title = first.clone();
        }
        prop_assume!(!new.title.is_empty());
        let section = render(&new, "");
        let written = upsert(&text, &new.title, &section);
        let (old_head, old) = split(&text);
        let (new_head, sections) = split(&written);
        if old.is_empty() && text.trim().is_empty() {
            prop_assert!(written.starts_with(PREAMBLE));
        } else if old.is_empty() {
            // Only the blank line before the new section is added.
            prop_assert!(new_head.starts_with(old_head));
            prop_assert!(new_head[old_head.len()..].chars().all(|c| c == '\n'));
        } else {
            prop_assert_eq!(new_head, old_head);
        }
        let at = old.iter().position(|(t, _)| *t == new.title);
        match at {
            Some(at) => {
                prop_assert_eq!(sections.len(), old.len());
                for (i, ((t, part), (nt, npart))) in old.iter().zip(&sections).enumerate() {
                    prop_assert_eq!(t, nt);
                    if i != at {
                        prop_assert_eq!(part, npart);
                    }
                }
                prop_assert_eq!(parse(&sections[at].0, sections[at].1), new);
            }
            None => {
                prop_assert_eq!(sections.len(), old.len() + 1);
                for ((t, part), (nt, npart)) in old.iter().zip(&sections) {
                    prop_assert_eq!(t, nt);
                    // The last old section may gain the blank line before the new one.
                    prop_assert!(npart.starts_with(part));
                    prop_assert!(npart[part.len()..].chars().all(|c| c == '\n'));
                }
                let last = sections.last().unwrap();
                prop_assert_eq!(parse(&last.0, last.1), new);
            }
        }
    }
}

#[test]
fn the_dismissed_record_belongs_to_its_project() {
    let one = project();
    let two = project();
    let state = tempfile::tempdir().unwrap();
    dismiss(&root(&one), state.path(), "chat/1").unwrap();
    assert!(
        summary(&root(&two), state.path())
            .unwrap()
            .decided
            .is_empty()
    );
    assert!(Path::new(&dismissed_file(state.path(), &root(&one))).is_file());
}
