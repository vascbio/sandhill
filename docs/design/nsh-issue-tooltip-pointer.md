<!--
Unposted draft for the nsh issue tracker at
https://github.com/longbridge/nsh/issues. The issue starts below the rule.
Not needed since nsh 0.11.0 (2026-12-25), which sets the panel's mouse
handling before it shows; kept as history.
-->

---

# A macOS tooltip popup's shadow takes the pointer and triggers repeated mouse exits and enters, making the tooltip and cursor flicker

## What happens

When the pointer rests near the top edge of a button, its tooltip can
appear and disappear repeatedly. The cursor flickers with it even while
the pointer stays in the same place. The button receives alternating
mouse leave and enter events.

The pointer was inside the button and outside the tooltip's visible
bubble. When the tooltip appeared, its child panel's frame covered the
pointer and `ignoresMouseEvents()` was `false`. Replaying the parent
window's mouse exit at that point dismissed the tooltip. Entering again
at the same coordinates opened another panel.

## Reproduction

Create a standalone Rust package on macOS with these two files. Run
`cargo run`, place the pointer one or two points inside the top edge of
the **Copy** button, and hold it still through the tooltip delay. Watch
the tooltip and cursor and check the terminal for alternating `enter`
and `leave` messages. The tooltip should appear once and stay visible
until the pointer actually leaves the button.

`Cargo.toml`

```toml
[package]
name = "nsh-tooltip-pointer-repro"
version = "0.1.0"
edition = "2024"
publish = false

[dependencies]
nsh-core = { version = "=0.9.0", default-features = false }
nsh-platform-macos = { version = "=0.9.0", default-features = false }
```

`src/main.rs`

```rust
use nsh_core::{
    element::{Root, desktop},
    prelude::*,
};
use nsh_platform_macos::{AppOptions, AppSource, run_app};

#[component]
fn App() -> impl IntoElement {
    let window = desktop::window()
        .id("tooltip-pointer")
        .title("Tooltip pointer reproduction")
        .default_size(size(px(360.0), px(240.0)))
        .content(example);
    match desktop::displays()
        .into_iter()
        .find(|display| display.primary)
    {
        Some(primary) => window.display(primary.id),
        None => window,
    }
}

fn example() -> impl IntoElement {
    let tip = view()
        .bg(white())
        .rounded(px(6.0))
        .px(px(8.0))
        .py(px(4.0))
        .shadow_2xl()
        .child(text("Copy the item").text_color(black()))
        .into_element();

    view().size_full().bg(rgb(0xf0f0f0)).child(
        view()
            .absolute()
            .top(px(88.0))
            .right(px(24.0))
            .w(px(118.0))
            .h(px(28.0))
            .items_center()
            .justify_center()
            .rounded(px(6.0))
            .bg(rgb(0xd8d8d8))
            .cursor(Cursor::Pointer)
            .role(AccessibilityRole::Button)
            .on_press(|| {})
            .on_mouse_enter(|_: &MouseEvent| eprintln!("enter"))
            .on_mouse_leave(|_: &MouseEvent| eprintln!("leave"))
            .child(text("Copy").text_color(black()))
            .tooltip(tip),
    )
}

fn main() -> std::process::ExitCode {
    run_app(
        AppSource::Rust(Root::of::<App>()),
        AppOptions {
            title: "Tooltip pointer reproduction".into(),
            ..Default::default()
        },
    )
}
```

## Observed

I ran the standalone example above with `cargo run --offline`. Both
runs used local nsh 0.9.0 sources. The first used the original macOS
popup code, and the second used the pointer handling change below.

On a locked macOS session, I sent events only to the example process.
The probe held the same point 1.5 points inside the top edge of the
button for five seconds in each run. It replayed a mouse exit only
when a mouse-enabled child panel covered that point, then replayed
entry at the same coordinates when the panel closed.

| macOS popup code | Mouse enters | Mouse leaves | Tooltip appearances | Tooltip dismissals |
| --- | ---: | ---: | ---: | ---: |
| Original | 18 | 18 | 18 | 18 |
| Patched | 1 | 0 | 1 | 0 |

The patched tooltip was still visible at the end of the hold.

## Where it comes from

- In nsh-core 0.9.0, `.tooltip(AnyElement)` wraps the content in a hint
  overlay with `PointerEvents::None`. On macOS, `popup.rs` draws it in
  a child `NSPanel`. `place` expands the panel beyond the overlay's
  frame to make room for its shadow and motion. [Hint builder](https://github.com/longbridge/nsh/blob/v0.9.0/crates/nsh-core/src/element/builder.rs#L1888) [Panel placement](https://github.com/longbridge/nsh/blob/v0.9.0/crates/nsh-platform-macos/src/popup.rs#L275)
- `open` calls `place` and orders the panel above its owner before
  setting any mouse pass-through policy. The event monitors call
  `follow` on subsequent mouse moves or releases. `takes_pointer`
  checks the overlay's frame and does not read its `pointer_events`
  property. The initial panel can therefore take the pointer over its
  transparent shadow margin, and a later update can also enable input
  over the body of a passive tooltip. [Panel creation](https://github.com/longbridge/nsh/blob/v0.9.0/crates/nsh-platform-macos/src/popup.rs#L181) [Pointer routing](https://github.com/longbridge/nsh/blob/v0.9.0/crates/nsh-platform-macos/src/popup.rs#L547)
- AppKit's `MouseExited` event clears hover in the owner window. The
  tooltip closes and the pointer is back over the button, so the hint
  opens again and the sequence can repeat. [Mouse exit handler](https://github.com/longbridge/nsh/blob/v0.9.0/crates/nsh-platform-macos/src/input.rs#L1319)

The same ordering and frame-only pointer check are present in the
macOS popup code on `main` at `8318f695f7`. Windows already honors
`PointerEvents::None` in its own popup hit test. [macOS code on main](https://github.com/longbridge/nsh/blob/8318f695f718b1e51f2a6c310f0cddf74b200c10/crates/nsh-platform-macos/src/popup.rs) [Windows PR #5996](https://github.com/longbridge/nsh/pull/5996)

## Suggested fix

In our vendored macOS backend, we set `ignoresMouseEvents` from the
current pointer location after `place` and before attaching or showing
the child panel. The initial check and `follow` both use the same rule.
A panel with `PointerEvents::None` always passes the pointer through.
An interactive panel takes it within its overlay's frame, with its
shadow margin passing it through. After this change, the same pointer
position kept the original tooltip visible until the pointer left.

## Versions

- nsh-core and nsh-platform-macos 0.9.0 on the AppKit backend.
- macOS 27.2.1 (26B131) on Apple silicon.
