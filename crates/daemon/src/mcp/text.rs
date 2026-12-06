//! Turning kernel outputs into what an agent reads: text, with ANSI colour
//! codes removed, and plots as images.

use sandhill_proto::BLOB_KEY;
use serde_json::Value;

use crate::outputs::ImageDisplaySize;

/// Text returned for one tool call; longer output keeps its start and end.
pub const MAX_TEXT: usize = 30_000;
/// Plots returned for one tool call.
pub const MAX_IMAGES: usize = 4;

/// What a run printed, as an agent sees it.
#[derive(Debug, Default)]
pub struct Rendered {
    pub text: String,
    pub images: Vec<RenderedImage>,
}

#[derive(Debug, PartialEq)]
pub struct RenderedImage {
    pub mime: &'static str,
    /// Base64 data or a blob reference.
    pub value: Value,
    pub display_size: ImageDisplaySize,
}

impl Rendered {
    /// Adds one nbformat output (`output_type` and its fields).
    pub fn add_output(&mut self, output: &Value) {
        match output["output_type"].as_str().unwrap_or("") {
            "stream" => self.text.push_str(&joined(&output["text"])),
            "error" => self.add_error(output),
            _ => self.add_data(&output["data"], &output["metadata"]),
        }
    }

    /// Adds one journaled kernel message (`msg_type` and Jupyter content).
    pub fn add_message(&mut self, msg_type: &str, content: &Value) {
        match msg_type {
            "stream" => self.text.push_str(&joined(&content["text"])),
            "error" => self.add_error(content),
            "execute_result" | "display_data" | "update_display_data" => {
                self.add_data(&content["data"], &content["metadata"])
            }
            _ => {}
        }
    }

    fn add_error(&mut self, error: &Value) {
        let traceback: Vec<String> = error["traceback"]
            .as_array()
            .map(|lines| lines.iter().map(joined).collect())
            .unwrap_or_default();
        self.newline();
        if traceback.is_empty() {
            self.text.push_str(&format!(
                "{}: {}\n",
                error["ename"].as_str().unwrap_or("Error"),
                error["evalue"].as_str().unwrap_or("")
            ));
        } else {
            self.text.push_str(&traceback.join("\n"));
            self.text.push('\n');
        }
    }

    fn add_data(&mut self, data: &Value, metadata: &Value) {
        let Some(data) = data.as_object() else {
            return;
        };
        for mime in ["image/png", "image/jpeg"] {
            if let Some(value) = data.get(mime) {
                self.images.push(RenderedImage {
                    mime,
                    value: value.clone(),
                    display_size: ImageDisplaySize::from_metadata(metadata, mime),
                });
                self.newline();
                self.text
                    .push_str(&format!("[plot {}]\n", self.images.len()));
                return;
            }
        }
        let text = ["text/plain", "text/markdown", "text/latex"]
            .iter()
            .find_map(|mime| data.get(*mime));
        self.newline();
        match text {
            Some(value) if value.get(BLOB_KEY).is_some() => {
                let size = value["size"].as_u64().unwrap_or(0);
                self.text
                    .push_str(&format!("[a long text output, {}]\n", bytes(size)));
            }
            Some(value) => {
                self.text.push_str(&joined(value));
                self.newline();
            }
            None => {
                let kinds: Vec<&str> = data.keys().map(String::as_str).collect();
                self.text
                    .push_str(&format!("[{} output]\n", kinds.join(", ")));
            }
        }
    }

    fn newline(&mut self) {
        if !self.text.is_empty() && !self.text.ends_with('\n') {
            self.text.push('\n');
        }
    }

    /// The text without colour codes, shortened to [`MAX_TEXT`].
    pub fn finished_text(&self) -> String {
        shorten(&strip_ansi(&self.text), MAX_TEXT)
    }
}

/// nbformat text is a string or a list of lines.
fn joined(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(lines) => lines.iter().filter_map(Value::as_str).collect(),
        _ => String::new(),
    }
}

/// Removes ANSI escape sequences (colours in R and Python tracebacks).
pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        match chars.peek() {
            Some('[') => {
                chars.next();
                // Parameters and intermediates, then one final byte.
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
            Some(']') => {
                // An OSC string, ended by BEL or ESC \.
                chars.next();
                while let Some(c) = chars.next() {
                    if c == '\u{7}' {
                        break;
                    }
                    if c == '\u{1b}' {
                        chars.next();
                        break;
                    }
                }
            }
            Some(_) => {
                chars.next();
            }
            None => {}
        }
    }
    out
}

/// An HTML page (R's help) as plain text: block elements on lines of
/// their own, headings marked with `#`, tags dropped, entities read.
pub fn html_to_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    let mut in_pre = false;
    let mut skip_until: Option<&str> = None;
    while !rest.is_empty() {
        let Some(lt) = rest.find('<') else {
            if skip_until.is_none() {
                push_text(&mut out, rest, in_pre);
            }
            break;
        };
        if skip_until.is_none() {
            push_text(&mut out, &rest[..lt], in_pre);
        }
        let after = &rest[lt..];
        let Some(gt) = after.find('>') else {
            break;
        };
        let tag = after[1..gt].trim().to_ascii_lowercase();
        rest = &after[gt + 1..];
        let name = tag
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("")
            .to_string();
        if let Some(end) = skip_until {
            if tag == end {
                skip_until = None;
            }
            continue;
        }
        let closing = tag.starts_with('/');
        match name.as_str() {
            "script" | "style" | "head" if !closing => {
                skip_until = Some(match name.as_str() {
                    "script" => "/script",
                    "style" => "/style",
                    _ => "/head",
                });
            }
            "pre" => {
                in_pre = !closing;
                out.push('\n');
            }
            "h1" | "h2" | "h3" | "h4" if !closing => {
                out.push_str("\n\n## ");
            }
            "br" => out.push('\n'),
            "li" if !closing => out.push_str("\n- "),
            "p" | "div" | "tr" | "table" | "dl" | "dt" | "dd" | "ul" | "ol" | "h1" | "h2"
            | "h3" | "h4" => out.push('\n'),
            "td" | "th" if !closing => out.push(' '),
            _ => {}
        }
    }
    // At most one blank line in a row, and no spaces at line ends.
    let mut text = String::with_capacity(out.len());
    let mut blank = 0;
    for line in out.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        text.push_str(line);
        text.push('\n');
    }
    text.trim().to_string()
}

/// Text between tags: entities read; outside `<pre>`, runs of spaces and
/// line breaks made one space.
fn push_text(out: &mut String, text: &str, in_pre: bool) {
    let text = entities(text);
    if in_pre {
        out.push_str(&text);
        return;
    }
    let mut last_space = out.ends_with([' ', '\n']);
    for c in text.chars() {
        if c.is_whitespace() {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(c);
            last_space = false;
        }
    }
}

fn entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let semi = rest[..rest.len().min(10)].find(';');
        let decoded = semi.and_then(|semi| {
            let name = &rest[1..semi];
            let c = match name {
                "lt" => '<',
                "gt" => '>',
                "amp" => '&',
                "quot" => '"',
                "apos" | "#39" => '\'',
                "nbsp" => ' ',
                _ => {
                    let n = name.strip_prefix('#')?;
                    let n = match n.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => n.parse().ok()?,
                    };
                    char::from_u32(n)?
                }
            };
            Some((c, semi))
        });
        match decoded {
            Some((c, semi)) => {
                out.push(c);
                rest = &rest[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Keeps the start and the end of a long text.
pub fn shorten(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let half = max / 2;
    let mut head = half;
    while !text.is_char_boundary(head) {
        head -= 1;
    }
    let mut tail = text.len() - half;
    while !text.is_char_boundary(tail) {
        tail += 1;
    }
    let skipped = text[head..tail].lines().count();
    format!(
        "{}\n[… {skipped} lines left out …]\n{}",
        &text[..head],
        &text[tail..]
    )
}

/// "1.2 MB" (powers of 1024, as R's object.size reports).
pub fn bytes(n: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if n < 1024 {
        return format!("{n} B");
    }
    let mut value = n as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// "3.1 s", "2 min 5 s".
pub fn duration_ms(ms: i64) -> String {
    let ms = ms.max(0);
    if ms < 60_000 {
        format!("{:.1} s", ms as f64 / 1000.0)
    } else {
        format!("{} min {} s", ms / 60_000, ms % 60_000 / 1000)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_an_r_help_page_as_text() {
        let html = "<h2>Fitting Linear Models</h2>\n<h3>Description</h3>\n<p><code>lm</code> is used to fit\n  linear models &amp; more.</p>\n<h3>Usage</h3>\n<pre>lm(formula, data)\n  # two lines</pre><ul><li>one</li><li>two</li></ul><script>x()</script>";
        let text = super::html_to_text(html);
        assert_eq!(
            text,
            "## Fitting Linear Models\n\n## Description\n\nlm is used to fit linear models & more.\n\n## Usage\n\nlm(formula, data)\n  # two lines\n\n- one\n- two"
        );
    }

    use super::*;
    use serde_json::json;

    #[test]
    fn outputs_become_text_and_plots() {
        let mut out = Rendered::default();
        out.add_output(&json!({"output_type": "stream", "name": "stdout", "text": ["a\n", "b"]}));
        out.add_output(&json!({"output_type": "execute_result", "data": {"text/plain": "[1] 2"}}));
        out.add_output(&json!({"output_type": "display_data", "data": {"image/png": "iVBOR", "text/plain": "<Figure>"}}));
        out.add_output(
            &json!({"output_type": "error", "ename": "ValueError", "evalue": "bad",
            "traceback": ["\u{1b}[0;31mValueError\u{1b}[0m: bad"]}),
        );
        assert_eq!(
            out.finished_text(),
            "a\nb\n[1] 2\n[plot 1]\nValueError: bad\n"
        );
        assert_eq!(
            out.images,
            [RenderedImage {
                mime: "image/png",
                value: json!("iVBOR"),
                display_size: ImageDisplaySize::default(),
            }]
        );
    }

    #[test]
    fn long_text_keeps_both_ends() {
        let text: String = (0..1000).map(|i| format!("line {i}\n")).collect();
        let short = shorten(&text, 200);
        assert!(short.starts_with("line 0\n"));
        assert!(short.ends_with("line 999\n"));
        assert!(short.contains("lines left out"));
    }

    #[test]
    fn sizes_read_like_r() {
        assert_eq!(bytes(28), "28 B");
        assert_eq!(bytes(1536), "1.5 KB");
        assert_eq!(bytes(312_000_000), "297.5 MB");
    }

    /// The one `strip_ansi` the app uses too (the signature hint, the
    /// notebook's outputs, the device menu's log). Its three copies there
    /// gave the same text for every code R, IPython and the daemon's log
    /// write (`docs/design/less-code-plan.md`, phase 3); the codes at the
    /// end are those where they differed, now read alike everywhere.
    #[test]
    fn strips_every_code_the_app_meets() {
        let met = [
            // IPython's tracebacks and prompts.
            ("\u{1b}[0;31mNameError\u{1b}[0m: x", "NameError: x"),
            ("\u{1b}[1;32mIn [1]:\u{1b}[0m", "In [1]:"),
            ("\u{1b}[0;31mSignature:\u{1b}[0m f(a)", "Signature: f(a)"),
            // 256 colours and true colour (rlang, cli, IPython themes).
            ("\u{1b}[38;5;208mwarn\u{1b}[39m", "warn"),
            ("\u{1b}[48;2;255;0;0mred\u{1b}[m", "red"),
            // The daemon's log: dim times, italic field names.
            ("\u{1b}[2mtime\u{1b}[0m ok", "time ok"),
            ("\u{1b}[3mfield\u{1b}[0m\u{1b}[2m=\u{1b}[0m1", "field=1"),
            ("\u{1b}[1m\u{1b}[4mbold\u{1b}[22m\u{1b}[24m", "bold"),
            // Progress written in place: erases and cursor moves.
            ("50%\u{1b}[K\r100%\u{1b}[2K", "50%\r100%"),
            ("\u{1b}[1A\u{1b}[1Gline", "line"),
            ("\u{1b}[H\u{1b}[2Jclear", "clear"),
            ("\u{1b}[?25lworking\u{1b}[?25h", "working"),
            // No codes at all.
            ("Café → ünïcode [1] 2", "Café → ünïcode [1] 2"),
            // Where the app's copies differed: hyperlinks (OSC 8, ended
            // by ESC \ or BEL), a character set choice, CSI codes ending
            // in `~` or `@`, and an escape left at the end.
            (
                "\u{1b}]8;;https://x.org\u{1b}\\link\u{1b}]8;;\u{1b}\\",
                "link",
            ),
            ("\u{1b}]8;;https://x.org\u{7}link\u{1b}]8;;\u{7}", "link"),
            ("\u{1b}(Btext", "Btext"),
            ("\u{1b}[200~paste\u{1b}[201~", "paste"),
            ("\u{1b}[2@ab", "ab"),
            ("a\u{1b}", "a"),
        ];
        for (input, want) in met {
            assert_eq!(strip_ansi(input), want, "{input:?}");
        }
    }
}

/// The rule Kani proves for every short text, and the property test tries
/// for longer ones (`docs/design/property-tests-plan.md`, sections 3.1 and
/// 3.8). Kani runs only in GitHub's Deep checks; normal builds leave out
/// the `proofs` module.
#[cfg(any(test, kani))]
mod rules {
    use super::strip_ansi;

    /// Removing colour codes leaves no escape character, leaves text
    /// without one unchanged, and doing it twice is the same as once.
    /// The escape is looked for byte by byte: it is one byte, never part
    /// of a longer character, and a text search is a loop within a loop
    /// for Kani.
    pub(super) fn colour_codes_go_and_nothing_else(text: &str) {
        let escape = |text: &str| text.bytes().any(|byte| byte == 0x1b);
        let once = strip_ansi(text);
        assert!(!escape(&once));
        if !escape(text) {
            assert_eq!(once, text);
        }
        assert_eq!(strip_ansi(&once), once);
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            /// Text thick with escapes, the codes' parts and their ends.
            #[test]
            fn removing_colour_codes_leaves_no_escape_and_keeps_plain_text(
                text in prop::collection::vec(
                    prop_oneof![
                        3 => prop::sample::select(vec!['\u{1b}', '[', ']', '\u{7}', '\\']),
                        3 => prop::sample::select(vec!['0', '1', ';', 'm', 'K', '@', '~']),
                        2 => prop::sample::select(vec!['T', 'P', '5', '3', ' ', '\n', 'é', '🧬']),
                    ],
                    0..32,
                ).prop_map(|c| c.into_iter().collect::<String>()),
            ) {
                colour_codes_go_and_nothing_else(&text);
            }
        }
    }

    /// Kani's proof: every text of up to 4 bytes of UTF-8 (was 6, and 8
    /// before; 6 ran out of time, 2026-12-06), one length at a time
    /// (`crate::kani_inputs`): a whole colour code ("\x1b[0m"), one with
    /// text after it ("\x1b[ma"), an OSC string ended either way
    /// ("\x1b]\x07", "\x1b]\x1b\\"), an escape at the very end, or a
    /// character of up to two bytes inside a code ("\x1b[é"). Longer codes
    /// are left to the property test. The unwind limit is the 5 lengths
    /// tried, plus one.
    #[cfg(kani)]
    mod proofs {
        use super::*;
        use crate::kani_inputs::every_text;

        #[kani::proof]
        #[kani::unwind(6)]
        fn removing_colour_codes_leaves_no_escape_and_keeps_plain_text() {
            every_text::<4>(colour_codes_go_and_nothing_else);
        }
    }
}
