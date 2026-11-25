//! The warning that the other Sandhill is open (`docs/decisions/look.md`,
//! "Move to nsh": Sandhill Next.app shares the old app's settings and warns
//! when the other is open). Both apps read and write the same settings and
//! reach the same sandhilld, so a change made in one shows in the other.
//!
//! Welcome and each project ask the Mac every few seconds whether an app with today's
//! bundle id (`dev.sandhill.ide`) runs. The warning stays until it is
//! closed, and comes back when the other app opens again.

use std::time::Duration;

use nsh_core::prelude::*;

use crate::icons::icon;
use crate::look::{self, palette};
use crate::workbench::Workbench;

/// Today's Sandhill.app.
pub const OTHER_BUNDLE: &str = "dev.sandhill.ide";

/// Whether an app with `bundle` as its id runs on this Mac now.
pub fn running(bundle: &str) -> bool {
    use nsh_platform_macos::objc2_app_kit::NSRunningApplication;
    use nsh_platform_macos::objc2_foundation::NSString;
    let id = NSString::from_str(bundle);
    NSRunningApplication::runningApplicationsWithBundleIdentifier(&id)
        .iter()
        .any(|app| !app.isTerminated())
}

/// Starts watching for the other app in `wb`'s window.
pub fn watch(wb: &Workbench) {
    wb.task(watching(wb.other_app, wb.other_app_dismissed));
}

/// Watches for the other app, setting `other` (and clearing `dismissed`
/// when it quits): Welcome's and each project's.
pub fn watching(
    other: Signal<bool>,
    dismissed: Signal<bool>,
) -> impl std::future::Future<Output = ()> + 'static {
    // A check can name another bundle id (its own fake "other app").
    let bundle = std::env::var("SANDHILL_OTHER_BUNDLE").unwrap_or_else(|_| OTHER_BUNDLE.into());
    async move {
        loop {
            let b = bundle.clone();
            let open = run_on_main_thread(move || running(&b))
                .await
                .unwrap_or(false);
            if open != other.get_untracked() {
                batch(|| {
                    other.set(open);
                    if !open {
                        dismissed.set(false);
                    }
                });
            }
            timer(Duration::from_secs(3)).await;
        }
    }
}

/// The warning card, at the top of the window under the title bar.
pub fn warning(wb: &Workbench) -> AnyElement {
    warning_for(wb.other_app, wb.other_app_dismissed)
}

/// The warning card for `other`, until it is `dismissed`.
pub fn warning_for(other: Signal<bool>, dismissed: Signal<bool>) -> AnyElement {
    let p = palette();
    when(
        move || other.get() && !dismissed.get(),
        move || {
            view()
                .absolute()
                .top(px(look::TITLE_BAR + look::GAP_8))
                .left(px(0.0))
                .right(px(0.0))
                .items_center()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .max_w(px(560.0))
                        .gap(px(look::GAP_8))
                        .px(px(look::GAP_12))
                        .py(px(look::GAP_8))
                        .rounded(px(look::RADIUS))
                        .bg(p.panel)
                        .border_1()
                        .border_color(p.warn.opacity(0.6))
                        .shadow_lg()
                        .test_id("other-app")
                        .child(icon("warning", look::ICON, p.warn))
                        .child(
                            text(
                                "Sandhill is open too. Both apps share this Mac's settings, \
                                 projects and kernels, so a change in one shows in the other.",
                            )
                            .flex_1()
                            .text_size(move || px(look::small())),
                        )
                        .child(
                            view()
                                .flex_none()
                                .size(px(16.0))
                                .rounded_full()
                                .items_center()
                                .justify_center()
                                .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
                                .test_id("other-app-close")
                                .on_press(move || dismissed.set(true))
                                .child(icon("close", look::ICON_SMALL, p.muted)),
                        ),
                )
        },
    )
    .into_element()
}
