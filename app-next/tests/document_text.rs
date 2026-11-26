#![cfg(target_os = "macos")]

use std::time::Duration;

use nsh_core::{FontFamily, platform::Os, prelude::*};
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, windowed_root};
use sandhill_next::look;

const MARKDOWN: &str =
    "# Heading `heading_code`\n\nProse with `inline_code`.\n\n```\nblock_code\n```\n";
const R_HELP: &str = "<p>Help prose with <code>help_inline</code>.</p>
    <h3>Usage</h3><pre><code>help_usage()</code></pre>
    <h3>Arguments</h3><table>
    <tr><th><code>first_argument</code></th><th>First description.</th></tr>
    <tr><td><code>second_argument</code></td><td>Second description.</td></tr>
    </table><h3>Examples</h3><pre><code>help_example()</code></pre>";

#[component]
fn Documents() -> impl IntoElement {
    view()
        .flex_col()
        .child(
            look::document_text()
                .test_id("document")
                .markdown(Some(MARKDOWN.into())),
        )
        .child(
            look::document_text()
                .test_id("popup")
                .body_size(|| Some(look::small()))
                .markdown(Some(MARKDOWN.into())),
        )
        .child(
            look::help_text()
                .test_id("r-help")
                .html(Some(R_HELP.into())),
        )
}

#[test]
fn document_code_uses_the_surrounding_text_size() {
    let home = tempfile::tempdir().unwrap();
    let settings = home.path().join(sandhill_proto::APP_PATH);
    std::fs::create_dir_all(&settings).unwrap();
    std::fs::write(
        settings.join("gpui.json"),
        r#"{"fonts":{"interfaceSize":16,"codeSize":24,"code":"Menlo"}}"#,
    )
    .unwrap();
    // SAFETY: this is the only test in the process and the app has not started.
    unsafe { std::env::set_var("HOME", home.path()) };

    let mut config = EngineConfig::new(windowed_root::<Documents>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(1200.0), px(1200.0));
    let mut app = Headless::start(config).unwrap();
    for (id, body_size) in [("document", 16.0), ("popup", 14.0)] {
        app.wait_for_within(
            &format!("id:{id} >> text:block_code"),
            Duration::from_secs(5),
        )
        .unwrap();
        let style = |word| {
            app.screen()
                .span_style(&format!("id:{id} >> text:/{word}/"))
                .unwrap()
        };
        let prose = style("Prose with");
        assert_eq!(prose.font_size, px(body_size));
        for word in ["inline_code", "block_code"] {
            let code = style(word);
            assert_eq!(code.font_size, prose.font_size);
            assert_eq!(code.font_family, Some(FontFamily::new("Menlo")));
        }
        assert_eq!(style("heading_code").font_size, style("Heading").font_size);
    }
    app.wait_for_within("id:r-help >> text:Examples", Duration::from_secs(5))
        .unwrap();
    let help_style = |word| {
        app.screen()
            .span_style(&format!("id:r-help >> text:/{word}/"))
            .unwrap()
    };
    let size = help_style("Help prose").font_size;
    assert_eq!(size, px(16.0));
    for word in ["First description", "Second description"] {
        assert_eq!(help_style(word).font_size, size);
    }
    for word in [
        "help_inline",
        "help_usage",
        "first_argument",
        "second_argument",
        "help_example",
    ] {
        let style = help_style(word);
        assert_eq!(style.font_size, size, "{word}");
        assert_eq!(style.font_family, Some(FontFamily::new("Menlo")), "{word}");
    }
}
