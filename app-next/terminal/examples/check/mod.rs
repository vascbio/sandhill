//! Opt-in checks for the real window, PTY, input and renderer.

use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, ensure};
use nsh_core::prelude::*;
use nsh_platform_macos::{
    objc2::{AnyThread, MainThreadMarker},
    objc2_app_kit::{
        NSApplication, NSBitmapImageFileType, NSBitmapImageRep, NSEvent, NSEventModifierFlags,
        NSEventType, NSScreen,
    },
    objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString},
};
use objc2_core_graphics::{CGWindowImageOption, CGWindowListOption};
use sandhill_next_terminal::{GhosttyTerminal, GhosttyTerminalApi};

use crate::Input;

pub fn start(
    terminal: ComponentRef<GhosttyTerminal>,
    input: mpsc::Sender<Input>,
    dir: PathBuf,
    total: Rc<Cell<usize>>,
) {
    spawn(async move {
        let result = run(terminal, &input, &dir, &total).await;
        match result {
            Ok(()) => tracing::info!(target: "terminal_check", "CHECK COMPLETE"),
            Err(error) => {
                crate::CHECK_FAILED.store(true, std::sync::atomic::Ordering::Relaxed);
                tracing::error!(target: "terminal_check", "{error:#}");
            }
        }
        nsh_core::element::desktop::quit();
    });
}

async fn run(
    terminal: ComponentRef<GhosttyTerminal>,
    input: &mpsc::Sender<Input>,
    dir: &Path,
    total: &Cell<usize>,
) -> Result<()> {
    timer(Duration::from_millis(800)).await;
    let api = terminal
        .api::<GhosttyTerminalApi>()
        .context("no terminal view")?;
    api.focus();
    picture(dir, "00-window-open").await?;
    tracing::info!(target: "terminal_check", bytes = total.get(), "waiting for login shell");
    send(input, "printf '\\n%s\\n' SHELL_READY")?;
    if let Err(error) = wait_for(&api, |screen| marker(screen, "SHELL_READY")).await {
        picture(dir, "01-login-stalled").await?;
        tracing::info!(target: "terminal_check", bytes = total.get(), "login shell stalled");
        return Err(error);
    }
    picture(dir, "01-login-shell").await?;

    let start = Instant::now();
    let before = total.get();
    send(
        input,
        "/usr/bin/time -p /bin/ls -R /usr; printf '\\n%s\\n' LIST_DONE",
    )?;
    let screen = wait_for(&api, |screen| marker(screen, "LIST_DONE")).await?;
    let real = screen
        .lines()
        .rev()
        .find(|line| line.starts_with("real "))
        .unwrap_or("");
    tracing::info!(target: "terminal_check", elapsed_ms = start.elapsed().as_millis(), bytes = total.get() - before, "{real} (single listing)");
    picture(dir, "02-listing-finished").await?;

    tracing::info!(target: "terminal_check", "BEGIN LIST BURST");
    let start = Instant::now();
    let before = total.get();
    send(
        input,
        "/bin/sh -c 'for i in 1 2 3 4 5 6 7 8; do /bin/ls -R /usr; done'; printf '\\n%s\\n' LIST_BURST_DONE",
    )?;
    timer(Duration::from_millis(380)).await;
    picture(dir, "03-listing-burst").await?;
    wait_for(&api, |screen| marker(screen, "LIST_BURST_DONE")).await?;
    tracing::info!(target: "terminal_check", elapsed_ms = start.elapsed().as_millis(), bytes = total.get() - before, "END LIST BURST");

    timer(Duration::from_millis(1200)).await;
    tracing::info!(target: "terminal_check", "BEGIN PROGRESS");
    let start = Instant::now();
    send(
        input,
        r#"/usr/bin/perl -e 'for ($i=0; $i<=960; $i++) { $|=1; $n=int($i/12); printf "\r\033[2K\033[32m[%s%s]\033[0m %3d%% %s", "="x$n, " "x(80-$n), $i/9.6, substr("|/-".chr(92), $i%4, 1); select undef,undef,undef,1/120 } print "\nPROGRESS_DONE\n"'"#,
    )?;
    timer(Duration::from_secs(3)).await;
    picture(dir, "04-progress-redraw").await?;
    wait_for(&api, |screen| marker(screen, "PROGRESS_DONE")).await?;
    tracing::info!(target: "terminal_check", elapsed_ms = start.elapsed().as_millis(), "END PROGRESS");
    picture(dir, "05-progress-finished").await?;

    send(
        input,
        r#"/bin/sh -c 'if command -v htop >/dev/null; then echo HTOP_FOUND; else echo HTOP_ABSENT; fi'"#,
    )?;
    let screen = wait_for(&api, |screen| {
        marker(screen, "HTOP_FOUND") || marker(screen, "HTOP_ABSENT")
    })
    .await?;
    if marker(&screen, "HTOP_FOUND") {
        send(input, "htop")?;
        wait_for(&api, |screen| {
            screen.contains("Swp") && screen.contains("PID")
        })
        .await?;
        picture(dir, "06-htop").await?;
        keys(&[("q", 12, false)]).await?;
        timer(Duration::from_millis(400)).await;
    } else {
        tracing::info!(target: "terminal_check", "htop was not installed on PATH");
    }

    send(
        input,
        "vim -Nu NONE -i NONE -n -c 'set number cursorline laststatus=2' -c 'syntax on' examples/terminal.rs",
    )?;
    wait_for(&api, |screen| {
        screen.contains("A single nsh window") && screen.contains("terminal.rs")
    })
    .await?;
    picture(dir, "07-vim").await?;
    if let Err(error) = fullscreen(dir, "07-vim-fullscreen").await {
        tracing::warn!(target: "terminal_check", "{error:#}");
    }
    keys(&[
        ("\u{f701}", 125, false),
        ("i", 34, false),
        ("X", 7, true),
        ("\u{1b}", 53, false),
    ])
    .await?;
    wait_for(&api, |screen| {
        screen
            .lines()
            .any(|line| line.trim_start().starts_with("2 X"))
    })
    .await?;
    picture(dir, "08-vim-keyboard").await?;
    keys(&[
        (":", 41, true),
        ("q", 12, false),
        ("!", 18, true),
        ("\r", 36, false),
    ])
    .await?;
    wait_for(&api, |screen| screen.contains("PROGRESS_DONE")).await?;
    picture(dir, "09-shell-restored").await?;
    Ok(())
}

fn marker(screen: &str, text: &str) -> bool {
    screen.lines().any(|line| line.trim() == text)
}

fn send(input: &mpsc::Sender<Input>, command: &str) -> Result<()> {
    input
        .send(Input::Bytes(format!("{command}\r").into_bytes()))
        .map_err(|_| anyhow!("login shell disconnected"))
}

async fn wait_for(api: &GhosttyTerminalApi, found: impl Fn(&str) -> bool) -> Result<String> {
    let until = Instant::now() + Duration::from_secs(45);
    loop {
        timer(Duration::from_millis(40)).await;
        let screen = api.screen_text();
        if found(&screen) {
            return Ok(screen);
        }
        ensure!(
            Instant::now() < until,
            "expected output never reached the terminal screen"
        );
    }
}

async fn picture(dir: &Path, name: &str) -> Result<()> {
    // Give AppKit time to present the rows whose text the check just saw.
    next_frame().await;
    next_frame().await;
    let file = dir.join(format!("{name}.png"));
    run_on_main_thread(move || capture(&file))
        .await
        .map_err(|error| anyhow!("could not take window picture: {error:?}"))?
}

fn capture(path: &Path) -> Result<()> {
    let marker = MainThreadMarker::new().context("not on AppKit's thread")?;
    let app = NSApplication::sharedApplication(marker);
    let window = app
        .windows()
        .iter()
        .find(|window| window.isVisible())
        .context("the terminal window is not visible")?;
    // A null rectangle asks for the selected window's own bounds.
    #[allow(deprecated)]
    let image = objc2_core_graphics::CGWindowListCreateImage(
        NSRect::new(
            NSPoint::new(f64::INFINITY, f64::INFINITY),
            NSSize::new(0.0, 0.0),
        ),
        CGWindowListOption::OptionIncludingWindow,
        window.windowNumber() as u32,
        CGWindowImageOption::BestResolution,
    );
    let rep = match image {
        Some(image) => NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &image),
        None => {
            let view = window.contentView().context("the window has no content")?;
            let bounds = view.bounds();
            let rep = view
                .bitmapImageRepForCachingDisplayInRect(bounds)
                .context("could not capture the terminal view")?;
            view.cacheDisplayInRect_toBitmapImageRep(bounds, &rep);
            rep
        }
    };
    // SAFETY: PNG accepts an empty properties dictionary.
    let image = unsafe {
        rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }
    .context("could not encode the terminal picture as PNG")?;
    std::fs::write(path, image.to_vec())?;
    Ok(())
}

async fn fullscreen(dir: &Path, name: &str) -> Result<()> {
    let display = run_on_main_thread(|| -> Result<usize> {
        let marker = MainThreadMarker::new().context("not on AppKit's thread")?;
        let app = NSApplication::sharedApplication(marker);
        let window = app
            .windows()
            .iter()
            .find(|w| w.isVisible())
            .context("the terminal window is not visible")?;
        app.activate();
        window.makeKeyAndOrderFront(None);
        window.orderFrontRegardless();
        let screen = window.screen().context("the window has no screen")?;
        let index = NSScreen::screens(marker)
            .iter()
            .position(|s| s == screen)
            .context("the window's display is unavailable")?;
        Ok(index + 1)
    })
    .await
    .map_err(|error| anyhow!("could not select the terminal's display: {error:?}"))??;
    timer(Duration::from_millis(250)).await;
    let status = std::process::Command::new("/usr/sbin/screencapture")
        .arg("-x")
        .arg(format!("-D{display}"))
        .arg(dir.join(format!("{name}.png")))
        .status()?;
    ensure!(
        status.success(),
        "macOS did not provide a full desktop picture"
    );
    Ok(())
}

/// Gives the example real AppKit key-down and key-up events in its own
/// window, including the arrow and Escape rather than preset VT bytes.
async fn keys(keys: &[(&'static str, u16, bool)]) -> Result<()> {
    for &(characters, code, shift) in keys {
        run_on_main_thread(move || -> Result<()> {
            let marker = MainThreadMarker::new().context("not on AppKit's thread")?;
            let app = NSApplication::sharedApplication(marker);
            let window = app.keyWindow().or_else(|| app.windows().iter().find(|w| w.isVisible()))
                .context("the terminal has no window")?;
            let chars = NSString::from_str(characters);
            let flags = if shift { NSEventModifierFlags::Shift } else { NSEventModifierFlags::empty() };
            for kind in [NSEventType::KeyDown, NSEventType::KeyUp] {
                let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                    kind, NSPoint::new(0.0, 0.0), flags, std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs_f64(),
                    window.windowNumber(), None, &chars, &chars, false, code,
                ).context("could not make a keyboard event")?;
                if window.isKeyWindow() {
                    app.sendEvent(&event);
                } else {
                    window.sendEvent(&event);
                }
            }
            Ok(())
        }).await.map_err(|error| anyhow!("could not send the key: {error:?}"))??;
        timer(Duration::from_millis(90)).await;
    }
    Ok(())
}
