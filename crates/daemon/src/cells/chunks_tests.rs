use proptest::prelude::*;

use super::*;
use crate::line_ends::kept;
use crate::qmd::parse_chunks;
use crate::ties::code_of;

const DOC: &str = "---\ntitle: QC\n---\n\n# Counts\n\n```{r}\nx <- 1\n```\n\nText on\ntwo lines.\n\n```{r}\n#| label: genes\nhead(genes)\n```\n\n```{r}\nx <- 1\n```\n\n```r\n# only shown\n```\n\n```{python}\n```\n";

fn named<'a>(id: &'a str, code: Option<&'a str>, line: Option<usize>) -> Named<'a> {
    Named {
        id,
        code,
        line,
        asks: "old_code",
    }
}

fn refused<T: std::fmt::Debug>(result: Result<T>) -> String {
    format!("{:#}", result.unwrap_err())
}

#[test]
fn a_chunk_is_found_by_its_id_and_the_code_read() {
    let chunks = parse_chunks(DOC);
    let find = |id, code, line| find(&chunks, &named(id, code, line), "qc.qmd");
    assert_eq!(
        find("genes", Some("#| label: genes\nhead(genes)\n"), None).unwrap(),
        1
    );
    // The fences copied with it, and spaces at a line's end, are no matter.
    let copied = "```{r}\n#| label: genes  \nhead(genes)\n```";
    assert_eq!(find("genes", Some(copied), None).unwrap(), 1);
    assert_eq!(find("chunk-4", Some(""), None).unwrap(), 3);

    let said = refused(find("genes", None, None));
    assert!(said.contains("Nothing was changed"), "{said}");
    assert!(
        said.contains("genes (line 14) holds now:\n```r\n#| label: genes\nhead(genes)\n```"),
        "{said}"
    );
    let said = refused(find("genes", Some("head(old)"), None));
    assert!(
        said.contains("does not hold the code you read any more"),
        "{said}"
    );
    assert!(said.contains("head(genes)"), "{said}");
    // Its number is another chunk's now.
    let said = refused(find("chunk-1", Some("#| label: genes\nhead(genes)"), None));
    assert!(
        said.contains("is genes (line 14) now, not chunk-1"),
        "{said}"
    );
    let said = refused(find("chunk-9", Some("gone()"), None));
    assert!(said.contains("qc.qmd has no chunk chunk-9"), "{said}");
    assert!(
        said.contains("chunk-1 (line 7), genes (line 14), chunk-3 (line 19), chunk-4 (line 27)"),
        "{said}"
    );
}

#[test]
fn one_of_two_chunks_with_the_same_code_needs_its_line() {
    let chunks = parse_chunks(DOC);
    let find = |line| find(&chunks, &named("chunk-3", Some("x <- 1"), line), "qc.qmd");
    let said = refused(find(None));
    assert!(
        said.contains("chunk-1 (line 7), chunk-3 (line 19)"),
        "{said}"
    );
    assert!(refused(find(Some(7))).contains("Nothing was changed"));
    assert_eq!(find(Some(19)).unwrap(), 2);
    // A label is a name of its own.
    let twice = DOC.replace("x <- 1", "#| label: genes\nhead(genes)");
    let twice = twice.replacen("label: genes", "label: first", 1);
    let chunks = parse_chunks(&twice);
    assert_eq!(chunks[2].cell_id, "quarto-id-2-genes");
    let place = |id| find_place(&chunks, &named(id, None, None), "qc.qmd");
    assert_eq!(place("first").unwrap(), 0);
    assert!(refused(place("genes")).contains("Nothing was changed"));
}

#[test]
fn a_change_of_code_is_one_place_of_the_text() {
    let chunks = parse_chunks(DOC);
    let change = set_code(DOC, &chunks, 1, "#| label: genes\nhead(genes, 20)\n").unwrap();
    assert_eq!(change.text, ", 20");
    assert_eq!(
        change.apply(DOC),
        DOC.replace("head(genes)", "head(genes, 20)")
    );
    // An empty chunk gets a line, and gives it back.
    let filled = set_code(DOC, &chunks, 3, "import scanpy")
        .unwrap()
        .apply(DOC);
    assert_eq!(
        filled,
        DOC.replace("{python}\n", "{python}\nimport scanpy\n")
    );
    let emptied = set_inside(&filled, &parse_chunks(&filled), 3, "").unwrap();
    assert_eq!(emptied.apply(&filled), DOC);
    // The empty lines after the code stay, and one never closed is no more so.
    let open = "```{r}\nx\n\n```\n\n```{r}";
    let change = set_code(open, &parse_chunks(open), 0, "y").unwrap();
    assert_eq!(change.apply(open), open.replace('x', "y"));
    let change = set_code(open, &parse_chunks(open), 1, "z").unwrap();
    assert_eq!(change.apply(open), format!("{open}\nz"));
}

#[test]
fn code_with_a_fence_in_it_is_refused() {
    let chunks = parse_chunks(DOC);
    for code in [
        "a\n```\nb",
        "```\n\n```{r}\nx",
        "```",
        "cat('x')\n```\n\n# Heading",
    ] {
        assert!(refused(set_code(DOC, &chunks, 1, code)).contains("```"));
        assert!(refused(add(DOC, &chunks, Place::Last, "r", code)).contains("```"));
    }
}

#[test]
fn a_new_chunk_goes_under_another_an_empty_line_around_it() {
    let chunks = parse_chunks(DOC);
    let (change, i) = add(DOC, &chunks, Place::Under(0), "r", "y <- 2\n").unwrap();
    let text = change.apply(DOC);
    assert_eq!(i, 1);
    assert_eq!(
        text,
        DOC.replacen("x <- 1\n```\n", "x <- 1\n```\n\n```{r}\ny <- 2\n```\n", 1)
    );
    let back = take_out(&text, &parse_chunks(&text), 1, "\n\n", "").unwrap();
    assert_eq!(back.apply(&text), DOC);
    // With text on the next line, that gets one too.
    let close = "```{r}\nx\n```\nText.\n";
    let (change, _) = add(close, &parse_chunks(close), Place::Last, "r", "y").unwrap();
    assert_eq!(
        change.apply(close),
        "```{r}\nx\n```\n\n```{r}\ny\n```\n\nText.\n"
    );
    // In a document without chunks, at its end.
    for (text, then) in [
        ("", "```{r}\ny\n```\n"),
        ("Text.\n", "Text.\n\n```{r}\ny\n```\n"),
        ("Text.", "Text.\n\n```{r}\ny\n```\n"),
    ] {
        let (change, i) = add(text, &[], Place::Last, "r", "y").unwrap();
        assert_eq!((change.apply(text).as_str(), i), (then, 0));
    }
    let open = "```{r}\nx";
    assert!(
        refused(add(open, &parse_chunks(open), Place::Last, "r", "y")).contains("never closed")
    );
}

#[test]
fn the_caret_says_where_but_never_the_middle_of_something() {
    let chunks = parse_chunks(DOC);
    let at = |line| place_at(DOC, &chunks, line).unwrap();
    // Not put anywhere yet, or in the YAML header.
    assert_eq!(
        (at(0), at(1), at(2)),
        (Place::Last, Place::Last, Place::Last)
    );
    // Under the heading, also from the empty line after it.
    assert_eq!((at(4), at(5)), (Place::Below(4), Place::Below(4)));
    // A chunk's fences are its own, and so is the empty line under it.
    for line in 6..=9 {
        assert_eq!(at(line), Place::Under(0), "{line}");
    }
    // The end of the paragraph.
    assert_eq!(
        (at(10), at(11), at(12)),
        (Place::Below(11), Place::Below(11), Place::Below(11))
    );
    // After a block only shown.
    assert_eq!((at(23), at(25)), (Place::Below(24), Place::Below(24)));
    assert!(place_at("Text.\n\n```r\nx", &[], 3).is_err());
}

#[test]
fn a_chunk_taken_out_leaves_one_empty_line() {
    let chunks = parse_chunks(DOC);
    let left = remove(DOC, &chunks, 0).unwrap().apply(DOC);
    assert_eq!(left, DOC.replacen("```{r}\nx <- 1\n```\n\n", "", 1));
    let left = remove(DOC, &chunks, 3).unwrap().apply(DOC);
    assert_eq!(left, DOC.replace("\n```{python}\n```\n", ""));
}

/// A part of a document: text, a block only shown, or a chunk.
fn part() -> impl Strategy<Value = String> {
    let code = prop::sample::select(vec![
        "",
        "\n",
        "x <- 1\n",
        "x <- 1\n",
        "head(TP53)\n",
        "head(TP53)\n\n",
        "y = '''\n~~~\n'''\n",
        "é <- '基因'\n",
    ]);
    let label = prop::sample::select(vec!["", "", "", " a", " b", " chunk-2"]);
    let language = prop::sample::select(vec!["r", "python"]);
    prop_oneof![
        prop::sample::select(vec![
            "Text.\n",
            "\n",
            "\n\n",
            "# TP53\n",
            "a\nb\n",
            "```r\n# x\n```\n"
        ])
        .prop_map(str::to_owned),
        (language, label, code)
            .prop_map(|(language, label, code)| format!("```{{{language}{label}}}\n{code}```\n")),
    ]
}

/// A document: maybe a YAML header, maybe a chunk never closed at its end.
fn document() -> impl Strategy<Value = String> {
    let end = prop::sample::select(vec![
        "",
        "",
        "",
        "```{r}\nz",
        "```{r}\nz\n",
        "```{r}",
        "Text.",
    ]);
    (any::<bool>(), prop::collection::vec(part(), 0..7), end).prop_map(|(yaml, parts, end)| {
        let header = if yaml { "---\ntitle: TP53\n---\n" } else { "" };
        format!("{header}{}{end}", parts.concat())
    })
}

fn new_code() -> impl Strategy<Value = String> {
    let line = prop::sample::select(vec![
        "x <- 1",
        "",
        "head(MYC)",
        "```",
        "```{r}",
        "~~~",
        "é",
        "  y",
    ]);
    prop::collection::vec(line, 0..4).prop_map(|lines| lines.join("\n"))
}

type Tied<'a> = Vec<(&'a str, &'a str, bool)>;

fn told_of(chunks: &[Chunk]) -> Tied<'_> {
    let all = chunks.iter();
    all.map(|c| (&*c.code, &*c.language, c.closed)).collect()
}

/// A document, and what a person did to its chunks since it was read: each
/// chunk of the new text with the place it had, if it was there.
fn edited() -> impl Strategy<Value = (Vec<String>, Vec<(Option<usize>, String)>)> {
    let code = prop::sample::select(vec!["x\n", "x\n", "y\n", "z <- 2\n", ""]);
    let chunks = prop::collection::vec(code.clone().prop_map(str::to_owned), 1..6);
    let edits = prop::collection::vec((0..4, any::<prop::sample::Index>(), code), 0..5);
    (chunks, edits).prop_map(|(before, edits)| {
        let mut now: Vec<_> = before.iter().cloned().enumerate().collect::<Vec<_>>();
        let mut now: Vec<(Option<usize>, String)> =
            now.drain(..).map(|(i, code)| (Some(i), code)).collect();
        for (kind, at, code) in edits {
            match kind {
                0 => now.insert(at.index(now.len() + 1), (None, code.to_owned())),
                _ if now.is_empty() => {}
                1 => drop(now.remove(at.index(now.len()))),
                2 => {
                    let at = at.index(now.len());
                    now[at].1 = code.to_owned();
                }
                _ => {
                    let (len, at) = (now.len(), at.index(now.len()));
                    now.swap(at, (at + 1) % len);
                }
            }
        }
        (before, now)
    })
}

fn page<'a>(codes: impl Iterator<Item = &'a String>) -> String {
    codes
        .map(|code| format!("```{{r}}\n{code}```\n\n"))
        .collect()
}

proptest! {
    /// Whatever a person did to the page since the agent read it, a chunk
    /// named is that chunk with the code read, or one that can't be told
    /// from it: it has its id, its code and, where another has that code
    /// too, its line.
    #[test]
    fn a_named_chunk_is_never_another(
        (before, now) in edited(),
        which in any::<prop::sample::Index>(),
        line in any::<bool>(),
    ) {
        let read = parse_chunks(&page(before.iter()));
        let text = page(now.iter().map(|(_, code)| code));
        let chunks = parse_chunks(&text);
        let asked = which.index(read.len());
        let code = code_of(&read[asked]);
        let line = line.then_some(read[asked].open_line);
        let named = named(&read[asked].cell_id, Some(&code), line);
        let found = find(&chunks, &named, "qc.qmd");
        let holds = |i: usize| code_of(&chunks[i]) == code;
        let twins = (0..chunks.len()).filter(|i| holds(*i)).count();
        if let Ok(i) = found {
            prop_assert_eq!(i, asked);
            prop_assert!(holds(i));
            prop_assert!(twins == 1 || line == Some(chunks[i].open_line));
        }
        // And one that nobody touched is found.
        let untouched = before.len() == now.len()
            && now.iter().enumerate().all(|(i, (was, code))| *was == Some(i) && *code == before[i]);
        if untouched && (line.is_some() || twins == 1) {
            prop_assert!(find(&chunks, &named, "qc.qmd").is_ok());
        }
    }

    /// New code changes its chunk and nothing else, or is refused; put
    /// back, the text is the very same, with its own line ends too.
    #[test]
    fn new_code_changes_only_its_chunk(
        text in document(),
        which in any::<prop::sample::Index>(),
        code in new_code(),
        windows in any::<bool>(),
    ) {
        let chunks = parse_chunks(&text);
        if chunks.is_empty() {
            return Ok(());
        }
        let i = which.index(chunks.len());
        let Ok(change) = set_code(&text, &chunks, i, &code) else {
            prop_assert!(code.contains("```"));
            return Ok(());
        };
        let now = change.apply(&text);
        let after = parse_chunks(&now);
        let mut expected = told_of(&chunks);
        prop_assert_eq!(after.len(), chunks.len());
        prop_assert_eq!(code_of(&after[i]), read_as(&code));
        expected[i].0 = &after[i].code;
        prop_assert_eq!(told_of(&after), expected);
        let old = &text[inside(&text, &chunks[i])];
        let back = set_inside(&now, &after, i, old).unwrap();
        prop_assert_eq!(&back.apply(&now), &text);
        if windows && text.contains('\n') {
            let file = text.replace('\n', "\r\n");
            let written = kept(&file, &now, None);
            prop_assert_eq!(shown(&written), now.as_str());
            prop_assert_eq!(written, now.replace('\n', "\r\n"));
        }
    }

    /// A chunk added leaves the others and the text as they were, and
    /// taken out again the text is the very same.
    #[test]
    fn an_added_chunk_comes_out_without_a_trace(
        text in document(),
        line in any::<prop::sample::Index>(),
        at_caret in any::<bool>(),
        code in new_code(),
    ) {
        let chunks = parse_chunks(&text);
        let place = match at_caret {
            true => place_at(&text, &chunks, line.index(text.matches('\n').count() + 1)),
            false => Ok(Place::Last),
        };
        let open = qmd::fenced_blocks(&text).iter().any(|block| !block.closed);
        let Ok(place) = place else {
            prop_assert!(open);
            return Ok(());
        };
        let Ok((change, i)) = add(&text, &chunks, place, "r", &code) else {
            prop_assert!(open || code.contains("```"));
            return Ok(());
        };
        prop_assert!(change.at.is_empty());
        let now = change.apply(&text);
        let after = parse_chunks(&now);
        prop_assert_eq!(code_of(&after[i]), read_as(&code));
        let mut others = told_of(&after);
        others.remove(i);
        prop_assert_eq!(others, told_of(&chunks));
        let fence = change.text.find("```").unwrap();
        let end = after[i].to - change.at.start;
        let (lead, tail) = (&change.text[..fence], &change.text[end..]);
        let back = take_out(&now, &after, i, lead, tail).unwrap();
        prop_assert_eq!(back.apply(&now), text);
    }

    /// Any chunk taken out leaves the others.
    #[test]
    fn a_chunk_taken_out_leaves_the_others(
        text in document(),
        which in any::<prop::sample::Index>(),
    ) {
        let chunks = parse_chunks(&text);
        if chunks.is_empty() {
            return Ok(());
        }
        let i = which.index(chunks.len());
        let change = remove(&text, &chunks, i).unwrap();
        let left = change.apply(&text);
        let after = parse_chunks(&left);
        let mut others = told_of(&chunks);
        others.remove(i);
        prop_assert_eq!(told_of(&after), others);
        // Put back, the text is the very same.
        let gone = Removed::new(&text, &chunks, i, &change);
        let back = gone.put_back(&left, &after, i).unwrap();
        prop_assert_eq!(back.apply(&left), text);
    }

    /// A chunk taken out goes back among whatever stands there since, and
    /// changes none of it.
    #[test]
    fn a_chunk_goes_back_after_other_edits(
        text in document(),
        now in document(),
        which in any::<prop::sample::Index>(),
        at in any::<prop::sample::Index>(),
    ) {
        let chunks = parse_chunks(&text);
        if chunks.is_empty() {
            return Ok(());
        }
        let i = which.index(chunks.len());
        let change = remove(&text, &chunks, i).unwrap();
        let gone = Removed::new(&text, &chunks, i, &change);
        let here = parse_chunks(&now);
        let at = at.index(here.len() + 1);
        let Ok(back) = gone.put_back(&now, &here, at) else {
            let open = |text: &str| qmd::fenced_blocks(text).iter().any(|block| !block.closed);
            prop_assert!(open(&now) || open(&text));
            return Ok(());
        };
        prop_assert!(back.at.is_empty());
        let after = parse_chunks(&back.apply(&now));
        // One never closed can end with a line break more or less.
        let ran = |chunk: &Chunk| (code_of(chunk), chunk.language.clone(), chunk.closed);
        prop_assert_eq!(ran(&after[at]), ran(&chunks[i]));
        let mut others = told_of(&after);
        others.remove(at);
        prop_assert_eq!(others, told_of(&here));
    }
}
