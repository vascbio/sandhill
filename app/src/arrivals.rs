//! What the daemon sends, taken in turns with the window. One event at a
//! time, each drawn before the next, the window neither drew nor heard a
//! press while they came faster than it drew them: an agent's reports held
//! it still on a slow Mac until they stopped, and a loop that printed
//! without end left no press on Stop heard on any (2026-12-27).

use std::time::{Duration, Instant};

use nsh_core::prelude::*;
use tokio::sync::mpsc::UnboundedReceiver;

/// How long events are taken together: half a display frame.
const TOGETHER: Duration = Duration::from_millis(8);

/// Gives `take` each event in the order they came, until they end or it
/// says `false`. Those that wait already are taken together, then `show` is
/// called and they are drawn once; when more came meanwhile, the window has
/// its turn first.
pub(crate) async fn take_turns<T>(
    events: &mut UnboundedReceiver<T>,
    mut take: impl FnMut(T) -> bool,
    mut show: impl FnMut(),
) {
    while let Some(first) = events.recv().await {
        // The Mac's own time: a test can hold the app's still.
        let began = Instant::now();
        let more = batch(|| {
            let mut next = Some(first);
            while let Some(event) = next {
                if !take(event) {
                    return false;
                }
                if began.elapsed() >= TOGETHER {
                    break;
                }
                next = events.try_recv().ok();
            }
            show();
            true
        });
        if !more {
            return;
        }
        if !events.is_empty() {
            // Not zero: a timer already due gives no turn.
            timer(Duration::from_millis(1)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// How long the events go on if no press ends them.
    const LONGEST: Duration = Duration::from_secs(20);

    /// Events that never let up: each one taken sends the next, until Stop
    /// is pressed.
    #[component]
    fn Busy() -> impl IntoElement {
        let (taken, stopped) = (signal(0_u32), signal(false));
        let late = signal(false);
        view()
            .child(
                text("Start")
                    .on_press(move || {
                        let (send, mut events) = tokio::sync::mpsc::unbounded_channel();
                        let began = Instant::now();
                        for n in 0..3 {
                            send.send(n).unwrap();
                        }
                        spawn(async move {
                            let mut next = 0;
                            let latest = Cell::new(0);
                            let take = |n| {
                                assert_eq!(n, next, "out of order");
                                next = n + 1;
                                latest.set(next);
                                if began.elapsed() > LONGEST {
                                    late.set(true);
                                } else if !stopped.get_untracked() {
                                    send.send(n + 3).unwrap();
                                }
                                // The last of those that wait ends it.
                                !(late.get_untracked() || stopped.get_untracked())
                            };
                            take_turns(&mut events, take, || taken.set(latest.get())).await;
                        });
                    })
                    .test_id("start"),
            )
            .child(
                text("Stop")
                    .on_press(move || stopped.set(true))
                    .test_id("stop"),
            )
            .child(text(move || format!("{} taken", taken.get())))
            .child(text(move || match (stopped.get(), late.get()) {
                (_, true) => "The window had no turn",
                (true, false) => "Stopped as they came",
                (false, false) => "",
            }))
    }

    #[test]
    fn the_window_draws_and_hears_a_press_as_events_never_let_up() {
        let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Busy>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(400.0), px(300.0));
        let mut app = nsh_testing::Headless::start(config).unwrap();
        let wait = LONGEST * 2;
        app.wait_for_within("id:start", wait).unwrap();
        app.press("id:start").unwrap();
        app.wait_for_within("text:/^[1-9][0-9]* taken$/", wait)
            .unwrap();
        app.press("id:stop").unwrap();
        app.wait_for_within(
            "text:/^(Stopped as they came|The window had no turn)$/",
            wait,
        )
        .unwrap();
        assert!(
            app.shows("Stopped as they came"),
            "{:?}",
            app.screen().texts()
        );
    }
}
