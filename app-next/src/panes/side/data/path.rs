pub(super) fn variable_path(title: &str, language: &str) -> Option<Vec<String>> {
    let r = language.eq_ignore_ascii_case("r");
    let (root, mut rest) = name(title.trim(), r)?;
    let mut path = vec![root];
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            return Some(path);
        }
        let field = if r {
            rest.strip_prefix('$').or_else(|| rest.strip_prefix('@'))
        } else {
            rest.strip_prefix('.')
        };
        if let Some(field) = field {
            let (part, tail) = name(field.trim_start(), r)?;
            path.push(part);
            rest = tail;
            continue;
        }
        rest = rest.strip_prefix(if r { "[[" } else { "[" })?.trim_start();
        let (part, tail) = if rest.starts_with(['\'', '"']) {
            quoted(rest)?
        } else {
            let end = rest
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len());
            if end == 0 || !r {
                return None;
            }
            let index = &rest[..end];
            let part = format!("[[{index}]]");
            (part, &rest[end..])
        };
        rest = tail.trim_start().strip_prefix(if r { "]]" } else { "]" })?;
        path.push(part);
    }
}

fn name(text: &str, r: bool) -> Option<(String, &str)> {
    if r && text.starts_with('`') {
        return quoted(text);
    }
    let first = text.chars().next()?;
    if !(first.is_alphabetic() || first == '_' || r && first == '.') {
        return None;
    }
    let end = text
        .find(|c: char| !(c.is_alphanumeric() || c == '_' || r && c == '.'))
        .unwrap_or(text.len());
    Some((text[..end].to_string(), &text[end..]))
}

fn quoted(text: &str) -> Option<(String, &str)> {
    let quote = text.chars().next()?;
    let mut chars = text.char_indices().skip(1);
    let mut part = String::new();
    while let Some((ix, c)) = chars.next() {
        if c == quote {
            return Some((part, &text[ix + c.len_utf8()..]));
        }
        if c == '\\' {
            let (_, escaped) = chars.next()?;
            // Names with literal quotes/backslashes are unambiguous; do not
            // reinterpret language-specific escape sequences differently.
            if escaped != quote && escaped != '\\' {
                return None;
            }
            part.push(escaped);
        } else {
            part.push(c);
        }
    }
    None
}
