//! How wide a table's columns are (Juanjose, 2026-12-26): each is measured
//! in the font and the size its text is drawn in, so that the headings, the
//! numbers and the names show whole at every size General offers, and a
//! table too wide for its place scrolls sideways. Widths typed in as numbers
//! cut them at the larger sizes. What may be long without end (a list of
//! files, a reason) takes the room there is, with the whole under the
//! pointer where it ends in "…" ([`cut_text`]).

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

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

    /// The width of each letter on the keyboard, measured once.
    pub fn letters(self) -> Letters {
        thread_local! {
            static LETTERS: RefCell<HashMap<String, Rc<[f32; 128]>>> = RefCell::default();
        }
        let css = self.css();
        let widths = LETTERS.with_borrow_mut(|known| {
            let measured = || {
                Rc::new(std::array::from_fn(|at| {
                    let letter = char::from(at as u8);
                    let letter = if letter.is_control() { ' ' } else { letter };
                    measure_text(&css, letter.encode_utf8(&mut [0; 4])).0
                }))
            };
            (known.entry(css.clone()).or_insert_with(measured)).clone()
        });
        Letters { face: self, widths }
    }

    /// The widest of texts that may be thousands: only a few are measured.
    pub fn widest_of_many<'t>(self, texts: impl IntoIterator<Item = &'t str>) -> f32 {
        let mut sample = Sample::default();
        sample.add(self, (), texts.into_iter().map(Cow::Borrowed));
        sample.widest(self, &()).unwrap_or_default()
    }

    /// The widest of `texts`.
    pub fn widest<T: AsRef<str>>(&self, texts: impl IntoIterator<Item = T>) -> f32 {
        (texts.into_iter())
            .map(|text| self.width(text.as_ref()))
            .fold(0.0, f32::max)
    }
}

/// A text's width by its letters', one after the other. Measuring takes 25
/// microseconds or more a text, half a second for the titles of a table with
/// 20,000 columns, and this a hundredth of it. Most letters are drawn a
/// little closer together; a few pairs, as "77" and "rf", stand a fraction
/// of a point further apart.
pub struct Letters {
    face: Face,
    widths: Rc<[f32; 128]>,
}

impl Letters {
    pub fn width(&self, text: &str) -> f32 {
        // Chinese gets a little space beside Latin letters: measured.
        if !text.is_ascii() {
            return self.face.width(text);
        }
        (text.bytes())
            .map(|letter| self.widths[usize::from(letter)])
            .sum()
    }

    /// Room for `text` whole, measured.
    pub fn room(&self, text: &str) -> f32 {
        self.width(text).max(self.face.width(text))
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

/// What the columns of a table read a block of rows at a time are measured
/// by: the few widest texts in each, of the first rows read that had it. Rows
/// scrolled to later change nothing, so that no column moves under the
/// pointer.
#[derive(Default)]
pub struct Sample<K> {
    columns: HashMap<K, Few>,
    grows: bool,
}

#[derive(Default)]
struct Few {
    /// Whether a block had the column: what is known of it before that
    /// ([`Sample::add`]) doesn't stand for its rows.
    read: bool,
    texts: Vec<String>,
}

impl<K: Eq + Hash> Sample<K> {
    /// Other rows come next (a sort, a filter, a run): a column may widen
    /// for them. It never narrows.
    pub fn other_rows(&mut self) {
        self.grows = true;
    }

    /// The block that came has been read.
    pub fn read_all(&mut self) {
        self.grows = false;
    }

    /// Column `key`'s texts in the block that came, drawn in `face`. Left
    /// alone where the column was read before.
    pub fn read<'t>(&mut self, face: Face, key: K, texts: impl IntoIterator<Item = Cow<'t, str>>) {
        if self.wants(&key) {
            let few = self.columns.entry(key).or_default();
            few.read = true;
            few.add(face, texts);
        }
    }

    /// Whether the block that came has something to say of column `key`.
    pub fn wants(&self, key: &K) -> bool {
        self.grows || !self.columns.get(key).is_some_and(|few| few.read)
    }

    /// More texts that column `key` holds, whatever block has them.
    pub fn add<'t>(&mut self, face: Face, key: K, texts: impl IntoIterator<Item = Cow<'t, str>>) {
        self.columns.entry(key).or_default().add(face, texts);
    }

    /// Room for the widest text known of column `key`, drawn in `face`;
    /// `None` until one is.
    pub fn widest(&self, face: Face, key: &K) -> Option<f32> {
        let few = self.columns.get(key)?;
        let letters = face.letters();
        let widths = few.texts.iter().map(|text| letters.room(text));
        Some(widths.fold(0.0, f32::max))
    }
}

impl Few {
    /// How many texts of a column are measured: the widest by their letters.
    const MOST: usize = 3;
    /// More letters than any column has room for.
    const LETTERS: usize = 400;

    fn add<'t>(&mut self, face: Face, texts: impl IntoIterator<Item = Cow<'t, str>>) {
        let letters = face.letters();
        let mut widest: Vec<(f32, String)> = (self.texts.drain(..))
            .map(|text| (letters.width(&text), text))
            .collect();
        for text in texts {
            let text = match text.char_indices().nth(Self::LETTERS) {
                Some((end, _)) => &text[..end],
                None => &text,
            };
            let width = letters.width(text);
            let at = widest.partition_point(|(w, _)| *w >= width);
            if at < Self::MOST && !widest.iter().any(|(_, known)| known == text) {
                widest.insert(at, (width, text.to_string()));
                widest.truncate(Self::MOST);
            }
        }
        self.texts = widest.into_iter().map(|(_, text)| text).collect();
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

    /// The few texts measured of a column are as wide as all of them, and
    /// few however many there are; rows scrolled to change nothing.
    #[component]
    fn Sampled() -> impl IntoElement {
        use proptest::prelude::*;
        let words = "[ -~]{0,40}|[A-Z]{2,6}[0-9]{1,5}(-[A-Z]{2}[0-9])?|[ -~é-ώ一-十]{0,40}";
        let mut runner = proptest::test_runner::TestRunner::new(ProptestConfig {
            source_file: Some(file!()),
            ..ProptestConfig::default()
        });
        let faces = [0, 1].map(|digits| {
            move |size: f32| match digits {
                0 => Face::sized(size).weight(500),
                _ => Face::sized(size).digits(),
            }
        });
        let texts = prop::collection::vec(words, 1..60);
        let held = runner.run(&(0..2_usize, 10_u8..=18, texts), |(face, size, texts)| {
            let face = faces[face](size.into());
            let mut sample = Sample::default();
            let (first, more) = texts.split_at(texts.len() / 2);
            let said = |texts: &[String]| -> Vec<Cow<str>> {
                texts.iter().cloned().map(Cow::Owned).collect()
            };
            sample.read(face, 0, said(first));
            let start = sample.widest(face, &0);
            // Rows scrolled to change nothing.
            sample.read_all();
            sample.read(face, 0, said(more));
            prop_assert_eq!(sample.widest(face, &0), start);
            sample.other_rows();
            sample.read(face, 0, said(more));
            prop_assert!(sample.columns[&0].texts.len() <= Few::MOST);
            let (all, few) = (face.widest(&texts), sample.widest(face, &0).unwrap());
            prop_assert!(all <= few + 1.0, "{few} of {all}");
            Ok(())
        });
        text(held.map_or_else(|e| e.to_string(), |()| "held".to_string()))
    }

    #[test]
    fn a_few_texts_are_as_wide_as_all_of_them() {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<Sampled>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        let mut app =
            Headless::start_with_text_engine(config, nsh_platform_macos::CoreTextEngine::default)
                .unwrap();
        // The weekly run's 10,000 cases take half a minute.
        let long = std::time::Duration::from_secs(300);
        let held = app.wait_for_within("text:held", long);
        held.unwrap_or_else(|_| panic!("{:?}", app.screen().texts()));
    }
}
