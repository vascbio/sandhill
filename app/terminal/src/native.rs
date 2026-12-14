//! AppKit draws the whole Ghostty grid in one view. The nsh terminal
//! renderer creates separate views for the text and backgrounds of each row.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::{
        Arc, LazyLock, Mutex, Weak,
        atomic::{AtomicU32, Ordering},
    },
    time::Instant,
};

use crate::emulator::GridRow;
use ghostty_vt::key::Mods;
use nsh_base::{TerminalColor, TerminalCursor, TerminalLine, TerminalStyle};
use nsh_core::JsonValue;
use nsh_platform_macos::{
    ComponentContext, Components, NativeComponent,
    objc2::{
        AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
        rc::Retained, runtime::AnyObject,
    },
    objc2_foundation::{
        NSAttributedString, NSDictionary, NSNumber, NSObject, NSObjectProtocol, NSPoint, NSRect,
        NSSize, NSString,
    },
};
use objc2_app_kit::{
    NSAttributedStringNSStringDrawing, NSColor, NSCompositingOperation, NSEvent,
    NSEventModifierFlags, NSFont, NSFontAttributeName, NSFontManager, NSFontTraitMask,
    NSFontWeightBold, NSFontWeightRegular, NSForegroundColorAttributeName, NSRectFill,
    NSRectFillUsingOperation, NSResponder, NSStrikethroughStyleAttributeName, NSStringDrawing,
    NSTrackingArea, NSTrackingAreaOptions, NSUnderlineStyleAttributeName, NSView,
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub(crate) const COMPONENT: &str = "sandhill/ghostty-grid";

/// Register the fallback with `AppOptions::components` before mounting a
/// `GhosttyTerminal` with `native_renderer(true)`.
pub fn register_native_terminal(components: &Components) {
    components.register(
        COMPONENT,
        Rc::new(|cx| {
            let mtm = MainThreadMarker::new().expect("nsh makes native views on AppKit's thread");
            Box::new(NativeGrid(GridView::new(mtm, cx)))
        }),
    );
}

struct Frame {
    rows: Vec<GridRow>,
    cursor: Option<TerminalCursor>,
}

type SharedFrame = Mutex<Option<Arc<Frame>>>;
static FRAMES: LazyLock<Mutex<HashMap<u32, Weak<SharedFrame>>>> = LazyLock::new(Mutex::default);
static NEXT_ID: AtomicU32 = AtomicU32::new(1);

/// The engine publishes an owned screen snapshot. AppKit clones its handle
/// and releases the lock before drawing, so neither thread waits on drawing
/// or emulation.
pub(crate) struct Surface {
    pub id: u32,
    frame: Arc<SharedFrame>,
}

impl Surface {
    pub fn new() -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let frame = Arc::new(Mutex::new(None));
        FRAMES.lock().unwrap().insert(id, Arc::downgrade(&frame));
        Self { id, frame }
    }

    pub fn publish(&self, rows: Vec<GridRow>, cursor: Option<TerminalCursor>) {
        *self.frame.lock().unwrap() = Some(Arc::new(Frame { rows, cursor }));
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        FRAMES.lock().unwrap().remove(&self.id);
    }
}

struct Grid {
    cx: ComponentContext,
    frame: RefCell<Weak<SharedFrame>>,
    invalidated: RefCell<Option<Arc<Frame>>>,
    font: RefCell<Font>,
    last_size: Cell<[u32; 4]>,
    tracking: RefCell<Option<Retained<NSTrackingArea>>>,
    transparent: Cell<bool>,
}

struct Font {
    family: Option<String>,
    size: f64,
    width: f64,
    height: f64,
    /// Whether the faces draw the font's ligatures (Sandhill's General
    /// Ligatures switch).
    ligatures: bool,
    faces: [Retained<NSFont>; 4],
}

impl Font {
    fn new(
        mtm: MainThreadMarker,
        family: Option<String>,
        size: f64,
        height: f64,
        ligatures: bool,
    ) -> Self {
        let named = family
            .as_deref()
            .and_then(|name| NSFont::fontWithName_size(&NSString::from_str(name), size));
        // SAFETY: these AppKit font-weight constants are immutable.
        let regular = named.unwrap_or_else(|| {
            NSFont::monospacedSystemFontOfSize_weight(size, unsafe { NSFontWeightRegular })
        });
        let manager = NSFontManager::sharedFontManager(mtm);
        // SAFETY: this AppKit font-weight constant is immutable.
        let bold = match &family {
            Some(_) => manager.convertFont_toHaveTrait(&regular, NSFontTraitMask::BoldFontMask),
            None => NSFont::monospacedSystemFontOfSize_weight(size, unsafe { NSFontWeightBold }),
        };
        let italic = manager.convertFont_toHaveTrait(&regular, NSFontTraitMask::ItalicFontMask);
        let bold_italic = manager.convertFont_toHaveTrait(&bold, NSFontTraitMask::ItalicFontMask);
        let faces = [regular, bold, italic, bold_italic].map(|face| {
            if ligatures {
                face
            } else {
                nsh_platform_macos::without_ligatures(face)
            }
        });
        let attributes = attributes(TerminalStyle::default(), &faces[0], &NSColor::textColor());
        // SAFETY: the font and colour entries are AppKit attribute values.
        let width =
            unsafe { NSString::from_str("0000000000").sizeWithAttributes(Some(&attributes)) }.width
                / 10.0;
        Self {
            family,
            size,
            width,
            height,
            ligatures,
            faces,
        }
    }
}

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Grid]
    #[name = "SandhillGhosttyGrid"]
    struct GridView;

    unsafe impl NSObjectProtocol for GridView {}

    impl GridView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool { true }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            // SAFETY: standard superclass implementation, on AppKit's thread.
            unsafe { msg_send![super(self), setFrameSize: size] }
            self.report_size();
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn backing_properties_changed(&self) {
            // SAFETY: standard superclass implementation, on AppKit's thread.
            unsafe { msg_send![super(self), viewDidChangeBackingProperties] }
            self.report_size();
        }

        #[unsafe(method(updateTrackingAreas))]
        fn update_tracking_areas(&self) {
            // SAFETY: AppKit calls this on its main thread. This view receives
            // its own tracking events and removes the previous area first.
            unsafe { msg_send![super(self), updateTrackingAreas] }
            if let Some(old) = self.ivars().tracking.borrow_mut().take() {
                self.removeTrackingArea(&old);
            }
            let area = unsafe {
                NSTrackingArea::initWithRect_options_owner_userInfo(
                    NSTrackingArea::alloc(),
                    NSRect::ZERO,
                    NSTrackingAreaOptions::MouseMoved
                        | NSTrackingAreaOptions::InVisibleRect
                        | NSTrackingAreaOptions::ActiveInKeyWindow,
                    Some(self),
                    None,
                )
            };
            self.addTrackingArea(&area);
            self.ivars().tracking.replace(Some(area));
        }

        #[unsafe(method(mouseDown:))]
        fn left_down(&self, event: &NSEvent) { self.pointer("press", 1, event, 0.0); }
        #[unsafe(method(mouseUp:))]
        fn left_up(&self, event: &NSEvent) { self.pointer("release", 1, event, 0.0); }
        #[unsafe(method(mouseDragged:))]
        fn left_drag(&self, event: &NSEvent) { self.pointer("motion", 1, event, 0.0); }
        #[unsafe(method(rightMouseDown:))]
        fn right_down(&self, event: &NSEvent) { self.pointer("press", 2, event, 0.0); }
        #[unsafe(method(rightMouseUp:))]
        fn right_up(&self, event: &NSEvent) { self.pointer("release", 2, event, 0.0); }
        #[unsafe(method(rightMouseDragged:))]
        fn right_drag(&self, event: &NSEvent) { self.pointer("motion", 2, event, 0.0); }
        #[unsafe(method(otherMouseDown:))]
        fn middle_down(&self, event: &NSEvent) { self.pointer("press", 3, event, 0.0); }
        #[unsafe(method(otherMouseUp:))]
        fn middle_up(&self, event: &NSEvent) { self.pointer("release", 3, event, 0.0); }
        #[unsafe(method(otherMouseDragged:))]
        fn middle_drag(&self, event: &NSEvent) { self.pointer("motion", 3, event, 0.0); }
        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) { self.pointer("motion", 0, event, 0.0); }
        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            let delta = event.scrollingDeltaY();
            let lines = if event.hasPreciseScrollingDeltas() {
                delta / self.ivars().font.borrow().height
            } else { delta };
            self.pointer("wheel", 0, event, lines);
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, dirty: NSRect) {
            let start = tracing::enabled!(target: "terminal_draw", tracing::Level::TRACE).then(Instant::now);
            if !self.ivars().transparent.get() {
                NSColor::textBackgroundColor().setFill();
                NSRectFill(dirty);
            }
            let Some(frame) = self.frame_data() else { return };
            let font = self.ivars().font.borrow();
            let rows = &frame.rows;
            for (row, line) in rows.iter().enumerate() {
                let y = row_top(row, font.height);
                if y + font.height > dirty.origin.y && y < dirty.origin.y + dirty.size.height {
                    draw_line(&line.line, &font, y);
                    if let Some((left, right)) = line.selection {
                        NSColor::selectedTextBackgroundColor().colorWithAlphaComponent(0.52).setFill();
                        NSRectFillUsingOperation(NSRect::new(
                            NSPoint::new(f64::from(left) * font.width, y),
                            NSSize::new(f64::from(right - left + 1) * font.width, font.height),
                        ), NSCompositingOperation::SourceOver);
                    }
                }
            }
            if let Some(cursor) = frame.cursor {
                NSColor::textColor().colorWithAlphaComponent(0.55).setFill();
                NSRectFill(NSRect::new(
                    NSPoint::new(f64::from(cursor.col) * font.width, row_top(usize::from(cursor.row), font.height)),
                    NSSize::new(font.width, font.height),
                ));
            }
            if let Some(start) = start {
                tracing::trace!(target: "terminal_draw", draw_us = start.elapsed().as_micros(), "native draw");
            }
        }
    }
);

/// Where row `row` starts, in points from the view's top. The rows stand
/// against the top edge: the first line starts where the view does,
/// whatever its height, and the height left after the last whole line is
/// under it (Juanjose, 2026-12-14, Q1357,
/// `docs/design/terminal-redesign-plan.md`). They stood against the bottom
/// edge until then, which put up to a line of empty space above the first
/// line and moved it as the pane was dragged.
fn row_top(row: usize, line: f64) -> f64 {
    row as f64 * line
}

/// The row at `y` points from the view's top, with the share of the row
/// above `y` as its fraction: what a press there is on.
fn row_at(y: f64, line: f64) -> f64 {
    y / line
}

impl GridView {
    fn new(mtm: MainThreadMarker, cx: ComponentContext) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Grid {
            cx,
            frame: RefCell::new(Weak::new()),
            invalidated: RefCell::new(None),
            font: RefCell::new(Font::new(mtm, None, 13.0, 18.0, true)),
            last_size: Cell::new([0; 4]),
            tracking: RefCell::new(None),
            transparent: Cell::new(false),
        });
        // SAFETY: initialise NSView with an empty frame before nsh lays it out.
        unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] }
    }

    fn pointer(&self, action: &str, button: u32, event: &NSEvent, lines: f64) {
        let pt = self.convertPoint_fromView(event.locationInWindow(), None);
        let font = self.ivars().font.borrow();
        let flags = event.modifierFlags();
        let mut mods = Mods::empty();
        mods.set(Mods::SHIFT, flags.contains(NSEventModifierFlags::Shift));
        mods.set(Mods::CTRL, flags.contains(NSEventModifierFlags::Control));
        mods.set(Mods::ALT, flags.contains(NSEventModifierFlags::Option));
        mods.set(Mods::SUPER, flags.contains(NSEventModifierFlags::Command));
        self.ivars().cx.emit(
            "pointer",
            JsonValue::Array(vec![
                action.into(),
                button.into(),
                (pt.x / font.width).into(),
                row_at(pt.y, font.height).into(),
                event.timestamp().into(),
                u32::from(mods.bits()).into(),
                lines.into(),
                (NSEvent::pressedMouseButtons() != 0).into(),
            ]),
        );
    }

    fn frame_data(&self) -> Option<Arc<Frame>> {
        self.ivars()
            .frame
            .borrow()
            .upgrade()
            .and_then(|frames| frames.lock().unwrap().clone())
    }

    fn invalidate_rows(&self) {
        let latest = self.frame_data();
        let older = self.ivars().invalidated.replace(latest.clone());
        let (Some(latest), Some(older)) = (latest, older) else {
            self.setNeedsDisplay(true);
            return;
        };
        if latest.rows.len() != older.rows.len() {
            self.setNeedsDisplay(true);
            return;
        }

        let mut first = latest.rows.len();
        let mut end = 0;
        let mut include = |row| {
            first = first.min(row);
            end = end.max(row + 1);
        };
        for (row, (new, old)) in latest.rows.iter().zip(&older.rows).enumerate() {
            if new != old {
                include(row);
            }
        }
        if latest.cursor != older.cursor {
            for cursor in latest.cursor.into_iter().chain(older.cursor) {
                include(usize::from(cursor.row));
            }
        }
        if first < end {
            let height = self.ivars().font.borrow().height;
            let bounds = self.bounds().size;
            self.setNeedsDisplayInRect(NSRect::new(
                NSPoint::new(0.0, row_top(first, height)),
                NSSize::new(bounds.width, (end - first) as f64 * height),
            ));
        }
    }

    fn report_size(&self) {
        let view = self.bounds().size;
        if view.width <= 0.0 || view.height <= 0.0 {
            return;
        }
        let font = self.ivars().font.borrow();
        let scale = self
            .window()
            .map_or(1.0, |window| window.backingScaleFactor());
        let size = [
            (view.width / font.width)
                .floor()
                .clamp(1.0, f64::from(u16::MAX)) as u32,
            (view.height / font.height)
                .floor()
                .clamp(1.0, f64::from(u16::MAX)) as u32,
            (font.width * scale).round().max(1.0) as u32,
            (font.height * scale).round().max(1.0) as u32,
        ];
        if self.ivars().last_size.replace(size) != size {
            self.ivars().cx.emit("size", JsonValue::from(size.to_vec()));
        }
    }
}

struct NativeGrid(Retained<GridView>);

impl NativeComponent for NativeGrid {
    fn view(&self) -> Retained<NSView> {
        Retained::into_super(self.0.clone())
    }

    fn set_prop(&mut self, name: &str, value: Option<&JsonValue>) {
        match name {
            "transparent" => self
                .0
                .ivars()
                .transparent
                .set(value.and_then(JsonValue::as_bool).unwrap_or(false)),
            "frame" => {
                if let Some(id) = value.and_then(JsonValue::as_u64) {
                    let target = FRAMES
                        .lock()
                        .unwrap()
                        .get(&(id as u32))
                        .cloned()
                        .unwrap_or_default();
                    self.0.ivars().frame.replace(target);
                }
            }
            "family" | "size" | "height" | "ligatures" => {
                let mut font = self.0.ivars().font.borrow_mut();
                let mut family = font.family.clone();
                let mut size = font.size;
                let mut height = font.height;
                let mut ligatures = font.ligatures;
                match name {
                    "family" => family = value.and_then(JsonValue::as_str).map(str::to_owned),
                    "size" => size = value.and_then(JsonValue::as_f64).unwrap_or(13.0).max(1.0),
                    "height" => height = value.and_then(JsonValue::as_f64).unwrap_or(18.0).max(1.0),
                    "ligatures" => ligatures = value.and_then(JsonValue::as_bool).unwrap_or(true),
                    _ => unreachable!(),
                }
                *font = Font::new(self.0.mtm(), family, size, height, ligatures);
                drop(font);
                self.0.report_size();
            }
            _ => {}
        }
        self.0.setNeedsDisplay(true);
    }

    fn command(&mut self, name: &str, _: &JsonValue) {
        if name == "redraw" {
            self.0.invalidate_rows();
        }
    }
}

fn draw_line(line: &TerminalLine, font: &Font, y: f64) {
    let mut col = 0;
    for run in &line.runs {
        let style = run.style;
        let text = run.text.as_str();
        let width = UnicodeWidthStr::width(text);
        let x = col as f64 * font.width;
        col += width;
        let (fg, bg) = colors(style);
        if let Some(bg) = bg {
            bg.setFill();
            NSRectFill(NSRect::new(
                NSPoint::new(x, y),
                NSSize::new(width as f64 * font.width, font.height),
            ));
        }
        if style.hidden || text.trim().is_empty() {
            continue;
        }
        let face = &font.faces[usize::from(style.bold) + 2 * usize::from(style.italic)];
        let y = y + ((font.height - (face.ascender() - face.descender())) / 2.0).max(0.0);
        let attrs = attributes(style, face, &fg);
        if text.is_ascii() {
            draw_text(text, &attrs, x, y);
        } else {
            // A fallback font's advances need not match the grid. Keep
            // every grapheme at its own column when using that font.
            let mut x = x;
            for cluster in text.graphemes(true) {
                draw_text(cluster, &attrs, x, y);
                x += UnicodeWidthStr::width(cluster) as f64 * font.width;
            }
        }
    }
}

fn colors(style: TerminalStyle) -> (Retained<NSColor>, Option<Retained<NSColor>>) {
    let fg = style.fg.and_then(color).unwrap_or_else(NSColor::textColor);
    let bg = style.bg.and_then(color);
    let (fg, bg) = if style.inverse {
        (bg.unwrap_or_else(NSColor::textBackgroundColor), Some(fg))
    } else {
        (fg, bg)
    };
    (
        if style.dim {
            fg.colorWithAlphaComponent(0.6)
        } else {
            fg
        },
        bg,
    )
}

fn color(color: TerminalColor) -> Option<Retained<NSColor>> {
    let TerminalColor::Rgb(r, g, b) = color else {
        return None;
    };
    Some(NSColor::colorWithSRGBRed_green_blue_alpha(
        f64::from(r) / 255.0,
        f64::from(g) / 255.0,
        f64::from(b) / 255.0,
        1.0,
    ))
}

fn attributes(
    style: TerminalStyle,
    font: &NSFont,
    fg: &NSColor,
) -> Retained<NSDictionary<NSString, AnyObject>> {
    // SAFETY: AppKit exports immutable keys for attributed strings.
    unsafe {
        let one = NSNumber::new_i32(1);
        let mut keys = vec![NSFontAttributeName, NSForegroundColorAttributeName];
        let mut values: Vec<&AnyObject> = vec![font, fg];
        if style.underline {
            keys.push(NSUnderlineStyleAttributeName);
            values.push(&one);
        }
        if style.strikethrough {
            keys.push(NSStrikethroughStyleAttributeName);
            values.push(&one);
        }
        NSDictionary::from_slices(&keys, &values)
    }
}

fn draw_text(text: &str, attrs: &NSDictionary<NSString, AnyObject>, x: f64, y: f64) {
    // SAFETY: the dictionary has the appropriate class for each AppKit key.
    let text = unsafe {
        NSAttributedString::initWithString_attributes(
            NSAttributedString::alloc(),
            &NSString::from_str(text),
            Some(attrs),
        )
    };
    text.drawAtPoint(NSPoint::new(x, y));
}

#[cfg(test)]
mod tests {
    use super::{row_at, row_top};

    /// How many whole lines fit, as `report_size` counts them.
    fn rows(height: f64, line: f64) -> usize {
        (height / line).floor().max(1.0) as usize
    }

    /// Juanjose, 2026-12-14 (Q1357): the height that doesn't make a whole
    /// line is under the last line. The first line starts at the view's
    /// top at every height; it used to start up to a line lower, and moved
    /// by 19 points when the pane grew by one.
    #[test]
    fn the_first_line_starts_at_the_top_and_the_leftover_is_under_the_last() {
        let line = 20.0;
        for tenths in 2000..=2800 {
            let height = f64::from(tenths) / 10.0;
            let rows = rows(height, line);
            assert_eq!(row_top(0, line), 0.0, "at {height}");
            let end = row_top(rows, line);
            let leftover = height - end;
            assert!((0.0..line).contains(&leftover), "{leftover} at {height}");
        }
        // The heights measured in the test app: 252.5 points left 12.5
        // above the first line, 259.5 left 19.5 and 260.5 left 0.5.
        for (height, under) in [(252.5, 12.5), (259.5, 19.5), (260.5, 0.5)] {
            assert_eq!(height - row_top(rows(height, line), line), under);
        }
    }

    /// A press lands on the row drawn under it.
    #[test]
    fn a_press_is_on_the_row_drawn_there() {
        for line in [17.0, 20.0, 21.0, 34.0] {
            for row in 0..40 {
                let top = row_top(row, line);
                assert_eq!(row_at(top, line).floor() as usize, row);
                assert_eq!(row_at(top + line - 0.5, line).floor() as usize, row);
            }
        }
    }
}
