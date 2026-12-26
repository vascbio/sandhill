#[cfg(test)]
mod tests {
    use nsh_core::geometry::{point, size};
    use nsh_core::platform::Os;
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;
    use serde_json::json;

    use super::super::*;

    #[component]
    fn Pane() -> impl IntoElement {
        let wb = Workbench::new("local".into());
        let table = Table::new(
            1,
            "r".into(),
            vec!["counts".into()],
            None,
            "r:counts".into(),
        );
        let s = &table.0;
        s.columns.set(
            ["gene", "A549"]
                .map(|name| TableColumn {
                    name: name.into(),
                    kind: if name == "gene" { "text" } else { "number" }.into(),
                    kind_detail: String::new(),
                })
                .to_vec(),
        );
        s.shape.set((2, 2));
        s.page.set(Some(buffered(
            0,
            vec![0, 1],
            vec!["1".into(), "2".into()],
            vec![
                vec![json!("TP53"), json!(12.5)],
                vec![json!("ACTB"), json!(7)],
            ],
        )));
        let dragged = table.clone();
        view()
            .w(px(900.0))
            .h(px(400.0))
            .child(ui::pane(&wb, &table, signal(None)))
            .child(
                view()
                    .w(px(20.0))
                    .h(px(20.0))
                    .test_id("forget")
                    .on_press(move || dragged.forget_dragged()),
            )
    }

    fn edge(app: &Headless, column: &str) -> f32 {
        let handle = app.screen().layout(&format!("id:resize:{column}"));
        handle.unwrap().unwrap().bounds.origin.x.0
    }

    /// nsh 0.11 ends a drag when it is given the columns again, and each
    /// step of one gave it them: an edge went ten points and stopped.
    #[test]
    fn a_columns_edge_drags_all_the_way() {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<Pane>());
        config.environment.os = Os::MacOs;
        config.viewport = size(px(900.0), px(440.0));
        let mut app = Headless::start(config).unwrap();
        app.wait_for("text:TP53").unwrap();
        let before = edge(&app, "0");
        app.drag("id:resize:0", point(px(120.0), px(0.0)), Default::default())
            .unwrap();
        assert_eq!(edge(&app, "0") - before, 120.0);
        // Reset View's part of it.
        app.press("id:forget").unwrap();
        assert_eq!(edge(&app, "0"), before);
    }
}
