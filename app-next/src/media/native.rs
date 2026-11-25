//! The preview view: Apple's PDFKit for PDFs, an AppKit image view in a
//! scroll view for pictures, as an nsh native component
//! (`sandhill-preview`). A port of `app/src/editor/media/native.rs`: the
//! same views, fit and zoom, page turning and hand tool; nsh places it
//! in the editor pane, so it no longer has to be clipped by hand.
//!
//! Props: `file` (the cached copy's path), `pdf`, `zoom` (`null` fits),
//! `page` (from 0), `hand`, `dark`, and `id`, under which [`state`] reports
//! the pages, the page shown and the scale for the toolbar.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use anyhow::{Context as _, Result, anyhow, ensure};
use nsh_platform_macos::objc2_app_kit::NSView;
use nsh_platform_macos::objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use nsh_platform_macos::{ComponentContext, NativeComponent};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use serde_json::Value;

#[link(name = "PDFKit", kind = "framework")]
unsafe extern "C" {}

/// The component's name.
pub const NAME: &str = "sandhill-preview";

fn class(name: &'static std::ffi::CStr) -> Result<&'static AnyClass> {
    AnyClass::get(name).ok_or_else(|| {
        anyhow!(
            "system media decoder is unavailable: {}",
            name.to_string_lossy()
        )
    })
}

/// # Safety
///
/// `name` is an `NSView` class; on the main thread.
unsafe fn view(name: &'static std::ffi::CStr) -> Result<Retained<AnyObject>> {
    let allocated: Allocated<AnyObject> = unsafe { msg_send![class(name)?, alloc] };
    let initialized: Option<Retained<AnyObject>> =
        unsafe { msg_send![allocated, initWithFrame: NSRect::ZERO] };
    initialized.context("the system could not create the preview view")
}

#[derive(Default)]
struct HandIvars {
    /// Window coordinates remain stable while the clip view scrolls.
    last: Cell<Option<NSPoint>>,
}

define_class!(
    // SAFETY: This transparent NSView only handles pointing events and cursor
    // rects. Its ivars and AppKit calls stay on the main thread.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = HandIvars]
    #[name = "SandhillPreviewHand"]
    struct HandView;

    unsafe impl NSObjectProtocol for HandView {}

    impl HandView {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&AnyObject>) -> bool {
            true
        }

        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            unsafe {
                let bounds: NSRect = msg_send![self, bounds];
                let _: () = msg_send![self, addCursorRect: bounds, cursor: &*self.cursor()];
            }
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &AnyObject) {
            let point: NSPoint = unsafe { msg_send![event, locationInWindow] };
            self.ivars().last.set(Some(point));
            self.update_cursor();
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &AnyObject) {
            let point: NSPoint = unsafe { msg_send![event, locationInWindow] };
            let Some(previous) = self.ivars().last.replace(Some(point)) else {
                return;
            };
            self.update_cursor();
            unsafe {
                let root: Option<Retained<AnyObject>> = msg_send![self, superview];
                let Some(root) = root else { return };
                // Both PDFView and NSScrollView expose their document view.
                // Resolve this on each drag because PDFKit can replace its
                // document hierarchy when changing pages or display layout.
                let document: Option<Retained<AnyObject>> = msg_send![&*root, documentView];
                let Some(document) = document else { return };
                let scroll: Option<Retained<AnyObject>> =
                    msg_send![&*document, enclosingScrollView];
                let Some(scroll) = scroll else { return };
                let clip: Retained<AnyObject> = msg_send![&*scroll, contentView];
                let bounds: NSRect = msg_send![&*clip, bounds];
                let from: NSPoint =
                    msg_send![&*clip, convertPoint: previous, fromView: None::<&NSView>];
                let to: NSPoint = msg_send![&*clip, convertPoint: point, fromView: None::<&NSView>];
                let proposed = NSRect::new(
                    NSPoint::new(
                        bounds.origin.x - (to.x - from.x),
                        bounds.origin.y - (to.y - from.y),
                    ),
                    bounds.size,
                );
                let constrained: NSRect = msg_send![&*clip, constrainBoundsRect: proposed];
                let _: () = msg_send![&*clip, scrollToPoint: constrained.origin];
                let _: () = msg_send![&*scroll, reflectScrolledClipView: &*clip];
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &AnyObject) {
            self.ivars().last.set(None);
            self.update_cursor();
            unsafe {
                let point: NSPoint = msg_send![event, locationInWindow];
                let point: NSPoint = msg_send![self, convertPoint: point, fromView: None::<&NSView>];
                let visible: NSRect = msg_send![self, visibleRect];
                let inside: bool = msg_send![self, mouse: point, inRect: visible];
                if !inside {
                    let cursor: Retained<AnyObject> =
                        msg_send![class(c"NSCursor").expect("AppKit provides NSCursor"), arrowCursor];
                    let _: () = msg_send![&*cursor, set];
                }
            }
        }
    }
);

impl HandView {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let allocated = Self::alloc(mtm).set_ivars(HandIvars::default());
        let view: Retained<Self> =
            unsafe { msg_send![super(allocated), initWithFrame: NSRect::ZERO] };
        unsafe {
            // NSViewWidthSizable | NSViewHeightSizable.
            let _: () = msg_send![&*view, setAutoresizingMask: 18usize];
        }
        view
    }

    fn cursor(&self) -> Retained<AnyObject> {
        let cursor = class(c"NSCursor").expect("AppKit provides NSCursor");
        unsafe {
            if self.ivars().last.get().is_some() {
                msg_send![cursor, closedHandCursor]
            } else {
                msg_send![cursor, openHandCursor]
            }
        }
    }

    fn update_cursor(&self) {
        unsafe {
            let _: () = msg_send![&*self.cursor(), set];
            let window: Option<Retained<AnyObject>> = msg_send![self, window];
            if let Some(window) = window {
                let _: () = msg_send![&*window, invalidateCursorRectsForView: self];
            }
        }
    }
}

enum Kind {
    Pdf {
        document: Retained<AnyObject>,
        pages: usize,
    },
    Image {
        image: Retained<AnyObject>,
        document: Retained<AnyObject>,
        size: NSSize,
    },
}

/// What the toolbar shows of a preview: its pages (0 for a picture), the
/// page shown, its scale and whether it fits.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    pub pages: usize,
    pub page: usize,
    pub scale: f64,
    pub fits: bool,
}

/// One preview's views and settings.
struct Inner {
    root: Retained<AnyObject>,
    kind: Kind,
    zoom: Cell<Option<f64>>,
    scale: Cell<f64>,
    hand: Cell<bool>,
    hand_view: Retained<HandView>,
    viewport: Cell<NSSize>,
}

#[derive(Default)]
struct HostIvars {
    inner: RefCell<Option<Rc<Inner>>>,
}

define_class!(
    /// The component's own view: it holds the PDF or picture view, and lays
    /// a picture out again whenever its size changes.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = HostIvars]
    #[name = "SandhillPreviewHost"]
    struct Host;

    unsafe impl NSObjectProtocol for Host {}

    impl Host {
        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            let _: () = unsafe { msg_send![super(self), setFrameSize: size] };
            if let Some(inner) = self.ivars().inner.borrow().clone() {
                inner.resized(size);
            }
        }
    }
);

impl Host {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let allocated = Self::alloc(mtm).set_ivars(HostIvars::default());
        unsafe { msg_send![super(allocated), initWithFrame: NSRect::ZERO] }
    }
}

impl Inner {
    /// Opens `file` (a cached copy) as a PDF or a picture.
    fn open(file: &str, pdf: bool, mtm: MainThreadMarker) -> Result<Self> {
        let path = NSString::from_str(file);
        // SAFETY: on AppKit's main thread; public AppKit/PDFKit selectors
        // with their native types.
        let (root, kind) = unsafe {
            if pdf {
                let url: Option<Retained<AnyObject>> =
                    msg_send![class(c"NSURL")?, fileURLWithPath: &*path];
                let url = url.context("invalid PDF cache URL")?;
                let allocated: Allocated<AnyObject> = msg_send![class(c"PDFDocument")?, alloc];
                let document: Option<Retained<AnyObject>> =
                    msg_send![allocated, initWithURL: &*url];
                let document = document.context("PDFKit could not decode this PDF")?;
                let locked: bool = msg_send![&*document, isLocked];
                ensure!(
                    !locked,
                    "this PDF is password protected; unlock it before previewing"
                );
                let pages: usize = msg_send![&*document, pageCount];
                ensure!(pages > 0, "this PDF contains no readable pages");
                let root = view(c"PDFView")?;
                let _: () = msg_send![&*root, setDocument: &*document];
                // Single-page mode makes the explicit page controls authoritative.
                let _: () = msg_send![&*root, setDisplayMode: 0isize];
                let _: () = msg_send![&*root, setAutoScales: true];
                let _: () = msg_send![&*root, setMinScaleFactor: 0.05f64];
                let _: () = msg_send![&*root, setMaxScaleFactor: 16.0f64];
                (root, Kind::Pdf { document, pages })
            } else {
                let allocated: Allocated<AnyObject> = msg_send![class(c"NSImage")?, alloc];
                let decoded: Option<Retained<AnyObject>> =
                    msg_send![allocated, initWithContentsOfFile: &*path];
                let decoded = decoded.context(
                    "the system image decoder does not support this file or it is corrupt",
                )?;
                let valid: bool = msg_send![&*decoded, isValid];
                ensure!(
                    valid,
                    "the image is corrupt or unsupported by the system decoder"
                );
                let size: NSSize = msg_send![&*decoded, size];
                ensure!(
                    size.width.is_finite()
                        && size.height.is_finite()
                        && size.width > 0.
                        && size.height > 0.,
                    "the image has invalid dimensions"
                );
                ensure!(
                    size.width * size.height <= 64. * 1024. * 1024.,
                    "image dimensions exceed the preview limit"
                );
                let root = view(c"NSScrollView")?;
                let document = view(c"NSView")?;
                let image = view(c"NSImageView")?;
                let _: () = msg_send![&*image, setImage: &*decoded];
                let _: () = msg_send![&*image, setImageScaling: 1usize];
                let _: () = msg_send![&*image, setAnimates: true];
                let _: () = msg_send![&*document, addSubview: &*image];
                let _: () = msg_send![&*root, setDocumentView: &*document];
                let _: () = msg_send![&*root, setHasVerticalScroller: true];
                let _: () = msg_send![&*root, setHasHorizontalScroller: true];
                let _: () = msg_send![&*root, setAutohidesScrollers: true];
                let _: () = msg_send![&*root, setDrawsBackground: false];
                (
                    root,
                    Kind::Image {
                        image,
                        document,
                        size,
                    },
                )
            }
        };
        unsafe {
            // NSViewWidthSizable | NSViewHeightSizable: it fills the host.
            let _: () = msg_send![&*root, setAutoresizingMask: 18usize];
        }
        Ok(Inner {
            root,
            kind,
            zoom: Cell::new(None),
            scale: Cell::new(1.),
            hand: Cell::new(false),
            hand_view: HandView::new(mtm),
            viewport: Cell::new(NSSize::ZERO),
        })
    }

    fn resized(&self, viewport: NSSize) {
        if self.viewport.replace(viewport) == viewport {
            return;
        }
        match self.kind {
            Kind::Pdf { .. } if self.zoom.get().is_none() => unsafe {
                // PDFKit cannot fit a view made at a zero size: fit again
                // after layout, keeping a chosen zoom.
                let _: () = msg_send![&*self.root, setAutoScales: true];
            },
            Kind::Image { .. } => self.layout_image(viewport),
            _ => {}
        }
    }

    fn pages(&self) -> usize {
        match &self.kind {
            Kind::Pdf { pages, .. } => *pages,
            _ => 0,
        }
    }

    fn current_page(&self) -> usize {
        let Kind::Pdf { document, pages } = &self.kind else {
            return 0;
        };
        unsafe {
            let page: Option<Retained<AnyObject>> = msg_send![&*self.root, currentPage];
            page.map_or(0, |page| {
                let index: usize = msg_send![&**document, indexForPage: &*page];
                index.min(pages.saturating_sub(1))
            })
        }
    }

    fn scale(&self) -> f64 {
        if matches!(self.kind, Kind::Pdf { .. }) {
            unsafe { msg_send![&*self.root, scaleFactor] }
        } else {
            self.scale.get()
        }
    }

    fn fits(&self) -> bool {
        if matches!(self.kind, Kind::Pdf { .. }) {
            unsafe { msg_send![&*self.root, autoScales] }
        } else {
            self.zoom.get().is_none()
        }
    }

    fn set_zoom(&self, zoom: Option<f64>) {
        self.zoom.set(zoom);
        match &self.kind {
            Kind::Pdf { .. } => unsafe {
                let _: () = msg_send![&*self.root, setAutoScales: zoom.is_none()];
                if let Some(scale) = zoom {
                    let _: () = msg_send![&*self.root, setScaleFactor: scale];
                }
            },
            Kind::Image { .. } => self.layout_image(self.viewport.get()),
        }
    }

    fn set_page(&self, page: usize) {
        if let Kind::Pdf { document, pages } = &self.kind {
            if page >= *pages || page == self.current_page() {
                return;
            }
            unsafe {
                let page: Option<Retained<AnyObject>> = msg_send![&**document, pageAtIndex: page];
                if let Some(page) = page {
                    let _: () = msg_send![&*self.root, goToPage: &*page];
                }
            }
        }
    }

    fn set_hand(&self, hand: bool) {
        self.hand.set(hand);
        unsafe {
            let parent: *mut AnyObject = msg_send![&*self.hand_view, superview];
            if hand && parent.is_null() {
                let bounds: NSRect = msg_send![&*self.root, bounds];
                let _: () = msg_send![&*self.hand_view, setFrame: bounds];
                let _: () = msg_send![&*self.root, addSubview: &*self.hand_view, positioned: 1isize, relativeTo: None::<&NSView>];
            } else if !hand && !parent.is_null() {
                self.hand_view.ivars().last.set(None);
                let _: () = msg_send![&*self.hand_view, removeFromSuperview];
                let cursor: Retained<AnyObject> = msg_send![
                    class(c"NSCursor").expect("AppKit provides NSCursor"),
                    arrowCursor
                ];
                let _: () = msg_send![&*cursor, set];
            } else {
                return;
            }
            let window: Option<Retained<AnyObject>> = msg_send![&*self.root, window];
            if let Some(window) = window {
                let _: () = msg_send![&*window, invalidateCursorRectsForView: &*self.root];
                if hand {
                    let _: () = msg_send![&*window, invalidateCursorRectsForView: &*self.hand_view];
                }
            }
        }
    }

    /// The pane's chrome colour behind a PDF's pages, as today's.
    fn set_dark(&self, dark: bool) {
        if !matches!(self.kind, Kind::Pdf { .. }) {
            return;
        }
        // Kit's Default Light/Dark title bar colour (today's `chrome`).
        let (r, g, b) = if dark {
            (0x17 as f64, 0x17 as f64, 0x17 as f64)
        } else {
            (0xF8 as f64, 0xF8 as f64, 0xF8 as f64)
        };
        unsafe {
            let Ok(colors) = class(c"NSColor") else {
                return;
            };
            let color: Retained<AnyObject> = msg_send![colors,
                colorWithSRGBRed: r / 255.,
                green: g / 255.,
                blue: b / 255.,
                alpha: 1.0f64];
            let _: () = msg_send![&*self.root, setBackgroundColor: &*color];
        }
    }

    fn layout_image(&self, viewport: NSSize) {
        let Kind::Image {
            image,
            document,
            size,
        } = &self.kind
        else {
            return;
        };
        if viewport.width <= 0. || viewport.height <= 0. {
            return;
        }
        let fit = ((viewport.width - 24.).max(1.) / size.width)
            .min((viewport.height - 24.).max(1.) / size.height);
        let scale = self.zoom.get().unwrap_or(fit);
        self.scale.set(scale);
        let width = size.width * scale;
        let height = size.height * scale;
        let area = NSSize::new(width.max(viewport.width), height.max(viewport.height));
        unsafe {
            let _: () = msg_send![&**document, setFrame: NSRect::new(NSPoint::ZERO, area)];
            let _: () = msg_send![&**image, setFrame: NSRect::new(NSPoint::new((area.width - width) / 2., (area.height - height) / 2.), NSSize::new(width, height))];
        }
    }
}

thread_local! {
    /// Live previews by their `id` prop, for [`state`].
    static LIVE: RefCell<HashMap<String, Weak<Inner>>> = RefCell::new(HashMap::new());
}

/// The toolbar's view of the preview with `id`: main thread only.
pub fn state(id: &str) -> Option<State> {
    let inner = LIVE.with(|l| l.borrow().get(id).and_then(Weak::upgrade))?;
    Some(State {
        pages: inner.pages(),
        page: inner.current_page(),
        scale: inner.scale(),
        fits: inner.fits(),
    })
}

/// The component: its host view and what the app set.
struct Preview {
    host: Retained<Host>,
    ctx: ComponentContext,
    id: Option<String>,
    file: Option<String>,
    pdf: bool,
    zoom: Option<f64>,
    page: usize,
    hand: bool,
    dark: bool,
}

impl Preview {
    fn inner(&self) -> Option<Rc<Inner>> {
        self.host.ivars().inner.borrow().clone()
    }

    /// Opens the file once its path and kind are known.
    fn load(&mut self) {
        let Some(file) = self.file.clone() else {
            return;
        };
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        if let Some(old) = self.host.ivars().inner.borrow_mut().take() {
            unsafe {
                let _: () = msg_send![&*old.root, removeFromSuperview];
            }
        }
        match Inner::open(&file, self.pdf, mtm) {
            Ok(inner) => {
                let inner = Rc::new(inner);
                unsafe {
                    let bounds: NSRect = msg_send![&*self.host, bounds];
                    let _: () = msg_send![&*inner.root, setFrame: bounds];
                    let _: () = msg_send![&*self.host, addSubview: &*inner.root];
                    inner.resized(bounds.size);
                }
                inner.set_dark(self.dark);
                inner.set_zoom(self.zoom);
                inner.set_page(self.page);
                inner.set_hand(self.hand);
                if let Some(id) = &self.id {
                    LIVE.with(|l| l.borrow_mut().insert(id.clone(), Rc::downgrade(&inner)));
                }
                *self.host.ivars().inner.borrow_mut() = Some(inner);
                self.ctx.emit("loaded", Value::Null);
            }
            Err(err) => self.ctx.emit("failed", Value::String(format!("{err:#}"))),
        }
    }
}

impl NativeComponent for Preview {
    fn view(&self) -> Retained<NSView> {
        Retained::into_super(self.host.clone())
    }

    fn set_prop(&mut self, name: &str, value: Option<&Value>) {
        match name {
            "id" => self.id = value.and_then(Value::as_str).map(str::to_string),
            "pdf" => self.pdf = value.and_then(Value::as_bool).unwrap_or(false),
            "file" => {
                let file = value.and_then(Value::as_str).map(str::to_string);
                if file != self.file {
                    self.file = file;
                    self.load();
                }
            }
            "zoom" => {
                self.zoom = value.and_then(Value::as_f64);
                if let Some(inner) = self.inner() {
                    inner.set_zoom(self.zoom);
                }
            }
            "page" => {
                self.page = value.and_then(Value::as_u64).unwrap_or(0) as usize;
                if let Some(inner) = self.inner() {
                    inner.set_page(self.page);
                }
            }
            "hand" => {
                self.hand = value.and_then(Value::as_bool).unwrap_or(false);
                if let Some(inner) = self.inner() {
                    inner.set_hand(self.hand);
                }
            }
            "dark" => {
                self.dark = value.and_then(Value::as_bool).unwrap_or(false);
                if let Some(inner) = self.inner() {
                    inner.set_dark(self.dark);
                }
            }
            _ => {}
        }
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        if let Some(id) = &self.id {
            LIVE.with(|l| l.borrow_mut().remove(id));
        }
    }
}

/// Registers the component with the app's options, before the first window.
pub fn register(components: &nsh_platform_macos::Components) {
    components.register(
        NAME,
        Rc::new(|ctx: ComponentContext| {
            let mtm =
                MainThreadMarker::new().expect("native components are made on the main thread");
            Box::new(Preview {
                host: Host::new(mtm),
                ctx,
                id: None,
                file: None,
                pdf: false,
                zoom: None,
                page: 0,
                hand: false,
                dark: false,
            }) as Box<dyn NativeComponent>
        }),
    );
}
