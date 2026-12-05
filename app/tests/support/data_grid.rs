//! Pointer input on the headless data grid.

use nsh_core::geometry::point;
use nsh_testing::{Headless, Screen};

/// The view that takes the table's presses and drags (nsh's hit layer):
/// the tallest view in the grid with nothing in it, as tall as its rows.
pub fn hit_layer(screen: &Screen) -> String {
    let grid = screen.id("id:data-grid").unwrap();
    let nodes = screen.layout_nodes();
    let inside = |mut at: nsh_core::NodeId| {
        while let Some(node) = nodes.iter().find(|n| n.id == at) {
            if node.parent == grid {
                return true;
            }
            at = node.parent;
        }
        false
    };
    let leaf = |id| !nodes.iter().any(|n| n.parent == id);
    let hit = nodes
        .iter()
        .filter(|n| inside(n.id) && leaf(n.id) && n.text.is_none())
        .max_by(|a, b| a.bounds.size.height.0.total_cmp(&b.bounds.size.height.0))
        .unwrap();
    format!("view:{}", hit.id)
}

/// A click on the table's cell showing `text`, where a pointer lands.
pub fn click_cell(app: &mut Headless, text: &str) {
    let hit = hit_layer(app.screen());
    let at = {
        let s = app.screen();
        let bounds = |selector: &str| s.layout(selector).unwrap().unwrap().bounds;
        let (layer, cell) = (
            bounds(&hit),
            bounds(&format!("id:data-grid >> text:{text}")),
        );
        point(
            cell.center().x - layer.origin.x,
            cell.center().y - layer.origin.y,
        )
    };
    app.press_at(&hit, at).unwrap();
}
