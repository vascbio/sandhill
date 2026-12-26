//! How wide a table's columns are (Juanjose, 2026-12-26): each is measured
//! in the font and the size its text is drawn in, so that the headings, the
//! numbers and the names show whole at every size General offers, and a
//! table too wide for its place scrolls sideways. Widths typed in as numbers
//! cut them at the larger sizes. What may be long without end (a list of
//! files, a reason) takes the room there is, with the whole under the
//! pointer where it ends in "…" ([`cut_text`]).

use std::cell::RefCell;
use std::collections::HashMap;

use nsh_core::element::measure_text;
use nsh_core::prelude::*;

/// How a table's text is drawn. Its size is read as it is made, so a page
/// drawn again at another size measures again.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Face {
    size: f32,
    weight: u16,
    digits: bool,
    italic: bool,
    code: bool,
}

/// Secondary text ([`super::small`]), as the Guides' tables are drawn.
pub fn words() -> Face {
    Face::sized(super::small())
}

/// A column's heading over [`words`]: semibold.
pub fn heading() -> Face {
    words().weight(600)
}

/// Numbers in [`words`]' size with digits of one width.
pub fn digits() -> Face {
    words().digits()
}

impl Face {
    pub fn sized(size: f32) -> Face {
        Face {
            size,
            weight: 400,
            digits: false,
            italic: false,
            code: false,
        }
    }

    pub fn weight(self, weight: u16) -> Face {
        Face { weight, ..self }
    }

    /// Digits of one width, as `tabular_nums` draws them.
    pub fn digits(self) -> Face {
        Face {
            digits: true,
            ..self
        }
    }

    pub fn italic(self) -> Face {
        Face {
            italic: true,
            ..self
        }
    }

    /// The code font General has.
    pub fn code(self) -> Face {
        Face { code: true, ..self }
    }

    /// The CSS `font` that `measure_text` reads. One it can't read measures
    /// at 10 without a word: `every_face_is_read` holds each to its size.
    fn css(&self) -> String {
        let family = if self.code {
            nsh_core::css_font_families(&super::mono_family())
        } else {
            super::UI_FONT.to_string()
        };
        format!(
            "{}{}{} {}px {family}",
            if self.italic { "italic " } else { "" },
            if self.digits { "tabular-nums " } else { "" },
            self.weight,
            self.size,
        )
    }

    /// How wide `text` is drawn: its widest line.
    pub fn width(&self, text: &str) -> f32 {
        // A page is drawn again at each change, its tables' words the same.
        const KEPT: usize = 4096;
        thread_local! {
            static WIDTHS: RefCell<HashMap<String, HashMap<String, f32>>> = RefCell::default();
        }
        if text.is_empty() {
            return 0.0;
        }
        let css = self.css();
        WIDTHS.with_borrow_mut(|widths| {
            let known = widths.entry(css.clone()).or_default();
            if let Some(width) = known.get(text) {
                return *width;
            }
            let width = text
                .split('\n')
                .map(|line| measure_text(&css, line).0)
                .fold(0.0, f32::max);
            if known.len() >= KEPT {
                known.clear();
            }
            known.insert(text.to_string(), width);
            width
        })
    }

    /// The widest of `texts`.
    pub fn widest<T: AsRef<str>>(&self, texts: impl IntoIterator<Item = T>) -> f32 {
        (texts.into_iter())
            .map(|text| self.width(text.as_ref()))
            .fold(0.0, f32::max)
    }
}

/// A column being measured: its heading, then what its cells hold.
#[derive(Clone, Copy, Debug)]
pub struct Column {
    widest: f32,
    least: f32,
}

/// A column under `heading`, whole.
pub fn column(heading: &str) -> Column {
    Column {
        widest: self::heading().width(heading),
        least: 0.0,
    }
}

impl Column {
    /// Never narrower than `width`, the gap to the next column counted in.
    pub fn least(self, width: f32) -> Column {
        Column {
            least: self.least.max(width),
            ..self
        }
    }

    /// Names and words, each whole.
    pub fn words<T: AsRef<str>>(self, texts: impl IntoIterator<Item = T>) -> Column {
        self.holds(words().widest(texts))
    }

    /// Numbers drawn with digits of one width, each whole.
    pub fn digits<T: AsRef<str>>(self, texts: impl IntoIterator<Item = T>) -> Column {
        self.holds(digits().widest(texts))
    }

    /// Its heading with something `width` wide beside it: a tick for all rows.
    pub fn beside_heading(self, width: f32) -> Column {
        Column {
            widest: self.widest + width,
            ..self
        }
    }

    /// Something else in its cells, `width` wide: a button, a word with a
    /// mark beside it.
    pub fn holds(self, width: f32) -> Column {
        Column {
            widest: self.widest.max(width),
            ..self
        }
    }

    /// As wide as its widest, and the gap to the next column
    /// ([`super::GAP_6`], the Guides' cells' own).
    pub fn width(self) -> f32 {
        (self.widest.ceil() + super::GAP_6).max(self.least)
    }
}

/// A mark ([`super::icon_small`]) with its gap before a word, as a state has.
pub fn mark() -> f32 {
    super::icon_small() + super::GAP_4
}

/// The boxes at the ends of a table's rows and its border, which its columns
/// don't count: a table as wide as `columns` is this wide.
pub fn with_insets(columns: f32) -> f32 {
    columns + 2.0 * super::GAP_8 + super::GAP_2
}

/// `width` given for text at the usual size, at today's: room for as many
/// letters.
pub fn letters(width: f32) -> f32 {
    let usual = super::Role::Small.at(crate::settings::DEFAULT_SIZE);
    (width * super::small() / usual).max(width).ceil()
}

/// What a control with a hairline has around its words, `pad` on each side:
/// the hairline is a whole point where the display isn't Retina.
pub fn edged(pad: f32) -> f32 {
    2.0 * (pad + 1.0)
}

/// How wide a field of a table is: what each of the column's fields holds
/// now, whole, and never less than [`letters`]. Read the values untracked,
/// so that typing doesn't draw the page again.
pub fn field<T: AsRef<str>>(values: impl IntoIterator<Item = T>, least: f32) -> f32 {
    // Its padding, its edge, and room for the caret.
    let around = edged(super::GAP_8) + super::GAP_2;
    (words().widest(values).ceil() + around).max(letters(least))
}

/// `s` on one line in the room it is given. Where that cuts it, it ends in
/// "…" and the whole is under the pointer. `style` gives its colour, or cuts
/// it in the middle; its size is [`super::small`].
pub fn cut_text(s: impl Into<String>, style: impl FnOnce(Text) -> Text) -> View {
    let s: String = s.into();
    let room = signal(f32::MAX);
    let whole = s.clone();
    let tip = dynamic(move || {
        if room.get() + 0.5 < words().width(&whole) {
            super::tip(&whole)
        } else {
            view().into_element()
        }
    });
    view()
        .min_w(px(0.0))
        .flex_shrink(1.0)
        .test_id("cut-text")
        .on_layout(move |b: &Bounds<Points>| {
            if room.get_untracked() != b.size.width.0 {
                room.set(b.size.width.0);
            }
        })
        .tooltip(tip)
        .child(style(
            text(s)
                .text_size(move || px(super::small()))
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail),
        ))
}

#[cfg(test)]
mod tests {
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;

    use super::*;

    type Named = (&'static str, fn() -> Face);

    const FACES: [Named; 8] = [
        ("words", words),
        ("heading", heading),
        ("digits", digits),
        ("label", || Face::sized(crate::look::label())),
        ("medium", || Face::sized(crate::look::label()).weight(500)),
        ("italic", || words().italic()),
        ("code", || words().code()),
        ("code heading", || heading().code()),
    ];

    /// Each face's width of one text, and two columns, said on screen.
    #[component]
    fn Widths() -> impl IntoElement {
        let faces = FACES.map(|(name, face)| format!("{name}: {}", face().width("Kill 1,111")));
        let grows = column("p").digits(["0.0123"]).width();
        let least = column("p").digits(["0.0123"]).least(200.0).width();
        view()
            .children(faces.map(text))
            .child(text(format!("grows: {grows}")))
            .child(text(format!("least: {least}")))
            .child(text(format!("typed: {}", letters(120.0))))
    }

    fn widths_at(size: f32) -> HashMap<String, f32> {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<Widths>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        let mut app = Headless::start_with_text_engine(config, move || {
            crate::look::draw_at(size);
            nsh_platform_macos::CoreTextEngine::default()
        })
        .unwrap();
        app.first_render().unwrap();
        let screen = app.screen();
        let said = screen
            .texts()
            .into_iter()
            .filter_map(|t| t.split_once(": "));
        said.map(|(name, width)| (name.to_string(), width.parse().unwrap()))
            .collect()
    }

    /// A font that can't be read measures at 10 whatever its size, and would
    /// cut the text again at the larger sizes.
    #[test]
    fn every_face_is_read() {
        let (small, large) = (widths_at(12.0), widths_at(18.0));
        for (name, _) in FACES {
            // Small text is drawn at 10 and at 16, a label at 11 and at 17.
            // The system font spaces its letters less at a larger size.
            let times = large[name] / small[name];
            assert!(
                (1.4..1.7).contains(&times),
                "{name} is {times} times as wide"
            );
        }
        assert!(small["heading"] > small["words"]);
        assert!(small["digits"] > small["words"], "a 1 is as wide as a 0");
        assert!(large["grows"] > small["grows"]);
        assert_eq!((small["least"], large["least"]), (200.0, 200.0));
        assert_eq!((small["typed"], large["typed"]), (120.0, 160.0));
    }
}
