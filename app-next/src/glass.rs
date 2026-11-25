//! The window's glass as today's: the Mac's blur of what is behind the
//! window with its tint and its colour boost taken out, so only the blur is
//! left, and the `wall` colour over it.
//!
//! A port of what the GPUI app's window does (`gpui-pre-macos`'s
//! `BlurredView`, Sandhill's stack): an `NSVisualEffectView` of the
//! `UnderWindowBackground` material, behind the window, always active,
//! under every other view, whose layers are edited each time AppKit may
//! have made them again:
//!
//! - every layer's background colour is cleared;
//! - the `CAChameleonLayer` (the desktop's tint) is hidden;
//! - the filter whose description says "Saturat" (the colour boost) is
//!   taken off.
//!
//! nsh's own backdrop is an `NSVisualEffectView` it does not let the app
//! edit, so this view stands in for it.

use nsh_platform_macos::objc2_app_kit::{
    NSApplication, NSAutoresizingMaskOptions, NSColor, NSView, NSVisualEffectBlendingMode,
    NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindowOrderingMode,
};
use nsh_platform_macos::objc2_foundation::{NSArray, NSPoint, NSRange, NSString};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};

define_class!(
    /// The window's blur, stripped to the blur alone; it never takes
    /// input.
    #[unsafe(super(NSVisualEffectView, NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "SandhillGlass"]
    struct Glass;

    impl Glass {
        #[unsafe(method(updateLayer))]
        fn update_layer(&self) {
            // SAFETY: NSVisualEffectView's `updateLayer`, on the main thread.
            let _: () = unsafe { msg_send![super(self), updateLayer] };
            self.strip();
        }

        #[unsafe(method(layout))]
        fn layout(&self) {
            // SAFETY: NSView's `layout`, on the main thread.
            let _: () = unsafe { msg_send![super(self), layout] };
            self.strip();
        }

        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn appearance_changed(&self) {
            // SAFETY: NSView's method of that name, on the main thread.
            let _: () = unsafe { msg_send![super(self), viewDidChangeEffectiveAppearance] };
            self.strip();
        }

        #[unsafe(method(viewDidMoveToWindow))]
        fn moved_to_window(&self) {
            // SAFETY: NSView's method of that name, on the main thread.
            let _: () = unsafe { msg_send![super(self), viewDidMoveToWindow] };
            self.strip();
        }

        /// The blur is decoration: the app's views above it take the event.
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> Option<Retained<NSView>> {
            None
        }
    }
);

impl Glass {
    fn new(
        mtm: MainThreadMarker,
        frame: nsh_platform_macos::objc2_foundation::NSRect,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: NSView's `initWithFrame:`, on an allocated view.
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        // A window-background material, whose tint and colour boost
        // `strip` takes out (`Selection`, used before in GPUI, has no
        // backdrop layer on macOS 27).
        view.setMaterial(NSVisualEffectMaterial::UnderWindowBackground);
        view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        view.setState(NSVisualEffectState::Active);
        view
    }

    fn strip(&self) {
        // SAFETY: the view's own layer, on the main thread.
        let layer: *mut AnyObject = unsafe { msg_send![self, layer] };
        if !layer.is_null() {
            // SAFETY: a live CALayer.
            unsafe { strip_layer(layer) };
        }
    }
}

/// `remove_layer_background` of the GPUI app's window, as it is.
///
/// # Safety
///
/// `layer` is a live `CALayer`, and this runs on the main thread.
unsafe fn strip_layer(layer: *mut AnyObject) {
    unsafe {
        let _: () = msg_send![layer, setBackgroundColor: None::<&objc2_core_graphics::CGColor>];
        let class_name: Retained<NSString> = msg_send![layer, className];
        if class_name.to_string() == "CAChameleonLayer" {
            // The desktop's tint.
            let _: () = msg_send![layer, setHidden: Bool::YES];
            return;
        }
        let filters: Option<Retained<NSArray<AnyObject>>> = msg_send![layer, filters];
        if let Some(filters) = filters {
            // The colour boost: today a `CAFilter` named "colorSaturate";
            // as a `CIFilter` its description would still say
            // "inputSaturation".
            let count = filters.count();
            for i in 0..count {
                let filter = filters.objectAtIndex(i);
                let description: Retained<NSString> = msg_send![&*filter, description];
                if !description.to_string().contains("Saturat") {
                    continue;
                }
                let indices: Retained<AnyObject> =
                    msg_send![objc2::class!(NSMutableIndexSet), indexSet];
                let _: () = msg_send![&*indices, addIndexesInRange: NSRange::new(0, count)];
                let _: () = msg_send![&*indices, removeIndex: i];
                let kept: Retained<NSArray<AnyObject>> =
                    msg_send![&*filters, objectsAtIndexes: &*indices];
                let _: () = msg_send![layer, setFilters: &*kept];
                break;
            }
        }
        let sublayers: Option<Retained<NSArray<AnyObject>>> = msg_send![layer, sublayers];
        if let Some(sublayers) = sublayers {
            for sub in sublayers.iter() {
                strip_layer(Retained::as_ptr(&sub) as *mut AnyObject);
            }
        }
    }
}

/// Puts the glass behind every window of the app that has none yet, and
/// makes those windows see-through. Main thread only; a no-op elsewhere.
pub fn install() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    for window in NSApplication::sharedApplication(mtm).windows().iter() {
        let Some(content) = window.contentView() else {
            continue;
        };
        let names: Vec<String> = content
            .subviews()
            .iter()
            .map(|v| v.class().name().to_str().unwrap_or("").to_string())
            .collect();
        // Only nsh's own windows (with its root view), once each.
        if !names.iter().any(|n| n == "NshView") || names.iter().any(|n| n == "SandhillGlass") {
            continue;
        }
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        let glass = Glass::new(mtm, content.bounds());
        glass.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        // Under every other view.
        content.addSubview_positioned_relativeTo(&glass, NSWindowOrderingMode::Below, None);
    }
}

/// Glass on or off in every nsh window at once (General's Glass, as
/// today's app applies it without a restart): the blur shown or hidden,
/// the window see-through or opaque. The colours over it follow by
/// themselves (`look::wall`, `look::glass_surface`).
pub fn apply(on: bool) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    if on {
        install();
    }
    for window in NSApplication::sharedApplication(mtm).windows().iter() {
        let Some(content) = window.contentView() else {
            continue;
        };
        let mut nsh = false;
        for view in content.subviews().iter() {
            let name = view.class().name().to_str().unwrap_or("");
            if name == "SandhillGlass" {
                view.setHidden(!on);
            }
            nsh |= name == "NshView";
        }
        if !nsh {
            continue;
        }
        window.setOpaque(!on);
        if on {
            window.setBackgroundColor(Some(&NSColor::clearColor()));
        } else {
            window.setBackgroundColor(Some(&NSColor::windowBackgroundColor()));
        }
    }
}

/// Follows General's Glass in every window: run once from the app's root.
pub fn follow_setting() {
    use nsh_core::prelude::*;
    let last = std::rc::Rc::new(std::cell::Cell::new(crate::look::glass_on()));
    effect(move || {
        let on = crate::look::glass_on();
        if on != last.replace(on) {
            spawn(async move {
                let _ = run_on_main_thread(move || apply(on)).await;
            });
        }
    });
}

/// Installs the glass on the windows open now and on one about to open:
/// tried a few times, as an nsh window is made a moment after its root.
pub fn follow() {
    if !crate::look::glass_on() {
        return;
    }
    nsh_core::prelude::spawn(async {
        for wait in [0u64, 50, 200, 600] {
            nsh_core::prelude::timer(std::time::Duration::from_millis(wait)).await;
            let _ = nsh_core::prelude::run_on_main_thread(install).await;
        }
    });
}

/// For checks: each window's content view's subviews, and the glass's
/// layers with their filters and whether they are hidden.
pub fn describe() -> String {
    let Some(mtm) = MainThreadMarker::new() else {
        return String::new();
    };
    let mut out = Vec::new();
    for window in NSApplication::sharedApplication(mtm).windows().iter() {
        let Some(content) = window.contentView() else {
            continue;
        };
        for view in content.subviews().iter() {
            let name = view.class().name().to_str().unwrap_or("?").to_string();
            out.push(if view.isHidden() {
                format!("{name} (hidden)")
            } else {
                name.clone()
            });
            if name == "SandhillGlass" {
                // SAFETY: the view's layer, on the main thread.
                let layer: *mut AnyObject = unsafe { msg_send![&*view, layer] };
                if !layer.is_null() {
                    // SAFETY: a live CALayer.
                    unsafe { layers(layer, 1, &mut out) };
                }
            }
        }
    }
    out.join(" | ")
}

/// # Safety
///
/// `layer` is a live `CALayer`, on the main thread.
unsafe fn layers(layer: *mut AnyObject, depth: usize, out: &mut Vec<String>) {
    unsafe {
        let class_name: Retained<NSString> = msg_send![layer, className];
        let hidden: Bool = msg_send![layer, isHidden];
        let filters: Option<Retained<NSArray<AnyObject>>> = msg_send![layer, filters];
        let names: Vec<String> = filters
            .map(|f| {
                f.iter()
                    .map(|f| {
                        let d: Retained<NSString> = msg_send![&*f, description];
                        d.to_string().chars().take(40).collect()
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.push(format!(
            "{}{}{} {:?}",
            "  ".repeat(depth),
            class_name,
            if hidden.as_bool() { " (hidden)" } else { "" },
            names
        ));
        let sublayers: Option<Retained<NSArray<AnyObject>>> = msg_send![layer, sublayers];
        if let Some(sublayers) = sublayers {
            for sub in sublayers.iter() {
                layers(Retained::as_ptr(&sub) as *mut AnyObject, depth + 1, out);
            }
        }
    }
}
