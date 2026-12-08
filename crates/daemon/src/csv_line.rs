//! One line of a CSV file as R's `write.csv` writes it: fields between
//! commas, a field in double quotes when it holds a comma or a quote, and
//! a quote inside doubled. The tables the Guide's steps write (results,
//! Nearby genes) are read this way by the daemon.

/// The fields of one line.
pub fn fields(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => fields.push(std::mem::take(&mut field)),
            c => field.push(c),
        }
    }
    fields.push(field);
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_read_rs_quoting() {
        assert_eq!(
            fields(r#""gene_id","x, y","say ""hi""",1.5,"#),
            ["gene_id", "x, y", r#"say "hi""#, "1.5", ""]
        );
    }
}
