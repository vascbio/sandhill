//! The screen of the Sandhill window used last: a new Sandhill window (the
//! main window, Welcome, a Data Explorer of its own) opens there, as today's
//! `Windows.display` (Juanjose, 2026-11-22: with two monitors the main window
//! opened on the other one).

use std::cell::Cell;
use std::rc::Rc;

use nsh_core::desktop::{Display, DisplayId, WindowAttributes};
use nsh_core::element::desktop::{self, WindowRef};
use nsh_core::prelude::*;
use nsh_platform_macos::objc2_app_kit::{NSView, NSWindowStyleMask};
use nsh_platform_macos::objc2_foundation::NSRect;
use nsh_platform_macos::{Components, NativeComponent};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{ClassType, MainThreadMarker, MainThreadOnly, define_class, msg_send};

const TITLE_DRAG: &str = "sandhill-title-drag";

thread_local! {
    static LAST: Cell<Option<DisplayId>> = const { Cell::new(None) };
}

/// Notes `window`'s screen whenever it is used (comes to the front, or is
/// moved to another screen while in front).
pub fn follow(window: &WindowRef) {
    let window = window.clone();
    // The first report can already be focused. Watch the whole state so
    // that report counts too, and a hidden or background window cannot
    // replace the screen of the window in use.
    effect(move || {
        if let Some(state) = window.state()
            && state.visible
            && state.focused
            && let Some(display) = state.display
        {
            LAST.set(Some(display));
        }
    });
}

/// `window` opening on the screen used last, else the primary screen. A
/// notch of an ordinary mouse's wheel glides in it, as far as it jumped
/// before (Juanjose, 2026-12-30, Q1717); not with the Mac's Reduce Motion.
pub fn place(window: desktop::Window) -> desktop::Window {
    let mut glides = WindowAttributes::default();
    glides.smooth_wheel = Some(true);
    let window = window.attributes(glides);
    match preferred() {
        Some(display) => window.display(display.id),
        None => window,
    }
}

/// The screen used last while it is connected, else the primary screen.
pub fn preferred() -> Option<Display> {
    let displays = desktop::displays();
    LAST.get()
        .and_then(|last| displays.iter().find(|d| d.id == last))
        .or_else(|| displays.first())
        .cloned()
}

/// Marks the main and Welcome windows as owning their title-bar drag.
pub(crate) fn title_drag_owner() -> impl IntoElement {
    native(TITLE_DRAG).absolute().w(px(0.0)).h(px(0.0))
}

pub(crate) fn register(components: &Components) {
    components.register(
        TITLE_DRAG,
        Rc::new(|_| {
            let mtm = MainThreadMarker::new().expect("native components mount on the main thread");
            Box::new(DragOwner(DragMarker::new(mtm).into_super()))
        }),
    );
}

struct DragOwner(Retained<NSView>);

impl NativeComponent for DragOwner {
    fn view(&self) -> Retained<NSView> {
        self.0.clone()
    }

    fn set_prop(&mut self, _: &str, _: Option<&serde_json::Value>) {}
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "SandhillDragMarker"]
    struct DragMarker;

    impl DragMarker {
        #[unsafe(method(viewDidMoveToWindow))]
        fn moved_to_window(&self) {
            // SAFETY: NSView's lifecycle method, on the main thread.
            let _: () = unsafe { msg_send![super(self), viewDidMoveToWindow] };
            let Some(window) = self.window() else { return };
            let Some(content) = window.contentView() else { return };
            if window.styleMask().contains(NSWindowStyleMask::FullSizeContentView)
                && content.class() == NSView::class()
            {
                // SAFETY: nsh's container is a plain NSView. The subclass
                // adds no storage and is installed on the main thread only.
                unsafe { AnyObject::set_class(&content, AppTitlebarContent::class()) };
            }
        }
    }
);

impl DragMarker {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let marker = Self::alloc(mtm).set_ivars(());
        // SAFETY: NSView's initializer, called on the main thread.
        unsafe { msg_send![super(marker), initWithFrame: NSRect::ZERO] }
    }
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "SandhillAppTitlebarContent"]
    struct AppTitlebarContent;

    impl AppTitlebarContent {
        // The same AppKit hook as GPUI's app_owns_titlebar_drag. NSH
        // already starts the system drag on the first move in windowDrag
        // regions. Claim the content under the hidden bar so AppKit does
        // not start a second drag when the pointer crosses screens.
        #[unsafe(method(_opaqueRectForWindowMoveWhenInTitlebar))]
        fn app_owned_titlebar(&self) -> NSRect {
            self.bounds()
        }
    }
);
