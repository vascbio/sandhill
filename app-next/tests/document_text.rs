#![cfg(target_os = "macos")]

use std::time::Duration;

use nsh_core::{FontFamily, platform::Os, prelude::*};
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, windowed_root};
use sandhill_next::look;

const MARKDOWN: &str =
    "# Heading `heading_code`\n\nProse with `inline_code`.\n\n```\nblock_code\n```\n";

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
}
