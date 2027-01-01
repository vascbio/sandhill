//! The preview view: Apple's PDFKit for PDFs, an AppKit image view in a
//! scroll view for pictures, as an nsh native component
//! (`sandhill-preview`). A port of `app/src/editor/media/native.rs`: the
//! same views, fit and zoom, page turning and hand tool; nsh places it
//! in the editor pane, so it no longer has to be clipped by hand.
//!
//! Props: `file` (the cached copy's path), `pdf`, `zoom` (`null` fits),
//! `page` (from 0), `hand`, `dark`, and `id`, under which [`state`] reports
//! the pages, the page shown and the scale for the toolbar.
//!
//! Another `file` is the same one, written again. It takes the place of what
//! shows once it can be seen ([`Next`]), and what is looked at stays: the
//! page, or the last one, its size and its place. One that can't be read
//! changes nothing; [`check`] tells so before it is given to this view.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, ensure};
use nsh_platform_macos::objc2_app_kit::NSView;
use nsh_platform_macos::objc2_foundation::{NSArray, NSPoint, NSRect, NSSize, NSString};
use nsh_platform_macos::{ComponentContext, NativeComponent};
use objc2::rc::{Allocated, Retained, Weak, autoreleasepool};
use objc2::runtime::{AnyClass, AnyObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGDataProvider, CGImage, CGImageAlphaInfo,
};
use serde_json::Value;

use super::Refused;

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

/// What `root`, a PDF view or a scroll view, scrolls. Ask each time: PDFKit
/// can replace its document hierarchy when it changes pages or layout.
///
/// # Safety
///
/// `root` is a `PDFView` or an `NSScrollView`; on the main thread.
unsafe fn clip(root: &AnyObject) -> Option<Retained<AnyObject>> {
    unsafe {
        let document: Option<Retained<AnyObject>> = msg_send![root, documentView];
        let scroll: Option<Retained<AnyObject>> = msg_send![&*document?, enclosingScrollView];
        msg_send![&*scroll?, contentView]
    }
}

/// Scrolls `clip` to `origin`, as far as there is something to see.
///
/// # Safety
///
/// `clip` is the `NSClipView` of a scroll view; on the main thread.
unsafe fn scroll(clip: &AnyObject, origin: NSPoint) {
    unsafe {
        let bounds: NSRect = msg_send![clip, bounds];
        let proposed = NSRect::new(origin, bounds.size);
        let constrained: NSRect = msg_send![clip, constrainBoundsRect: proposed];
        let _: () = msg_send![clip, scrollToPoint: constrained.origin];
        let scroll: Option<Retained<AnyObject>> = msg_send![clip, enclosingScrollView];
        if let Some(scroll) = scroll {
            let _: () = msg_send![&*scroll, reflectScrolledClipView: clip];
        }
    }
}

/// How far along something `whole` long a view that sees `seen` of it is, when
/// that begins at `from`: 0 at its start, 1 at its end, and half when it sees
/// all of it.
fn along(from: f64, seen: f64, whole: f64) -> f64 {
    match whole - seen {
        room if room > 0. => (from / room).clamp(0., 1.),
        _ => 0.5,
    }
}

/// How far along its width and its height `root` is scrolled ([`along`]).
///
/// # Safety
///
/// As [`clip`].
unsafe fn scrolled(root: &AnyObject) -> NSPoint {
    unsafe {
        let Some(clip) = clip(root) else {
            return NSPoint::new(0.5, 0.5);
        };
        let seen: NSRect = msg_send![&*clip, bounds];
        let whole: NSRect = msg_send![&*clip, documentRect];
        NSPoint::new(
            along(seen.origin.x, seen.size.width, whole.size.width),
            along(seen.origin.y, seen.size.height, whole.size.height),
        )
    }
}

/// Scrolls `root` as far along as `at`, which [`scrolled`] gave.
///
/// # Safety
///
/// As [`clip`].
unsafe fn scroll_along(root: &AnyObject, at: NSPoint) {
    unsafe {
        let Some(clip) = clip(root) else {
            return;
        };
        let seen: NSRect = msg_send![&*clip, bounds];
        let whole: NSRect = msg_send![&*clip, documentRect];
        let origin = NSPoint::new(
            at.x * (whole.size.width - seen.size.width),
            at.y * (whole.size.height - seen.size.height),
        );
        scroll(&clip, origin);
    }
}

#[derive(Default)]
struct HandIvars {
    /// Window coordinates remain stable while the clip view scrolls.
    last: Cell<Option<NSPoint>>,
}

define_class!(
    /// The hand: it lies over the PDF or picture view, its next responder,
    /// which it moves and which gets all that it doesn't take itself (the
    /// wheel, two fingers, a right click). Not inside it: a PDF view has
    /// gestures of its own, which take a press on any view in it to select.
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
            // The keys go to a PDF that is pressed, as without the hand.
            unsafe {
                let root: Option<Retained<AnyObject>> = msg_send![self, nextResponder];
                let window: Option<Retained<AnyObject>> = msg_send![self, window];
                if let (Some(root), Some(window)) = (root, window) {
                    let takes: bool = msg_send![&*root, acceptsFirstResponder];
                    if takes {
                        let _: bool = msg_send![&*window, makeFirstResponder: &*root];
                    }
                }
            }
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &AnyObject) {
            let point: NSPoint = unsafe { msg_send![event, locationInWindow] };
            let Some(previous) = self.ivars().last.replace(Some(point)) else {
                return;
            };
            self.update_cursor();
            unsafe {
                let root: Option<Retained<AnyObject>> = msg_send![self, nextResponder];
                let Some(clip) = root.and_then(|root| clip(&root)) else {
                    return;
                };
                let bounds: NSRect = msg_send![&*clip, bounds];
                let from: NSPoint =
                    msg_send![&*clip, convertPoint: previous, fromView: None::<&NSView>];
                let to: NSPoint = msg_send![&*clip, convertPoint: point, fromView: None::<&NSView>];
                let origin = NSPoint::new(
                    bounds.origin.x - (to.x - from.x),
                    bounds.origin.y - (to.y - from.y),
                );
                scroll(&clip, origin);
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
        size: Cell<NSSize>,
    },
}

/// A picture, and how large it is.
struct Picture {
    image: Retained<AnyObject>,
    size: NSSize,
}

// SAFETY: AppKit lets any thread make an `NSImage` and draw it, one at a
// time. This is handed on whole.
unsafe impl Send for Picture {}

impl Picture {
    fn read(file: &str) -> Result<Picture> {
        let path = NSString::from_str(file);
        // SAFETY: public AppKit selectors with their native types.
        let (image, size) = unsafe {
            let allocated: Allocated<AnyObject> = msg_send![class(c"NSImage")?, alloc];
            let decoded: Option<Retained<AnyObject>> =
                msg_send![allocated, initWithContentsOfFile: &*path];
            let decoded = decoded.context(Refused::Damaged("no picture that the Mac reads"))?;
            let valid: bool = msg_send![&*decoded, isValid];
            ensure!(valid, Refused::Damaged("a picture that the Mac can't read"));
            let size: NSSize = msg_send![&*decoded, size];
            (decoded, size)
        };
        ensure!(
            size.width.is_finite()
                && size.height.is_finite()
                && size.width > 0.
                && size.height > 0.,
            Refused::Damaged("a picture without a size")
        );
        let picture = Picture { image, size };
        // In points: one that is written with more pixels to an inch than 72
        // may have more of them.
        ensure!(
            size.width * size.height <= 64. * 1024. * 1024.,
            Refused::of_pixels(picture.pixels())
        );
        Ok(picture)
    }

    /// How many pixels wide and high it is.
    fn pixels(&self) -> [u64; 2] {
        // SAFETY: public selectors of NSImage and NSImageRep with their
        // native types.
        let said: Option<[isize; 2]> = unsafe {
            let drawings: Retained<NSArray> = msg_send![&*self.image, representations];
            let first = drawings.iter().next();
            first.map(|first| {
                [
                    msg_send![&*first, pixelsWide],
                    msg_send![&*first, pixelsHigh],
                ]
            })
        };
        // None, or 0, of one that isn't made of pixels.
        match said {
            Some([w, h]) if w > 0 && h > 0 => [w as u64, h as u64],
            _ => [self.size.width as u64, self.size.height as u64],
        }
    }

    /// As the Mac draws it.
    ///
    /// # Safety
    ///
    /// It is the image's: not to be kept longer than this is.
    unsafe fn drawn(&self) -> Option<&CGImage> {
        // SAFETY: NSImage's own message, which may be asked without a
        // rectangle, a context and hints.
        unsafe {
            let drawn: *const CGImage = msg_send![&*self.image,
                CGImageForProposedRect: std::ptr::null_mut::<NSRect>(),
                context: None::<&AnyObject>,
                hints: None::<&AnyObject>];
            drawn.as_ref()
        }
    }

    /// Whether there is anything of it to see: of a PNG whose start alone is
    /// right the Mac tells the size, and draws nothing.
    fn has_pixels(&self) -> bool {
        // SAFETY: it is used here only.
        let drawn = unsafe { self.drawn() };
        let row = NSSize::new(CGImage::width(drawn) as f64, 1.);
        let row = NSRect::new(NSPoint::ZERO, row);
        let first = CGImage::with_image_in_rect(drawn, row);
        CGDataProvider::data(CGImage::data_provider(first.as_deref()).as_deref()).is_some()
    }

    /// Has the Mac decode it now, by drawing it into one pixel: else it does
    /// so as the picture is first drawn, on the main thread.
    fn decode(&self) {
        let space = CGColorSpace::new_device_rgb();
        let rgba = CGImageAlphaInfo::PremultipliedLast.0;
        // SAFETY: a context of its own memory (null data), in a layout that
        // Core Graphics takes; the picture is used here only.
        unsafe {
            let none = std::ptr::null_mut();
            let dot = CGBitmapContextCreate(none, 1, 1, 8, 0, space.as_deref(), rgba);
            let pixel = NSRect::new(NSPoint::ZERO, NSSize::new(1., 1.));
            CGContext::draw_image(dot.as_deref(), pixel, self.drawn());
        }
    }
}

/// The PDF `file`, and how many pages it has.
fn read_pdf(file: &str) -> Result<(Retained<AnyObject>, usize)> {
    let path = NSString::from_str(file);
    // SAFETY: public PDFKit selectors with their native types.
    unsafe {
        let url: Option<Retained<AnyObject>> = msg_send![class(c"NSURL")?, fileURLWithPath: &*path];
        let url = url.context("invalid PDF cache URL")?;
        let allocated: Allocated<AnyObject> = msg_send![class(c"PDFDocument")?, alloc];
        let document: Option<Retained<AnyObject>> = msg_send![allocated, initWithURL: &*url];
        let document = document.context(Refused::Damaged("no PDF that the Mac reads"))?;
        let locked: bool = msg_send![&*document, isLocked];
        ensure!(!locked, Refused::Locked);
        let pages: usize = msg_send![&*document, pageCount];
        ensure!(pages > 0, Refused::Damaged("a PDF without pages"));
        Ok((document, pages))
    }
}

/// Reads `file`, a PDF or a picture, as the view will, and tells why when it
/// has nothing to show. On any thread but the main one: a large picture takes
/// a second.
pub fn check(file: &str, pdf: bool) -> Result<()> {
    autoreleasepool(|_| {
        if pdf {
            return read_pdf(file).map(drop);
        }
        ensure!(
            Picture::read(file)?.has_pixels(),
            Refused::Damaged("a picture of which nothing can be read")
        );
        Ok(())
    })
}

/// What is looked at of a PDF.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    page: usize,
    fits: bool,
    scale: f64,
    /// How far it is scrolled ([`scrolled`]).
    at: NSPoint,
}

/// What takes the place of what shows, whose file was written again.
enum Next {
    /// A picture, once another thread has decoded it: that can take a second,
    /// for which the window would stand still.
    Picture(Arc<Mutex<Option<Picture>>>),
    /// A PDF, drawn since then under the one that shows, at the `place` that
    /// one was at.
    Pdf {
        new: Rc<Inner>,
        place: Place,
        since: Instant,
    },
}

/// How long a PDF may take to draw before it shows with parts of it empty: a
/// figure of a million points takes ten seconds.
const LONGEST: Duration = Duration::from_secs(30);
/// The same when it can't be told whether it is drawn ([`Inner::drawn`]).
const UNTOLD: Duration = Duration::from_secs(3);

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
    viewport: Cell<NSSize>,
}

struct HostIvars {
    inner: RefCell<Option<Rc<Inner>>>,
    next: RefCell<Option<Next>>,
    /// Over them both, and hidden until it is chosen.
    hand: Retained<HandView>,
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
            self.views().for_each(|view| view.resized(size));
        }
    }
);

impl Host {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let hand = HandView::new(mtm);
        let allocated = Self::alloc(mtm).set_ivars(HostIvars {
            inner: RefCell::default(),
            next: RefCell::default(),
            hand: hand.clone(),
        });
        // SAFETY: NSView's own messages.
        unsafe {
            let host: Retained<Self> = msg_send![super(allocated), initWithFrame: NSRect::ZERO];
            let _: () = msg_send![&*hand, setHidden: true];
            let _: () = msg_send![&*host, addSubview: &*hand];
            host
        }
    }

    /// Shows `inner`, which is among its views already, and has the hand move
    /// it.
    fn shows(&self, inner: Rc<Inner>) {
        // SAFETY: NSResponder's own message.
        let _: () = unsafe { msg_send![&*self.ivars().hand, setNextResponder: &*inner.root] };
        *self.ivars().inner.borrow_mut() = Some(inner);
    }

    fn inner(&self) -> Option<Rc<Inner>> {
        self.ivars().inner.borrow().clone()
    }

    /// The view that shows, and a PDF's that is to take its place.
    fn views(&self) -> impl Iterator<Item = Rc<Inner>> {
        let coming = match &*self.ivars().next.borrow() {
            Some(Next::Pdf { new, .. }) => Some(new.clone()),
            _ => None,
        };
        self.inner().into_iter().chain(coming)
    }

    /// Lays the hand over what shows, if anything does, or takes it away.
    fn set_hand(&self, hand: bool) {
        let hand = hand && self.inner().is_some();
        let view = &self.ivars().hand;
        // SAFETY: on AppKit's main thread; public selectors with their native
        // types.
        unsafe {
            let hidden: bool = msg_send![&**view, isHidden];
            if hidden != hand {
                return;
            }
            let _: () = msg_send![&**view, setHidden: !hand];
            if !hand {
                view.ivars().last.set(None);
                let cursor: Retained<AnyObject> = msg_send![
                    class(c"NSCursor").expect("AppKit provides NSCursor"),
                    arrowCursor
                ];
                let _: () = msg_send![&*cursor, set];
            }
            let window: Option<Retained<AnyObject>> = msg_send![self, window];
            if let Some(window) = window {
                let _: () = msg_send![&*window, invalidateCursorRectsForView: &**view];
            }
        }
    }

    /// `next` takes the place of what shows once it can be seen ([`Self::turn`]).
    fn waits(&self, next: Next) {
        let before = self.ivars().next.replace(Some(next));
        if let Some(Next::Pdf { new, .. }) = before {
            // SAFETY: NSView's own message, on AppKit's main thread.
            let _: () = unsafe { msg_send![&*new.root, removeFromSuperview] };
        }
    }

    /// Puts what was read again in the place of what shows, if all of it can
    /// be seen by now.
    fn turn(&self) {
        let (Some(shown), Some(next)) = (self.inner(), self.ivars().next.take()) else {
            return;
        };
        let (new, before, since) = match next {
            Next::Picture(read) => {
                let picture = read.lock().ok().and_then(|mut read| read.take());
                return match picture {
                    Some(picture) => shown.draw(picture),
                    None => self.waits(Next::Picture(read)),
                };
            }
            Next::Pdf { new, place, since } => (new, place, since),
        };
        // It goes where the reader went meanwhile, and is drawn there.
        let place = shown.place();
        if place != before {
            new.go_to(place);
        }
        let seen = match new.drawn() {
            Some(drawn) => drawn && place == before || since.elapsed() > LONGEST,
            None => since.elapsed() > UNTOLD,
        };
        // SAFETY: on AppKit's main thread; public selectors with their native
        // types.
        unsafe {
            let events = class(c"NSEvent").expect("AppKit provides NSEvent");
            let pressed: usize = msg_send![events, pressedMouseButtons];
            // Nor while something of it is being dragged.
            if !seen || pressed != 0 {
                return self.waits(Next::Pdf { new, place, since });
            }
            // The keys go on going to it.
            let window: Option<Retained<AnyObject>> = msg_send![&*shown.root, window];
            if let Some(window) = window {
                let first: Option<Retained<AnyObject>> = msg_send![&*window, firstResponder];
                let first = first.and_then(|first| first.downcast::<NSView>().ok());
                let its =
                    first.is_some_and(|first| msg_send![&first, isDescendantOf: &*shown.root]);
                if its {
                    let _: bool = msg_send![&*window, makeFirstResponder: &*new.root];
                }
            }
            let _: () = msg_send![&*shown.root, removeFromSuperview];
        }
        self.shows(new);
    }
}

impl Inner {
    /// Opens `file` (a cached copy) as a PDF or a picture.
    fn open(file: &str, pdf: bool, _: MainThreadMarker) -> Result<Self> {
        // SAFETY: on AppKit's main thread; public AppKit/PDFKit selectors
        // with their native types.
        let (root, kind) = unsafe {
            if pdf {
                let (document, pages) = read_pdf(file)?;
                let root = view(c"PDFView")?;
                let _: () = msg_send![&*root, setDocument: &*document];
                // Single-page mode makes the explicit page controls authoritative.
                let _: () = msg_send![&*root, setDisplayMode: 0isize];
                let _: () = msg_send![&*root, setAutoScales: true];
                let _: () = msg_send![&*root, setMinScaleFactor: 0.05f64];
                let _: () = msg_send![&*root, setMaxScaleFactor: 16.0f64];
                (root, Kind::Pdf { document, pages })
            } else {
                let picture = Picture::read(file)?;
                let root = view(c"NSScrollView")?;
                let document = view(c"NSView")?;
                let image = view(c"NSImageView")?;
                let _: () = msg_send![&*image, setImage: &*picture.image];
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
                        size: Cell::new(picture.size),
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

    fn place(&self) -> Place {
        Place {
            page: self.current_page(),
            fits: self.fits(),
            scale: self.scale(),
            // SAFETY: as in `open`.
            at: unsafe { scrolled(&self.root) },
        }
    }

    /// Shows `place` of a PDF, or its last page when it has fewer now.
    fn go_to(&self, place: Place) {
        self.set_page(place.page.min(self.pages().saturating_sub(1)));
        // SAFETY: as in `open`.
        unsafe {
            let _: () = msg_send![&*self.root, setAutoScales: place.fits];
            if !place.fits {
                let _: () = msg_send![&*self.root, setScaleFactor: place.scale];
            }
            let _: () = msg_send![&*self.root, layoutDocumentView];
            scroll_along(&self.root, place.at);
        }
    }

    /// Whether what shows of a PDF is drawn. PDFKit does that on other
    /// threads, piece by piece, and doesn't say when it has: the layer of each
    /// piece, a `PDFPageLayerTile`, holds nothing until then. None when there
    /// is no such layer.
    fn drawn(&self) -> Option<bool> {
        // SAFETY: on AppKit's main thread; messages of NSView and CALayer.
        unsafe {
            let layer: Option<Retained<AnyObject>> = msg_send![&*self.root, layer];
            let (mut layers, mut drawn) = (Vec::from_iter(layer), None);
            while let Some(layer) = layers.pop() {
                if layer.class().name().to_bytes().ends_with(b"Tile") {
                    let held: Option<Retained<AnyObject>> = msg_send![&*layer, contents];
                    drawn = Some(held.is_some() && drawn != Some(false));
                }
                let under: Option<Retained<NSArray>> = msg_send![&*layer, sublayers];
                layers.extend(under.iter().flat_map(|under| under.iter()));
            }
            drawn
        }
    }

    /// Draws `picture` in the place of the one that shows. Nothing moves when
    /// it is as large. Else it fits the pane if the one before it did, or
    /// keeps the zoom, and what is seen is as far along it as before.
    fn draw(&self, picture: Picture) {
        let Kind::Image { image, size, .. } = &self.kind else {
            return;
        };
        // SAFETY: as in `open`.
        unsafe {
            let at = scrolled(&self.root);
            let _: () = msg_send![&**image, setImage: &*picture.image];
            if size.replace(picture.size) != picture.size {
                self.layout_image(self.viewport.get());
                scroll_along(&self.root, at);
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
        let size = size.get();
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
    static LIVE: RefCell<HashMap<String, Weak<Host>>> = RefCell::new(HashMap::new());
}

/// The toolbar's view of the preview with `id`, which it asks for several
/// times a second: a file that was written again takes its place then. Main
/// thread only.
pub fn state(id: &str) -> Option<State> {
    let host = LIVE.with(|l| l.borrow().get(id).and_then(Weak::load))?;
    host.turn();
    let inner = host.inner()?;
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
    /// Opens the file once its path and kind are known, or again.
    fn load(&mut self) {
        let Some(file) = self.file.clone() else {
            return;
        };
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        if self.host.inner().is_some() {
            if let Err(err) = self.load_again(file, mtm) {
                self.ctx.emit("failed", Value::String(format!("{err:#}")));
            }
            return;
        }
        match Inner::open(&file, self.pdf, mtm) {
            Ok(inner) => {
                let inner = Rc::new(inner);
                unsafe {
                    let bounds: NSRect = msg_send![&*self.host, bounds];
                    let _: () = msg_send![&*inner.root, setFrame: bounds];
                    // NSWindowBelow.
                    let _: () = msg_send![&*self.host, addSubview: &*inner.root,
                        positioned: -1isize, relativeTo: &*self.host.ivars().hand];
                    inner.resized(bounds.size);
                }
                inner.set_dark(self.dark);
                inner.set_zoom(self.zoom);
                inner.set_page(self.page);
                if let Some(id) = &self.id {
                    let host = Weak::from_retained(&self.host);
                    LIVE.with(|l| l.borrow_mut().insert(id.clone(), host));
                }
                self.host.shows(inner);
                self.host.set_hand(self.hand);
                self.ctx.emit("loaded", Value::Null);
            }
            Err(err) => self.ctx.emit("failed", Value::String(format!("{err:#}"))),
        }
    }

    /// Reads `file`, which was written again, to take the place of what shows.
    fn load_again(&self, file: String, mtm: MainThreadMarker) -> Result<()> {
        if !self.pdf {
            let read = Arc::new(Mutex::new(None));
            self.host.waits(Next::Picture(read.clone()));
            std::thread::spawn(move || {
                autoreleasepool(|_| match Picture::read(&file) {
                    Ok(picture) => {
                        picture.decode();
                        if let Ok(mut read) = read.lock() {
                            *read = Some(picture);
                        }
                    }
                    Err(err) => tracing::info!("preview {file}: {err:#}"),
                });
            });
            return Ok(());
        }
        let new = Rc::new(Inner::open(&file, true, mtm)?);
        let Some(shown) = self.host.inner() else {
            return Ok(());
        };
        // SAFETY: on AppKit's main thread; NSView's own messages.
        unsafe {
            let bounds: NSRect = msg_send![&*self.host, bounds];
            let _: () = msg_send![&*new.root, setFrame: bounds];
            // NSWindowBelow.
            let _: () = msg_send![&*self.host, addSubview: &*new.root, positioned: -1isize, relativeTo: &*shown.root];
            new.resized(bounds.size);
        }
        new.set_dark(self.dark);
        new.zoom.set(self.zoom);
        let (place, since) = (shown.place(), Instant::now());
        new.go_to(place);
        self.host.waits(Next::Pdf { new, place, since });
        Ok(())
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
                self.host.views().for_each(|view| view.set_zoom(self.zoom));
            }
            "page" => {
                self.page = value.and_then(Value::as_u64).unwrap_or(0) as usize;
                self.host.views().for_each(|view| view.set_page(self.page));
            }
            "hand" => {
                self.hand = value.and_then(Value::as_bool).unwrap_or(false);
                self.host.set_hand(self.hand);
            }
            "dark" => {
                self.dark = value.and_then(Value::as_bool).unwrap_or(false);
                self.host.views().for_each(|view| view.set_dark(self.dark));
            }
            _ => {}
        }
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        // A view doesn't keep its next responder, which goes now.
        // SAFETY: NSResponder's own message.
        let _: () =
            unsafe { msg_send![&*self.host.ivars().hand, setNextResponder: None::<&AnyObject>] };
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

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use nsh_platform_macos::objc2_app_kit::NSView;
    use nsh_platform_macos::objc2_foundation::{NSPoint, NSSize};
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{DefinedClass, MainThreadMarker, msg_send};

    use super::{HandView, Host, Inner, LONGEST, Next, Refused, along, check, class, scrolled};

    /// A PNG of `size`, one bit to a pixel, made of `parts`: a name and what
    /// it holds.
    fn png(size: [u32; 2], parts: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let header = [
            &size[0].to_be_bytes()[..],
            &size[1].to_be_bytes(),
            &[1, 0, 0, 0, 0],
        ];
        let header = header.concat();
        for (name, held) in [&[(b"IHDR", &header[..])], parts, &[(b"IEND", &[][..])]].concat() {
            let mut sum = flate2::Crc::new();
            sum.update(name);
            sum.update(held);
            png.extend((held.len() as u32).to_be_bytes());
            png.extend([name, held].concat());
            png.extend(sum.sum().to_be_bytes());
        }
        png
    }

    /// The Mac reads each, as it does for a tab: what it has nothing to show
    /// of is refused, and nothing else is.
    #[test]
    fn a_file_with_nothing_to_show_is_told_and_why() {
        let packed = |rows: usize, row: usize| {
            let mut all = flate2::write::ZlibEncoder::new(Vec::new(), Default::default());
            all.write_all(&vec![0; rows * (row + 1)]).unwrap();
            all.finish().unwrap()
        };
        let small = packed(20, 4);
        let good = png([30, 20], &[(b"IDAT", &small)]);
        let spoiled = png([30, 20], &[(b"IDAT", &vec![0; small.len()])]);
        let wide = packed(8000, 1250);
        // 1,200 pixels to an inch, and so 600 by 480 points.
        let fine = [&47244_u32.to_be_bytes()[..], &47244_u32.to_be_bytes(), &[1]].concat();
        let large = png([10_000, 8000], &[(b"IDAT", &wide)]);
        let dense = png([10_000, 8000], &[(b"pHYs", &fine), (b"IDAT", &wide)]);
        let clear = resvg::tiny_skia::Pixmap::new(30, 20).unwrap();
        let clear = clear.encode_png().unwrap();
        let pdf = b"%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n\
            2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n\
            3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 100]>>endobj\n\
            trailer<</Root 1 0 R>>\n%%EOF\n";
        let locked = include_bytes!("../../../tests/fixtures/locked.pdf");

        let dir = tempfile::tempdir().unwrap();
        let says = |name: &str, bytes: &[u8]| {
            let file = dir.path().join(name);
            std::fs::write(&file, bytes).unwrap();
            let read = check(file.to_str().unwrap(), name.ends_with(".pdf"));
            read.map_err(|err| match err.downcast().unwrap() {
                Refused::Damaged(_) => "damaged".to_string(),
                other => other.to_string(),
            })
        };
        let damaged = Err("damaged".to_string());
        let too_large = "it is too large to show here (10,000 × 8,000 pixels)";
        for (name, bytes, told) in [
            ("good.png", &good[..], Ok(())),
            ("clear.png", &clear, Ok(())),
            ("dense.png", &dense, Ok(())),
            ("large.png", &large, Err(too_large.to_string())),
            ("spoiled.png", &spoiled, damaged.clone()),
            ("start.png", &good[..33], damaged.clone()),
            ("empty.png", b"", damaged.clone()),
            ("words.jpg", b"no picture", damaged.clone()),
            ("good.pdf", pdf, Ok(())),
            ("words.pdf", b"no PDF", damaged.clone()),
            ("half.pdf", &pdf[..60], damaged),
            ("locked.pdf", locked, Err("it needs a password".to_string())),
        ] {
            assert_eq!(says(name, bytes), told, "{name}");
        }
    }

    /// The hand gets the press over a PDF and a picture, and moves them: also
    /// one whose file was written again. Without it they get it themselves.
    #[test]
    fn the_hand_moves_a_pdf_as_it_does_a_picture() {
        // SAFETY: no other thread has these views, as in nsh's own tests.
        let mtm = unsafe { MainThreadMarker::new_unchecked() };
        let pdf = b"%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n\
            2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n\
            3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 100]>>endobj\n\
            trailer<</Root 1 0 R>>\n%%EOF\n";
        let picture = resvg::tiny_skia::Pixmap::new(200, 100).unwrap();
        let picture = picture.encode_png().unwrap();
        let dir = tempfile::tempdir().unwrap();
        for (name, bytes) in [("plate.pdf", &pdf[..]), ("plate.png", &picture)] {
            let file = dir.path().join(name);
            std::fs::write(&file, bytes).unwrap();
            let open = || {
                let file = file.to_str().unwrap();
                let view = Inner::open(file, name.ends_with(".pdf"), mtm).unwrap();
                // SAFETY: NSView's own message.
                let _: () =
                    unsafe { msg_send![&*view.root, setFrameSize: NSSize::new(400., 300.)] };
                Rc::new(view)
            };
            let host = Host::new(mtm);
            // SAFETY: NSView's and NSEvent's own messages, as AppKit sends them.
            let reached = || unsafe {
                let at = NSPoint::new(200., 150.);
                let hit: Option<Retained<NSView>> = msg_send![&*host, hitTest: at];
                hit.expect("a press reaches something")
            };
            let drag = |by: NSPoint| unsafe {
                let hand = reached();
                let from = NSPoint::new(200., 150.);
                for (kind, at) in [
                    (1_usize, from),
                    (6, NSPoint::new(from.x + by.x, from.y + by.y)),
                    (2, NSPoint::new(from.x + by.x, from.y + by.y)),
                ] {
                    let event: Retained<AnyObject> = msg_send![class(c"NSEvent").unwrap(),
                        mouseEventWithType: kind, location: at, modifierFlags: 0_usize,
                        timestamp: 0_f64, windowNumber: 0_isize, context: None::<&AnyObject>,
                        eventNumber: 0_isize, clickCount: 1_isize, pressure: 1_f32];
                    let _: () = match kind {
                        1 => msg_send![&*hand, mouseDown: &*event],
                        6 => msg_send![&*hand, mouseDragged: &*event],
                        _ => msg_send![&*hand, mouseUp: &*event],
                    };
                }
            };
            let place = || unsafe { scrolled(&host.inner().unwrap().root) };
            let is_hand = |view: &NSView| view.downcast_ref::<HandView>().is_some();
            let within = |view: &NSView| -> bool {
                // SAFETY: NSView's own message.
                unsafe { msg_send![view, isDescendantOf: &*host.inner().unwrap().root] }
            };

            let shown = open();
            // SAFETY: NSView's own messages.
            unsafe {
                let _: () = msg_send![&*host, setFrameSize: NSSize::new(400., 300.)];
                let _: () = msg_send![&*host, addSubview: &*shown.root,
                    positioned: -1_isize, relativeTo: &*host.ivars().hand];
            }
            shown.resized(NSSize::new(400., 300.));
            shown.set_zoom(Some(8.));
            host.set_hand(true);
            assert!(!is_hand(&reached()), "{name}: nothing to move yet");
            host.shows(shown);
            assert!(within(&reached()), "{name}: without the hand");

            host.set_hand(true);
            // A PDF view's gestures take a press on any view in it.
            assert!(
                is_hand(&reached()) && !within(&reached()),
                "{name}: the hand"
            );
            let before = place();
            drag(NSPoint::new(-90., -60.));
            let after = place();
            assert!(
                after.x > before.x && after.y != before.y,
                "{name}: {before:?} {after:?}"
            );

            if name.ends_with(".pdf") {
                let (new, place_then) = (open(), host.inner().unwrap().place());
                // SAFETY: NSView's own message; NSWindowBelow.
                let _: () = unsafe {
                    msg_send![&*host, addSubview: &*new.root, positioned: -1_isize,
                        relativeTo: &*host.inner().unwrap().root]
                };
                new.go_to(place_then);
                let since = Instant::now() - LONGEST - Duration::from_secs(1);
                host.waits(Next::Pdf {
                    new: new.clone(),
                    place: place_then,
                    since,
                });
                let until = Instant::now() + Duration::from_secs(20);
                while !Rc::ptr_eq(&host.inner().unwrap(), &new) {
                    assert!(Instant::now() < until, "the new one never showed");
                    host.turn();
                }
                assert!(is_hand(&reached()), "the hand stays over the new one");
                let before = place();
                drag(NSPoint::new(90., 60.));
                assert!(place().x < before.x, "and moves it");
            }
            host.set_hand(false);
            assert!(within(&reached()), "{name}: the hand is put away");
        }
    }

    /// A larger or a smaller picture is looked at where the one before it
    /// was: at either end, or as far between them.
    #[test]
    fn what_is_looked_at_is_as_far_along_the_next_picture() {
        for (from, seen, whole, at) in [
            (0., 800., 2000., 0.),
            (300., 800., 2000., 0.25),
            (1200., 800., 2000., 1.),
            // Pulled past its end by the fingers, as the Mac allows.
            (1230., 800., 2000., 1.),
            (-20., 800., 2000., 0.),
            // All of it is seen, in the middle of the pane.
            (0., 800., 800., 0.5),
            (-30., 800., 740., 0.5),
        ] {
            assert_eq!(along(from, seen, whole), at, "{from} of {whole}");
        }
    }
}
