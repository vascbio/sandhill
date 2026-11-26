#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HelpRequest {
    /// The function or topic; empty to list a package's topics.
    pub topic: String,
    pub package: Option<String>,
    /// Search for it rather than open its page (R's `??`).
    pub search: bool,
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '.' || c == '_'
}

fn unquote(name: &str) -> &str {
    let b = name.as_bytes();
    if b.len() >= 2 && matches!(b[0], b'"' | b'\'' | b'`') && b[b.len() - 1] == b[0] {
        &name[1..name.len() - 1]
    } else {
        name
    }
}

fn is_r_name(name: &str) -> bool {
    let name = unquote(name);
    !name.is_empty()
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '.')
        && name.chars().all(is_name_char)
        || (name != unquote(name))
}

fn is_py_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_')
        && name.chars().all(is_name_char)
}

/// The name under the cursor, for F1: `stats::lm` is lm in stats (R);
/// Python names may be dotted, `np.mean`.
pub(crate) fn name_at(line: &str, column: usize, language: &str) -> Option<HelpRequest> {
    let python = language.to_ascii_lowercase().starts_with("python");
    let chars: Vec<char> = line.chars().collect();
    let part = |c: char| c.is_alphanumeric() || c == '_' || c == '.' || (!python && c == ':');
    let column = column.min(chars.len());
    let mut from = column;
    let mut to = column;
    while from > 0 && part(chars[from - 1]) {
        from -= 1;
    }
    while to < chars.len() && part(chars[to]) {
        to += 1;
    }
    let name: String = chars[from..to].iter().collect();
    let name = name.trim_matches(|c| c == '.' || c == ':');
    if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let ask = |topic: &str, package: Option<&str>| HelpRequest {
        topic: topic.to_string(),
        package: package.map(str::to_string),
        search: false,
    };
    if !python
        && let Some((package, topic)) = name.split_once(":::").or_else(|| name.split_once("::"))
        && package.starts_with(|c: char| c.is_ascii_alphabetic())
        && !topic.is_empty()
        && !topic.contains(':')
    {
        return Some(ask(topic, Some(package)));
    }
    (!name.contains(':')).then(|| ask(name, None))
}

/// Help asked for at the Console, which opens in the Help pane rather than
/// running: R's `?lm`, `?stats::lm`, `??pca`, `help(lm)`,
/// `help(package = "stats")`; Python's `?np.mean`, `np.mean?`, `help(np.mean)`.
pub(crate) fn console_help(code: &str, language: &str) -> Option<HelpRequest> {
    let text = code.trim();
    if text.is_empty() || text.contains('\n') {
        return None;
    }
    let ask = |topic: &str, package: Option<&str>, search| HelpRequest {
        topic: unquote(topic).to_string(),
        package: package.map(|p| unquote(p).to_string()),
        search,
    };
    if language.to_ascii_lowercase().starts_with("python") {
        let name = if let Some(rest) = text.strip_prefix('?') {
            rest.trim_start_matches('?').trim()
        } else if let Some(rest) = text.strip_suffix('?') {
            rest.trim_end_matches('?').trim()
        } else {
            let inner = text
                .strip_prefix("help(")
                .and_then(|t| t.strip_suffix(')'))?;
            unquote(inner.trim())
        };
        return is_py_name(name).then(|| ask(name, None, false));
    }
    if let Some(rest) = text.strip_prefix("??") {
        let topic = rest.trim();
        return (!topic.is_empty()).then(|| ask(topic, None, true));
    }
    if let Some(rest) = text.strip_prefix('?') {
        let rest = rest.trim();
        let (package, topic) = match rest.split_once("::") {
            Some((p, t)) => (Some(p), t.trim_start_matches(':')),
            None => (None, rest),
        };
        return (is_r_name(topic) && package.is_none_or(is_r_name))
            .then(|| ask(topic, package, false));
    }
    let inner = text.strip_prefix("help(")?.strip_suffix(')')?;
    let mut topic = None;
    let mut package = None;
    for (i, arg) in inner.split(',').map(str::trim).enumerate() {
        let (field, value) = match arg.split_once('=') {
            Some((name, value)) => (name.trim(), value.trim()),
            None if i == 0 => ("topic", arg),
            None if i == 1 => ("package", arg),
            None => return None,
        };
        if !is_r_name(value) {
            return None;
        }
        match field {
            "topic" => topic = Some(value),
            "package" => package = Some(value),
            _ => return None,
        }
    }
    if topic.is_none() && package.is_none() {
        return None;
    }
    Some(ask(topic.unwrap_or(""), package, false))
}

/// Where a link in an R help page goes: another topic (`../../stats/help/lm`,
/// `../help/lm`, `../../stats/html/lm.html`), the package's index, or the web.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum HelpLink {
    Web(String),
    Topic {
        topic: String,
        package: Option<String>,
    },
    Index(Option<String>),
    Example {
        topic: String,
        package: Option<String>,
    },
}

fn decode(text: &str) -> String {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(b) = u8::from_str_radix(hex, 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(crate) fn help_link(href: &str, from: Option<&str>) -> Option<HelpLink> {
    let lower = href.to_ascii_lowercase();
    if ["http:", "https:", "mailto:", "ftp:"]
        .iter()
        .any(|s| lower.starts_with(s))
    {
        return Some(HelpLink::Web(href.to_string()));
    }
    let path = href.split(['?', '#']).next().unwrap_or("");
    let from = from.map(str::to_string);
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        ["..", "..", package, "html", "00Index.html"] => {
            Some(HelpLink::Index(Some(package.to_string())))
        }
        [.., "00Index.html"] if parts.iter().rev().skip(1).all(|p| *p == "..") => {
            Some(HelpLink::Index(from))
        }
        ["..", "..", package, kind @ ("help" | "html"), rest @ ..] if !rest.is_empty() => {
            let topic = decode(&rest.join("/"));
            let topic = if *kind == "html" {
                topic
                    .strip_suffix(".html")
                    .map(str::to_string)
                    .unwrap_or(topic)
            } else {
                topic
            };
            Some(HelpLink::Topic {
                topic,
                package: Some(package.to_string()),
            })
        }
        ["..", "help", rest @ ..] if !rest.is_empty() => Some(HelpLink::Topic {
            topic: decode(&rest.join("/")),
            package: from,
        }),
        ["..", "Example", rest @ ..] if !rest.is_empty() => Some(HelpLink::Example {
            topic: decode(&rest.join("/")),
            package: from,
        }),
        [name] if name.ends_with(".html") => Some(HelpLink::Topic {
            topic: decode(name.trim_end_matches(".html")),
            package: from,
        }),
        _ => None,
    }
}

/// The R code that runs a topic's examples.
pub(super) fn example_code(topic: &str, package: Option<&str>) -> String {
    let quote = |s: &str| serde_json::to_string(s).unwrap_or_default();
    match package {
        Some(p) => format!("example({}, package = {})", quote(topic), quote(p)),
        None => format!("example({})", quote(topic)),
    }
}
