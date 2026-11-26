use std::collections::BTreeMap;

/// Only tokenization: no shell expansion, pipes, or command substitution.
pub(super) fn split_command(line: &str) -> anyhow::Result<Vec<String>> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut escaped = false;
    let mut started = false;
    for ch in line.chars() {
        if escaped {
            word.push(ch);
            escaped = false;
            started = true;
            continue;
        }
        if ch == '\\' && quote != Some('\'') {
            escaped = true;
            started = true;
            continue;
        }
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else {
                word.push(ch);
            }
        } else if ch == '\'' || ch == '"' {
            quote = Some(ch);
            started = true;
        } else if ch.is_whitespace() {
            if started {
                words.push(std::mem::take(&mut word));
                started = false;
            }
        } else {
            word.push(ch);
            started = true;
        }
    }
    anyhow::ensure!(!escaped, "The command ends with an unfinished escape.");
    anyhow::ensure!(quote.is_none(), "Close the command's quoted text.");
    if started {
        words.push(word);
    }
    Ok(words)
}

pub(super) fn environment(text: &str) -> anyhow::Result<BTreeMap<String, String>> {
    let mut env = BTreeMap::new();
    for line in text.lines().filter(|s| !s.trim().is_empty()) {
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| anyhow::anyhow!("Environment lines must be KEY=value."))?;
        let key = key.trim();
        anyhow::ensure!(!key.is_empty(), "Environment names cannot be empty.");
        env.insert(key.to_string(), value.to_string());
    }
    Ok(env)
}

#[cfg(test)]
mod tests {
    use super::{environment, split_command};

    #[test]
    fn command_quotes_and_escapes() {
        assert_eq!(
            split_command(r#"uvx --with 'a b' "c d" escaped\ space "" a"b"c"#).unwrap(),
            ["uvx", "--with", "a b", "c d", "escaped space", "", "abc"]
        );
        assert_eq!(
            split_command(r#"tool "a\"b" 'c\d'"#).unwrap(),
            ["tool", "a\"b", "c\\d"]
        );
        assert!(split_command("tool 'unfinished").is_err());
        assert!(split_command("tool \\").is_err());
        assert!(split_command("   ").unwrap().is_empty());
    }

    #[test]
    fn environment_lines_keep_values() {
        let env = environment("A=x=y\n\n B = spaced \nEMPTY=").unwrap();
        assert_eq!(env["A"], "x=y");
        assert_eq!(env["B"], " spaced ");
        assert_eq!(env["EMPTY"], "");
        assert!(environment("broken").is_err());
        assert!(environment("=value").is_err());
    }
}
