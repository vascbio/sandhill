<!--
Draft of an issue for nsh, not posted. Where it would go:
https://github.com/longbridge/nsh/issues (the `repository` field of the
nsh 0.9.0 crates). Everything below the line is the issue as it would be
posted.
-->

---

# A `dynamic` region that runs twice in one turn remakes all its native views (a scroll view inside jumps back to its start)

## What happens

When a `dynamic(...)` region runs twice before the core applies its
patches (for example, an `on_press` handler writes two signals the region
reads), every native node under the region is released and made new.
A scroll view inside the region comes back at offset 0, and every view in
it gets a new node id.

The same region running once keeps its nodes: the core matches the new
elements to the old ones, and the scroll view keeps its offset. Wrapping
the two writes in `batch` also keeps them, because the region then runs
once.

We hit this in an app with a long page built inside a `dynamic`. Picking a
value in a table on the lower half of the page sent the page back to its
top, because the press handler wrote two signals.

## Reproduction

A crate with only these two files. It runs on nsh-testing's headless
driver, with no window. `cargo test` fails on `press_with_two_writes`.

`Cargo.toml`:

```toml
[package]
name = "nsh-region-repro"
version = "0.1.0"
edition = "2024"
publish = false

[dev-dependencies]
nsh-core = { version = "=0.9.0", default-features = false }
nsh-engine = { version = "=0.9.0", default-features = false }
nsh-testing = { version = "=0.9.0", default-features = false }
```

`src/lib.rs`:

```rust
//! nsh 0.9.0: a `dynamic` region that runs twice in one turn makes all its
//! nodes again, so a scroll view inside it goes back to its start.

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use nsh_core::{element::Root, prelude::*};
    use nsh_engine::EngineConfig;
    use nsh_testing::{Headless, windowed_root};

    /// 100 rows in a scroll view, all made by one `dynamic` that reads two
    /// signals. Pressing a row marks it; `write` is how the press writes.
    fn rows(write: fn(Signal<u32>, Signal<String>, u32)) -> impl IntoElement {
        let picked = signal(0u32);
        let note = signal(String::new());
        view().flex_1().child(dynamic(move || {
            let (p, _) = (picked.get(), note.get());
            scroll()
                .test_id("rows")
                .flex_1()
                .children((0..100u32).map(move |i| {
                    let label = if i == p {
                        format!("Row {i} ✓")
                    } else {
                        format!("Row {i}")
                    };
                    view()
                        .test_id(&format!("row-{i}"))
                        .h(px(40.0))
                        .on_press(move || write(picked, note, i))
                        .child(text(label))
                }))
        }))
    }

    /// The press writes one signal: the region runs once.
    #[component]
    fn OneWrite() -> impl IntoElement {
        rows(|picked, _, i| picked.set(i))
    }

    /// The press writes both signals: the region runs twice in one turn.
    #[component]
    fn TwoWrites() -> impl IntoElement {
        rows(|picked, note, i| {
            picked.set(i);
            note.set(format!("row {i}"));
        })
    }

    /// The same two writes in `batch`: the region runs once.
    #[component]
    fn TwoWritesInBatch() -> impl IntoElement {
        rows(|picked, note, i| {
            batch(|| {
                picked.set(i);
                note.set(format!("row {i}"));
            })
        })
    }

    /// Scrolls 1000 points down and presses row 30. Returns whether the
    /// scroll view and row 30 are the same nodes as before the press, and
    /// whether the scroll view can still scroll back (it says where it is
    /// when it can't).
    fn press_after_scrolling(root: Root) -> (bool, bool, Result<(), String>) {
        let mut config = EngineConfig::new(root);
        config.viewport = nsh_core::geometry::size(px(400.0), px(300.0));
        let mut app = Headless::start(config).unwrap();
        app.wait_for_within("Row 0 ✓", Duration::from_secs(5))
            .unwrap();
        app.scroll("id:rows", px(1000.0)).unwrap();
        let scroll_before = app.screen().id("id:rows").unwrap();
        let row_before = app.screen().id("id:row-30").unwrap();
        app.press("id:row-30").unwrap();
        app.wait_for("Row 30 ✓").unwrap();
        let same_scroll = app.screen().id("id:rows").unwrap() == scroll_before;
        let same_row = app.screen().id("id:row-30").unwrap() == row_before;
        (same_scroll, same_row, app.scroll("id:rows", px(-10.0)))
    }

    #[test]
    fn press_with_one_write() {
        let (scroll, row, back) = press_after_scrolling(windowed_root::<OneWrite>());
        println!("one write: same scroll view {scroll}, same row {row}, scroll back {back:?}");
        assert!(scroll && row && back.is_ok());
    }

    #[test]
    fn press_with_two_writes_in_batch() {
        let (scroll, row, back) = press_after_scrolling(windowed_root::<TwoWritesInBatch>());
        println!("two writes in batch: same scroll view {scroll}, same row {row}, scroll back {back:?}");
        assert!(scroll && row && back.is_ok());
    }

    /// Fails on nsh 0.9.0.
    #[test]
    fn press_with_two_writes() {
        let (scroll, row, back) = press_after_scrolling(windowed_root::<TwoWrites>());
        println!("two writes: same scroll view {scroll}, same row {row}, scroll back {back:?}");
        assert!(scroll && row && back.is_ok());
    }
}
```

`cargo test -- --test-threads=1 --nocapture` prints:

```text
one write: same scroll view true, same row true, scroll back Ok(())
two writes: same scroll view false, same row false, scroll back Err("`id:rows` cannot scroll by -10: it is at 0 of 3700")
two writes in batch: same scroll view true, same row true, scroll back Ok(())

test result: FAILED. 2 passed; 1 failed
```

We first saw it in a macOS window. The headless driver shows the same:
after the double run, the scroll view is a new node at offset 0.

## What I expected

That a region running twice in one turn ends the same as one run with the
final values: the last run's elements matched to the nodes on screen, and
the scroll view still 1000 points down, as with one write or with `batch`.

## Where it seems to come from

We read nsh-core 0.9.0's code, so please correct us if this is wrong:

- `element/flow.rs`, `Region::Dynamic` in `Region::bind` (line 117): each
  run makes a new owner with `run_owner` (line 98), and a later run
  disposes the earlier run's owner (`cleanup(move || owner.dispose())`,
  line 100). Both runs still queue a `Patch::Region` (`core/views.rs`,
  line 451).
- `core/views.rs`, `reconcile_region` (line 768): the first patch's
  elements are filtered by `RegionElement::applies` (line 804). Their owner
  has been disposed, so nothing passes, and `match_children` (line 811) gets
  an empty list and releases every old node. The second patch then has no
  old nodes to match, so everything is made new.

The doc comment on `RegionElement::applies` (`element/flow.rs`, line 84)
already says that a listener can queue both runs. Skipping the stale run
is right, but reconciling it as an empty list loses the nodes.

One possible fix, only as a suggestion: when a region's patch has no
element that still applies, and a later patch for the same region is
queued in the same batch, skip the earlier patch instead of reconciling
it to empty. Another would be to keep only the last `Patch::Region` per
region when the batch is applied.

## Versions

- nsh-core, nsh-engine and nsh-testing 0.9.0 from crates.io, default
  features off.
- rustc 1.100.0 (0ef1bc386 2026-11-09).
- macOS on Apple silicon. The reproduction uses the headless driver only.

## How we worked around it

- We wrap a handler's signal writes in `batch(|| ...)`, so a region reads
  them in one run.
- We build the long page's `scroll()` once, outside the `dynamic`, and put
  only the page's contents inside the region. Then even a region that is
  remade does not reset the scroll offset.
