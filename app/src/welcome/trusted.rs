//! Manage → Trusted Folders: each connected device's trusted folders, with
//! a button to stop trusting one (`app/src/welcome/start_screen/trusted.rs`).

use nsh_core::prelude::*;

use crate::welcome::widgets::Tip as _;
use sandhill_proto::Call;

use super::widgets::{self, wp};
use super::{Welcome, device_icon, host_label};
use crate::look;

impl Welcome {
    /// Stops trusting a folder on its device; it is asked about when next
    /// opened. What runs there keeps running.
    pub fn untrust_folder(&self, host: String, path: String) {
        let Some(daemon) = self.daemon(&host) else {
            return;
        };
        let generation = self.problem_generation();
        let removed = daemon.call::<()>(Call::UntrustFolder { path: path.clone() });
        let w = self.clone();
        spawn(async move {
            match removed.await {
                Ok(()) => w.trusted.update(|t| {
                    if let Some(Ok(list)) = t.get_mut(&host) {
                        list.retain(|folder| folder.path != path);
                    }
                }),
                Err(err) => w.report(generation, format!("Could not remove {path}: {err:#}")),
            }
        });
    }
}

pub fn page(w: &Welcome) -> AnyElement {
    let p = wp();
    let _ = w.tick.get();
    let trusted = w.trusted.get();
    let machines = w.machines.get();
    let mut rows: Vec<View> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    for host in w.hosts() {
        if !machines.get(&host).is_some_and(|m| m.ready()) {
            notes.push(format!("{} is not connected.", host_label(&host)));
            continue;
        }
        match trusted.get(&host) {
            None => notes.push(format!("Reading {}…", host_label(&host))),
            // A daemon from before folder trust has no such list.
            Some(Err(_)) => notes.push(format!(
                "{} runs an older Sandhill, which trusts every folder until it is updated.",
                host_label(&host)
            )),
            Some(Ok(folders)) => {
                for folder in folders {
                    let first = rows.is_empty();
                    let remove = (w.clone(), host.clone(), folder.path.clone());
                    let mut row = view()
                        .flex_row()
                        .items_center()
                        .group()
                        .w_full()
                        .min_h(move || px(look::row()))
                        .px(px(look::PANE_PAD_X))
                        .py(px(look::GAP_2))
                        .gap(px(look::GAP_4))
                        .child(icon_for(&host))
                        .child(
                            widgets::line(host_label(&host))
                                .w(px(110.0))
                                .flex_shrink_0(),
                        )
                        .child(
                            widgets::line(folder.path.clone())
                                .flex_1()
                                .min_w(px(0.0))
                                .font_family(look::mono_family)
                                .text_size(move || px(look::small()))
                                .text_color(if folder.exists { p.text } else { p.muted }),
                        )
                        .child((!folder.exists).then(|| widgets::small("Folder not found", p.warn)))
                        .child(
                            // × on reach (idea D): shown while the pointer
                            // is on its row, and always when the folder is
                            // gone, as Recent's.
                            widgets::icon_button("close", false)
                                .opacity(if folder.exists { 0.0 } else { 1.0 })
                                .group_hover(|s| s.opacity(1.0))
                                .tip("Stop trusting this folder")
                                .test_id(&format!("untrust-{}", folder.path))
                                .on_press(move || {
                                    remove.0.untrust_folder(remove.1.clone(), remove.2.clone())
                                }),
                        );
                    if !first {
                        row = row.border_t(px(1.0)).border_t_color(p.line);
                    }
                    rows.push(row);
                }
            }
        }
    }
    let empty = rows.is_empty();
    let mut list = widgets::list_box();
    for row in rows {
        list = list.child(row);
    }
    if empty {
        // What's missing and how a folder gets here (idea D).
        list = list.child(widgets::note(
            "No trusted folders yet. A folder is added when you open it and choose Trust.",
        ));
    }
    let mut column = view()
        .w_full()
        .gap(px(look::GAP_12))
        .child(widgets::page_head(
            "Trusted Folders",
            "R, Python, the Terminal, jobs, Git and AI agents start only in these folders and the folders inside them. A folder you remove is asked about the next time you open it.",
        ))
        .child(list);
    for n in notes {
        column = column.child(widgets::small(n, p.muted));
    }
    column.into_element()
}

fn icon_for(host: &str) -> nsh_core::element::Image {
    crate::icons::icon(device_icon(host), look::ICON, wp().muted)
}
