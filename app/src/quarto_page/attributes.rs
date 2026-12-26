//! What Pandoc's `{...}` says of the picture or heading it stands after:
//! `{#fig-volcano .wide width=50%}`.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attributes {
    /// `#fig-volcano`, without its `#`.
    pub id: Option<String>,
    /// `width=50%`, as pairs, without what quotes a value.
    pub pairs: Vec<(String, String)>,
}

impl Attributes {
    /// The value `key` is given last.
    pub fn get(&self, key: &str) -> Option<&str> {
        let mut pairs = self.pairs.iter().rev();
        pairs.find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
}

/// The attributes `text` starts with, and how many bytes they take; none
/// when it starts with no `{...}` of that kind.
pub fn read(text: &str) -> Option<(Attributes, usize)> {
    let mut found = Attributes::default();
    let mut rest = text.strip_prefix('{')?.trim_start();
    loop {
        if let Some(after) = rest.strip_prefix('}') {
            return Some((found, text.len() - after.len()));
        }
        let len = rest.find(|c: char| c.is_whitespace() || matches!(c, '}' | '=' | '"'));
        let (word, after) = rest.split_at(len?);
        rest = if let Some(value) = after.strip_prefix('=') {
            let (value, after) = value_of(value)?;
            found.pairs.push((word.to_string(), value.to_string()));
            after
        } else if let Some(id) = word.strip_prefix('#') {
            found.id = Some(id.to_string());
            after
        } else if word.starts_with('.') || word == "-" {
            after
        } else {
            return None;
        };
        if !rest.starts_with(|c: char| c.is_whitespace() || c == '}') {
            return None;
        }
        rest = rest.trim_start();
    }
}

/// The value after a `=`, and what comes after it.
fn value_of(text: &str) -> Option<(&str, &str)> {
    for quote in ['"', '\''] {
        if let Some(quoted) = text.strip_prefix(quote) {
            return quoted.split_once(quote);
        }
    }
    let len = text.find(|c: char| c.is_whitespace() || c == '}')?;
    Some(text.split_at(len))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn attributes_are_read_as_pandoc_writes_them() {
        for (text, id, width) in [
            ("{width=50%}", None, Some("50%")),
            ("{width=300px} and more", None, Some("300px")),
            ("{#fig-a}", Some("fig-a"), None),
            ("{ #fig-a .wide width=\"50%\" }", Some("fig-a"), Some("50%")),
            ("{fig-alt=\"A } b\"\nwidth='2in'}", None, Some("2in")),
            ("{width=10 width=20}", None, Some("20")),
            ("{}", None, None),
        ] {
            let (found, _) = read(text).unwrap_or_else(|| panic!("{text}"));
            assert_eq!((found.id.as_deref(), found.get("width")), (id, width));
        }
        for text in ["", " {width=1}", "{width=50%", "{r}", "{a=\"b}", "{.a\"}"] {
            assert_eq!(read(text), None, "{text}");
        }
    }

    proptest! {
        /// Whatever is written between the braces is read back, and what
        /// comes after is left.
        #[test]
        fn what_is_written_is_read(
            id in proptest::option::of("[a-z][a-z0-9:_-]{0,9}"),
            pairs in proptest::collection::vec(("[a-z][a-z-]{0,6}", "[a-z0-9%.]{1,6}|[a-z }=#.]{0,8}"), 0..4),
            after in "[ a-z}{]{0,8}",
        ) {
            let mut text = String::from("{");
            text.extend(id.iter().map(|id| format!("#{id} ")));
            text.extend(pairs.iter().map(|(key, value)| match value.contains([' ', '}']) || value.is_empty() {
                true => format!("{key}=\"{value}\" "),
                false => format!("{key}={value} "),
            }));
            text.push('}');
            let len = text.len();
            text.push_str(&after);
            prop_assert_eq!(read(&text), Some((Attributes { id, pairs }, len)));
        }

        #[test]
        fn any_text_is_read(text in "[{}#.=\"' a-cé\n%]{0,30}") {
            if let Some((_, len)) = read(&text) {
                let whole = text[..len].starts_with('{') && text[..len].ends_with('}');
                prop_assert!(whole, "{}", text);
            }
        }
    }
}
