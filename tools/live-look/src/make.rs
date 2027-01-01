//! Writes the look again so that its numbers can change while Sandhill runs:
//! a number in a function asks for its value each time (`live_look::value`),
//! and a named value (`const GAP_8`) is a place in memory that is set again.

use std::ops::Range;

use crate::numbers::{File, Number, Wrong};

/// The look's files, `look.rs` first, each with its name under `app/src`.
pub struct Look {
    pub files: Vec<(String, File)>,
}

impl Look {
    /// Reads `look.rs` and the files it takes in. `text_of` gives a file's
    /// text by its name.
    pub fn read(text_of: &dyn Fn(&str) -> String) -> Result<Look, (String, Wrong)> {
        let mut files = Vec::new();
        let mut next = vec!["look.rs".to_string()];
        while let Some(name) = next.pop() {
            let file = File::read(&text_of(&name)).map_err(|wrong| (name.clone(), wrong))?;
            let folder = name.trim_end_matches(".rs");
            next.extend(file.mods.iter().rev().map(|m| format!("{folder}/{m}.rs")));
            files.push((name, file));
        }
        Ok(Look { files })
    }

    /// The numbers of `edited` that differ, each by its place among all of
    /// the look's numbers, and what is wrong, by file.
    pub fn changed(&self, edited: &Look) -> Result<Vec<(usize, f64)>, (String, Wrong)> {
        let mut all = Vec::new();
        let mut first = 0;
        for (at, (name, file)) in self.files.iter().enumerate() {
            let Some((_, other)) = edited.files.get(at).filter(|(other, _)| other == name) else {
                let why = "a file was added or taken out: build again to see it".into();
                return Err((name.clone(), Wrong { line: 1, why }));
            };
            let changed = file.changed(other).map_err(|wrong| (name.clone(), wrong))?;
            all.extend(changed.into_iter().map(|(at, value)| (first + at, value)));
            first += file.numbers.len();
        }
        Ok(all)
    }

    /// How many numbers can change, and how many stay as built.
    pub fn count(&self) -> (usize, usize) {
        let all = || self.files.iter().flat_map(|(_, f)| &f.numbers);
        let live = all().filter(|n| n.live).count();
        (live, all().count() - live)
    }

    /// The files as the live build compiles them, by their names beside
    /// `mod.rs`. `stamp` says which look they were made from.
    pub fn made(&self, text_of: &dyn Fn(&str) -> String, stamp: &str) -> Vec<(String, String)> {
        let mut first = 0;
        let mut made = Vec::new();
        for (name, file) in &self.files {
            let mut text = live_text(&text_of(name), file, first);
            first += file.numbers.len();
            let name = match name.strip_prefix("look/") {
                Some(name) => name.to_string(),
                None => "mod.rs".into(),
            };
            made.push((name, std::mem::take(&mut text)));
        }
        let names: Vec<_> = self.files.iter().map(|(name, _)| name).collect();
        made[0].1 += &format!(
            "\npub(crate) const LIVE_LOOK_NUMBERS: usize = {first};\n\
             pub(crate) const LIVE_LOOK_FILES: &[&str] = &{names:?};\n\
             pub(crate) const LIVE_LOOK_STAMP: &str = {stamp:?};\n"
        );
        made
    }
}

/// `text` from `range`, its live numbers asked for.
fn asking(text: &str, range: Range<usize>, numbers: &[Number], first: usize) -> String {
    let mut out = String::new();
    let mut from = range.start;
    for (at, number) in numbers.iter().enumerate() {
        if number.live && range.contains(&number.at.start) {
            out += &text[from..number.at.start];
            out += &format!("crate::live_look::value({}, {})", first + at, number.text);
            from = number.at.end;
        }
    }
    out + &text[from..range.end]
}

fn live_text(text: &str, file: &File, first: usize) -> String {
    let mut out = String::new();
    let mut from = 0;
    let mut sets = String::new();
    for named in &file.named {
        out += &asking(text, from..named.start, &file.numbers, first);
        // A section of its own that can be written to: a plain `static`
        // would be in the program's read-only part.
        out += "#[unsafe(link_section = \"__DATA,__live_look\")] ";
        out += &text[named.start..named.word.start];
        out += "static";
        // Its first value, as built.
        out += &text[named.word.end..named.value.end];
        from = named.value.end;
        let value = asking(text, named.value.clone(), &file.numbers, first);
        sets += &format!(
            "    crate::live_look::set(&raw const {}, {value});\n",
            named.name
        );
    }
    out += &asking(text, from..text.len(), &file.numbers, first);
    for name in &file.mods {
        sets += &format!("    {name}::live_look_set();\n");
    }
    out + &format!(
        "\n/// Sets the named values again, in their order.\n\
         pub(super) fn live_look_set() {{\n{sets}}}\n"
    )
}
