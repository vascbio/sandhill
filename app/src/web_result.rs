//! A web page that a run left, under its cell of a notebook or its chunk of
//! a Quarto page, and the way back to it once a link in it was followed: the
//! link opens in the same box, and Back to Result makes the page again from
//! what the run left. Nothing runs.

use std::cell::OnceCell;
use std::rc::Rc;

use nsh_core::prelude::*;

/// Where the reader is in a result's box.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    /// A link was followed: the box shows another page.
    away: Signal<bool>,
    /// How often they went back to the result.
    backs: Signal<u32>,
}

/// Whether the page at `now` is another than `result`, not a place in it.
pub(crate) fn is_another(result: &str, now: &str) -> bool {
    let page = |address: &str| address.split('#').next().map(str::to_owned);
    page(result) != page(now)
}

impl Place {
    /// At the result.
    pub fn new() -> Place {
        Place {
            away: signal(false),
            backs: signal(0),
        }
    }

    /// The box shows the result again.
    pub fn at_result(self) {
        self.away.set(false);
    }

    /// The result: its HTML, or with `by_address` its address. `loaded` hears
    /// each time a page has loaded in its box, `ended` why it is not alive.
    pub fn page(
        self,
        by_address: bool,
        source: String,
        loaded: impl Fn() + Clone + 'static,
        ended: impl Fn(String) + Clone + 'static,
    ) -> impl IntoElement {
        // Another web view for each way back: one that stays loads nothing
        // again, as its source is the same.
        let backs = move || vec![self.backs.get()];
        each(
            backs,
            |n| *n,
            move |_, _| {
                let (source, loaded, ended) = (source.clone(), loaded.clone(), ended.clone());
                // The result's own address, once it has loaded.
                let result = Rc::new(OnceCell::<String>::new());
                let of = result.clone();
                let loaded = move |now: &WebNavigation| {
                    let result = of.get_or_init(|| now.url.clone());
                    self.away.set(is_another(result, &now.url));
                    loaded();
                };
                crate::cells::web_page(by_address, loaded, move || source.clone())
                    // Another page shows before all of it has come, and may never.
                    .on_load_start(move |now: &WebNavigation| {
                        if result.get().is_some_and(|r| is_another(r, &now.url)) {
                            self.away.set(true);
                        }
                    })
                    // The Mac needed its memory, or it crashed.
                    .on_process_terminated(move |_: &str| ended("The page stopped.".into()))
            },
        )
    }

    /// Back to Result, once a link was followed.
    pub fn back(self) -> impl IntoElement {
        dynamic(move || {
            self.away.get().then(|| {
                crate::viewers::bar_button(Some("previous"), "Back to Result")
                    .test_id("result-back")
                    .on_press(move || {
                        batch(|| {
                            self.away.set(false);
                            self.backs.update(|n| *n += 1);
                        });
                    })
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::is_another;

    #[test]
    fn a_followed_link_leaves_the_result() {
        // As the HTML itself, and as a file the daemon serves.
        let served = "http://127.0.0.1:8790/pages/a1/umap.html";
        for (result, now, another) in [
            (
                "about:blank",
                "https://www.ncbi.nlm.nih.gov/gene/7157",
                true,
            ),
            ("about:blank", "about:blank", false),
            ("about:blank", "about:blank#markers", false),
            (
                served,
                "http://127.0.0.1:8790/pages/a1/umap.html#cd3e",
                false,
            ),
            (served, "http://127.0.0.1:8790/pages/a1/genes.html", true),
            (
                served,
                "http://127.0.0.1:8790/pages/a1/umap.html?cluster=2",
                true,
            ),
        ] {
            assert_eq!(is_another(result, now), another, "{result} -> {now}");
        }
    }
}
