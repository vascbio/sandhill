//! Offering IRkernel to R installations without it
//! (`app/src/panes/irkernel.rs`; see the daemon's `irkernel`): an action
//! in project settings (and under the kernel picker, once it is built), a
//! confirmation saying what will change, then the install as a job in the
//! Jobs tab. When the job ends, the kernel lists are read again.
//!
//! For the kernel picker: [`Offers::list`] holds the offers and
//! [`ask_install`] opens the confirmation, as today's `irkernel_menu_rows`
//! do.

use nsh_core::prelude::*;
use sandhill_proto::{Call, KernelspecInfo, RLibrary, RWithoutIrkernel, TerminalInfo};

use crate::look;
use crate::welcome::install_job::{self, Job};
use crate::welcome::widgets::{self, Kind, Size, wp};
use crate::workbench::{Link, Workbench};

/// The R installations offered IRkernel, and the confirmation.
#[derive(Clone)]
pub struct Offers {
    /// The R installations on the device without IRkernel.
    pub list: Signal<Vec<RWithoutIrkernel>>,
    /// The one whose install is being confirmed.
    confirming: Signal<Option<RWithoutIrkernel>>,
    /// The confirmed R's libraries, for choosing where IRkernel goes when
    /// R installs it itself; Sandhill never creates one (Juanjose, 2026-11-19).
    libraries: Signal<Option<Result<Vec<RLibrary>, String>>>,
    starting: Signal<bool>,
    error: Signal<Option<String>>,
}

impl Offers {
    pub fn new() -> Self {
        Self {
            list: signal(Vec::new()),
            confirming: signal(None),
            libraries: signal(None),
            starting: signal(false),
            error: signal(None),
        }
    }
}

impl Default for Offers {
    fn default() -> Self {
        Self::new()
    }
}

/// "R 4.6.2", or "R" when the version is unknown.
pub fn r_name(offer: &RWithoutIrkernel) -> String {
    if offer.version.is_empty() {
        "R".into()
    } else {
        format!("R {}", offer.version)
    }
}

/// Where an offered R is: its environment, else its path.
pub fn r_place(offer: &RWithoutIrkernel) -> String {
    offer.env.clone().unwrap_or_else(|| offer.r.clone())
}

/// Reads which R installations could have IRkernel added.
pub fn load(wb: &Workbench) {
    let Some(daemon) = wb.daemon() else {
        return;
    };
    let project = wb.project_path();
    let listed = daemon.call::<Vec<RWithoutIrkernel>>(Call::ListRWithoutIrkernel {
        project: project.clone(),
    });
    let wb2 = wb.clone();
    wb.task(async move {
        // An older daemon doesn't know the call: nothing is offered.
        let listed = listed.await.unwrap_or_default();
        if wb2.project_path() == project {
            wb2.packages.irkernel.list.set(listed);
        }
    });
}

/// Reads the kernels and the R without IRkernel again, after an install.
fn reload_kernels(wb: &Workbench) {
    let Some(daemon) = wb.daemon() else {
        return;
    };
    let project = wb.project_path();
    let kernels = match &project {
        Some(path) => {
            daemon.call::<Vec<KernelspecInfo>>(Call::ListProjectKernelspecs { path: path.clone() })
        }
        None => daemon.call::<Vec<KernelspecInfo>>(Call::ListKernelspecs),
    };
    let wb2 = wb.clone();
    wb.task(async move {
        let kernels = kernels.await;
        if wb2.project_path() != project {
            return;
        }
        if let Ok(kernels) = kernels {
            wb2.kernels.set(kernels);
        }
        load(&wb2);
    });
}

/// Opens the confirmation for `offer`, reading its R's libraries when
/// IRkernel needs one to go in.
pub fn ask_install(wb: &Workbench, offer: RWithoutIrkernel) {
    let o = wb.packages.irkernel.clone();
    batch(|| {
        o.error.set(None);
        o.libraries.set(None);
        o.confirming.set(Some(offer.clone()));
    });
    if offer.needs_library
        && let Some(daemon) = wb.daemon()
    {
        let listed = daemon.call::<Vec<RLibrary>>(Call::ListRLibraries { r: offer.r.clone() });
        let r = offer.r.clone();
        wb.task(async move {
            let listed = listed.await.map_err(|err| format!("{err:#}"));
            if o.confirming
                .with_untracked(|c| c.as_ref().is_some_and(|c| c.r == r))
            {
                o.libraries.set(Some(listed));
            }
        });
    }
}

fn cancel(o: &Offers) {
    if !o.starting.get_untracked() {
        batch(|| {
            o.confirming.set(None);
            o.error.set(None);
        });
    }
}

fn install(wb: &Workbench, library: Option<String>) {
    let o = wb.packages.irkernel.clone();
    let (Some(daemon), Some(offer)) = (wb.daemon(), o.confirming.get_untracked()) else {
        return;
    };
    if o.starting.get_untracked() {
        return;
    }
    batch(|| {
        o.starting.set(true);
        o.error.set(None);
    });
    let project = wb.project_path();
    let started = daemon.call::<TerminalInfo>(Call::InstallIrkernel {
        r: offer.r.clone(),
        project: project.clone(),
        library,
    });
    let wb2 = wb.clone();
    wb.task(async move {
        let started = started.await;
        o.starting.set(false);
        if wb2.project_path() != project {
            return;
        }
        match started {
            Ok(info) => {
                o.confirming.set(None);
                let job = Job::new(info.clone(), None, String::new());
                wb2.bottom.jobs.show_started(&wb2, info);
                // When it ends, its kernel can be picked.
                install_job::watch(daemon, &job, |status| {
                    let _ = status;
                    true
                })
                .await;
                reload_kernels(&wb2);
            }
            Err(err) => o.error.set(Some(format!("{err:#}"))),
        }
    });
}

/// The confirmation over the project's view; it also reads the offers when
/// the project opens.
pub fn card(wb: &Workbench) -> AnyElement {
    let (project, link) = (wb.project, wb.link);
    let loader = wb.clone();
    effect(move || {
        let path = project.with(|p| p.as_ref().map(|p| (p.path.clone(), p.trusted)));
        let ready = link.with(|l| *l == Link::Ready);
        untracked(|| {
            if ready && path.is_some() {
                load(&loader);
            }
        });
    });
    let confirming = wb.packages.irkernel.confirming;
    let w = wb.clone();
    dynamic(move || confirming.get().map(|offer| dialog(&w, &offer))).into_element()
}

fn dialog(wb: &Workbench, offer: &RWithoutIrkernel) -> AnyElement {
    let p = wp();
    let o = wb.packages.irkernel.clone();
    let device = crate::welcome::host_label(&wb.host);
    let mut card = view()
        .test_id("irkernel-card")
        .child(widgets::dialog_title(format!(
            "Install IRkernel for {}?",
            r_name(offer)
        )))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(widgets::small(device, p.muted))
                .child(
                    text(offer.r.clone())
                        .flex_1()
                        .min_w(px(0.0))
                        .number_of_lines(1)
                        .font_family(look::mono_family)
                        .text_size(move || px(look::small()))
                        .text_color(p.muted),
                ),
        )
        .child(text(offer.plan.clone()));
    if offer.needs_library {
        let (libraries, starting) = (o.libraries, o.starting);
        let w = wb.clone();
        card = card.child(dynamic(move || {
            library_choice(&w, libraries.get(), starting.get())
        }));
    }
    card = card.child(widgets::small(
        if offer.needs_library {
            "It runs in the Jobs tab and goes on if Sandhill disconnects. To take it out later, go to What Sandhill Installed under R and Python in Settings."
        } else {
            "It runs in the Jobs tab and goes on if Sandhill disconnects. Sandhill never removes it; uninstall it yourself if you no longer want it."
        },
        p.muted,
    ));
    let error = o.error;
    card = card.child(dynamic(move || {
        error.get().map(|e| text(e).text_color(p.err))
    }));
    let (c, starting) = (o.clone(), o.starting);
    let needs_library = offer.needs_library;
    let w = wb.clone();
    card = card.child(dynamic(move || {
        let busy = starting.get();
        let c = c.clone();
        let mut buttons = vec![widgets::enabled(
            widgets::button("Cancel", None, Kind::Plain, Size::Card)
                .test_id("irkernel-cancel")
                .on_press(move || cancel(&c)),
            !busy,
        )];
        if !needs_library {
            let w = w.clone();
            buttons.push(widgets::enabled(
                widgets::button(
                    if busy { "Starting…" } else { "Install" },
                    None,
                    Kind::Primary,
                    Size::Card,
                )
                .test_id("irkernel-install")
                .on_press(move || install(&w, None)),
                !busy,
            ));
        }
        widgets::dialog_buttons(buttons)
    }));
    let close = o.clone();
    widgets::dialog_of_width(card, 520.0, move || cancel(&close))
}

/// Which of R's libraries IRkernel goes in: each one the user can write
/// to, with Install Here.
fn library_choice(
    wb: &Workbench,
    libraries: Option<Result<Vec<RLibrary>, String>>,
    starting: bool,
) -> View {
    let p = wp();
    let libraries = match libraries {
        None => return view().child(widgets::small("Reading R's libraries…", p.muted)),
        Some(Err(err)) => {
            return view().child(widgets::small(
                format!("Sandhill couldn't read R's libraries: {err}"),
                p.err,
            ));
        }
        Some(Ok(libraries)) => libraries,
    };
    let writable: Vec<RLibrary> = libraries.into_iter().filter(|l| l.writable).collect();
    if writable.is_empty() {
        return view().child(widgets::small(
            "None of this R's libraries can be written to, and Sandhill doesn't create libraries. Make one yourself (for example, set R_LIBS_USER in ~/.Renviron and create that folder), then try again.",
            p.err,
        ));
    }
    let mut v = view()
        .gap(px(look::GAP_6))
        .child(text("Which library should it go in?"));
    for lib in writable {
        let (w, path) = (wb.clone(), lib.path.clone());
        v = v.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(
                    text(lib.path.clone())
                        .flex_1()
                        .min_w(px(0.0))
                        .number_of_lines(1)
                        .text_size(move || px(look::small()))
                        .font_family(look::mono_family),
                )
                .child(widgets::small(
                    format!("{} packages", lib.packages),
                    p.muted,
                ))
                .child(widgets::enabled(
                    widgets::button("Install Here", None, Kind::Primary, Size::Card)
                        .on_press(move || install(&w, Some(path.clone()))),
                    !starting,
                )),
        );
    }
    v
}
