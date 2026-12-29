//! What the Windows window is made of, in its pixels: a bar with the title and buttons,
//! and under it the phone, or only its screen. The window has no frame of Windows' own,
//! so this file says where all of it is, what a press at a point is for, and scales the
//! pictures. The window (window_windows.rs) draws them and does as it's told. Nothing
//! here asks Windows for anything, so its tests run on a Mac too.

use super::controls::Action;
use super::frames::Shape;

/// A rectangle of the window's pixels, from its top left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Px {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Px {
    pub fn has(&self, x: i32, y: i32) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// Opens the menu of everything.
    Menu,
    Minimize,
    Close,
    Do(Action),
    Location,
}

impl Button {
    /// What the bar can have under its title, in the order it has them.
    pub const CHOICES: [Button; 16] = [
        Button::Do(Action::Back),
        Button::Do(Action::Home),
        Button::Do(Action::Recents),
        Button::Do(Action::Notifications),
        Button::Do(Action::Settings),
        Button::Do(Action::VolumeUp),
        Button::Do(Action::VolumeDown),
        Button::Do(Action::Mute),
        Button::Location,
        Button::Do(Action::Screenshot),
        Button::Do(Action::AndroidScreenshot),
        Button::Do(Action::RotateLeft),
        Button::Do(Action::RotateRight),
        Button::Do(Action::Power),
        Button::Do(Action::Lock),
        Button::Do(Action::PowerMenu),
    ];

    /// The name it is saved by.
    fn id(self) -> &'static str {
        match self {
            Button::Do(a) => a.name(),
            Button::Location => "location",
            Button::Menu | Button::Minimize | Button::Close => "",
        }
    }
}

/// The buttons under the bar's title: which the user chose, and whether they show.
#[derive(Clone, Debug, PartialEq)]
pub struct Tools {
    pub shown: bool,
    pub buttons: Vec<Button>,
}

impl Default for Tools {
    /// The Mac toolbar's.
    fn default() -> Tools {
        use Action::*;
        let has = |b: &Button| matches!(b, Button::Location | Button::Do(Back | Home | Recents | Screenshot | RotateRight | Power));
        Tools { shown: true, buttons: Button::CHOICES.into_iter().filter(has).collect() }
    }
}

impl Tools {
    pub fn now(&self) -> &[Button] {
        if self.shown { &self.buttons } else { &[] }
    }

    /// From the file's text. What it doesn't say is as at first.
    pub fn parse(text: &str) -> Tools {
        let mut t = Tools::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            match key.trim() {
                "toolbar" => t.shown = value.trim() != "off",
                "buttons" => t.buttons = Button::CHOICES.into_iter().filter(|b| value.split(',').any(|v| v.trim() == b.id())).collect(),
                _ => {}
            }
        }
        t
    }

    pub fn text(&self) -> String {
        let ids: Vec<&str> = self.buttons.iter().map(|b| b.id()).collect();
        format!("toolbar={}\nbuttons={}\n", if self.shown { "on" } else { "off" }, ids.join(","))
    }
}

/// Sizes at 96 dots an inch; a screen with more has them larger.
const TITLE_ROW: f64 = 36.0;
const TOOL_ROW: f64 = 40.0;
const BUTTON: f64 = 36.0;
const EDGE: f64 = 6.0;
const CORNER: f64 = 24.0;
/// The bar is never narrower: the usual buttons and a word of title fit.
const NARROWEST: f64 = 7.0 * BUTTON + 16.0;

/// What a point of the window is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Button(Button),
    Screen,
    /// The bar or the phone's body: it moves the window.
    Grip,
    /// Edges to resize it by.
    Left,
    Right,
    Bottom,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub size: (i32, i32),
    pub bar: Px,
    /// The phone, or its screen without one.
    pub body: Px,
    pub screen: Px,
    pub framed: bool,
    /// It fills the PC's screen, with black around the phone and the bar over it, if that
    /// is out.
    pub full: bool,
    pub buttons: Vec<(Button, Px)>,
    pub title: Px,
    /// Pixels to one at 96 dots an inch.
    pub unit: f64,
}

impl Layout {
    /// The window for a device of this `shape` at `scale` pixels to one of the device's,
    /// with these `tools` under the bar's title.
    pub fn new(shape: &Shape, scale: f64, unit: f64, tools: &[Button]) -> Layout {
        let sw = whole(shape.size.0 * scale);
        let w = width(sw, unit);
        let (bar, buttons, title) = bar(w, unit, tools);
        let (body, screen) = phone(shape, scale, (w - sw) / 2, bar.h);
        Layout { size: (w, body.y + body.h), bar, body, screen, framed: shape.body != shape.screen, full: false, buttons, title, unit }
    }

    /// The window on all of a PC's screen of `size` pixels. The bar is out if there are
    /// `tools`, though it may be none of them.
    pub fn full(shape: &Shape, size: (i32, i32), unit: f64, tools: Option<&[Button]>) -> Layout {
        let scale = (size.0 as f64 / shape.size.0.max(1.0)).min(size.1 as f64 / shape.size.1.max(1.0));
        let (w, h) = (whole(shape.size.0 * scale), whole(shape.size.1 * scale));
        let (body, screen) = phone(shape, scale, ((size.0 - w) / 2).max(0), ((size.1 - h) / 2).max(0));
        // Rounding may have it a pixel larger than there's room for.
        let within = |r: Px| Px { w: r.w.min(size.0 - r.x), h: r.h.min(size.1 - r.y), ..r };
        // All in the bar are in the menu too: on a screen too small for them, only the title.
        let fits = |t: &&[Button]| bar_height(t.len().div_ceil(in_a_row(size.0, unit)), unit) <= size.1 / 2;
        let (bar, buttons, title) = tools.map(|t| bar(size.0, unit, Some(t).filter(fits).unwrap_or(&[]))).unwrap_or_default();
        Layout { size, bar, body: within(body), screen: within(screen), framed: shape.body != shape.screen, full: true, buttons, title, unit }
    }

    pub fn button(&self, b: Button) -> Px {
        self.buttons.iter().find(|(have, _)| *have == b).map_or(Px::default(), |(_, r)| *r)
    }

    pub fn at(&self, x: i32, y: i32) -> Part {
        if let Some((b, _)) = self.buttons.iter().find(|(_, r)| r.has(x, y)) {
            return Part::Button(*b);
        }
        if self.bar.has(x, y) {
            return Part::Grip;
        }
        if self.full {
            return if self.screen.has(x, y) { Part::Screen } else { Part::Grip };
        }
        // Thinner where the edge is the screen's, which has touches of its own there.
        let edge = ((if self.framed { EDGE } else { EDGE / 2.0 }) * self.unit) as i32;
        let corner = (CORNER * self.unit) as i32;
        let r = self.body;
        let (left, right, bottom) = (x - r.x, r.x + r.w - 1 - x, r.y + r.h - 1 - y);
        let on_screen = self.screen.has(x, y) && (self.framed || (left >= edge && right >= edge && bottom >= edge));
        if on_screen {
            Part::Screen
        } else if bottom < corner && left < corner {
            Part::BottomLeft
        } else if bottom < corner && right < corner {
            Part::BottomRight
        } else if bottom < edge {
            Part::Bottom
        } else if left < edge {
            Part::Left
        } else if right < edge {
            Part::Right
        } else {
            Part::Grip
        }
    }

    /// A point of the window as fractions of the picture on the screen.
    pub fn on_picture(&self, x: i32, y: i32) -> (f64, f64) {
        let r = self.screen;
        ((x - r.x) as f64 / r.w as f64, (y - r.y) as f64 / r.h as f64)
    }
}

fn whole(v: f64) -> i32 {
    (v.round() as i32).max(1)
}

/// The window's width for a phone `phone` pixels wide.
fn width(phone: i32, unit: f64) -> i32 {
    phone.max(whole(NARROWEST * unit))
}

/// How many of the buttons a row of a bar this wide holds.
fn in_a_row(w: i32, unit: f64) -> usize {
    let b = whole(BUTTON * unit);
    ((w - (whole(TOOL_ROW * unit) - b)) / b).max(1) as usize
}

fn bar_height(rows: usize, unit: f64) -> i32 {
    whole(TITLE_ROW * unit) + rows as i32 * whole(TOOL_ROW * unit)
}

/// The bar, its buttons and its title's place.
fn bar(w: i32, unit: f64, tools: &[Button]) -> (Px, Vec<(Button, Px)>, Px) {
    let (b, row, tool_row) = (whole(BUTTON * unit), whole(TITLE_ROW * unit), whole(TOOL_ROW * unit));
    let per_row = in_a_row(w, unit);
    let bar = Px { x: 0, y: 0, w, h: bar_height(tools.len().div_ceil(per_row), unit) };
    let pad = (tool_row - b) / 2;
    let down = if tools.is_empty() { 0 } else { pad / 2 };
    let top = |x: i32| Px { x, y: down, w: b, h: b.min(row) };
    let mut buttons = vec![(Button::Menu, top(pad)), (Button::Minimize, top(w - pad - 2 * b)), (Button::Close, top(w - pad - b))];
    for (tools, i) in tools.chunks(per_row).zip(0..) {
        let left = (w - b * tools.len() as i32) / 2;
        buttons.extend(tools.iter().zip(0..).map(|(&t, n)| (t, Px { x: left + n * b, y: row + i * tool_row + pad, w: b, h: b })));
    }
    (bar, buttons, Px { x: pad + b, y: down, w: w - 2 * pad - 3 * b, h: row })
}

/// The phone's body, or its screen without one, and its screen, with the top left of the
/// phone and its keys at (left, top).
fn phone(shape: &Shape, scale: f64, left: i32, top: i32) -> (Px, Px) {
    // The body begins at a whole pixel, so that nothing is blurred at a pixel to a pixel.
    let b = shape.body;
    let body = Px { x: left, y: top + (b.y * scale).round() as i32, w: whole(shape.size.0 * scale), h: whole(b.h * scale) };
    let r = shape.screen;
    // Out to whole pixels, as the frame's soft inner edge has the screen under it; but if
    // it has as many as it is long, those.
    let side = |from: f64, long: f64, all: i32| {
        let (from, long) = (from * scale, long * scale);
        if (long - long.round()).abs() < 1e-6 {
            let long = whole(long).min(all);
            return ((from.round() as i32).min(all - long), long);
        }
        let start = (from + 1e-6).floor() as i32;
        (start, (((from + long - 1e-6).ceil() as i32).min(all) - start).max(1))
    };
    let ((x, w), (y, h)) = (side(r.x - b.x, r.w, body.w), side(r.y - b.y, r.h, body.h));
    (body, Px { x: body.x + x, y: body.y + y, w, h })
}

/// The scale at which a device of this shape, with a bar of this many `tools`, fits `room`.
pub fn fitting(shape: &Shape, room: (f64, f64), unit: f64, tools: usize) -> f64 {
    let least = if tools == 0 { 0 } else { 1 };
    let with = |rows: usize| (room.0 / shape.size.0.max(1.0)).min((room.1 - bar_height(rows, unit) as f64) / shape.size.1.max(1.0)).max(SMALLEST);
    // More rows make the phone smaller, and so the bar narrower.
    let fits = |&rows: &usize| tools.div_ceil(in_a_row(width(whole(shape.size.0 * with(rows)), unit), unit)) <= rows;
    with((least..=tools).find(fits).unwrap_or(tools))
}

/// No smaller than anyone could use, whatever the screen.
pub const SMALLEST: f64 = 0.05;

/// Rows of 4-byte pixels.
#[derive(Clone, Copy)]
pub struct Rows<'a> {
    pub data: &'a [u8],
    pub stride: usize,
    pub w: usize,
    pub h: usize,
}

/// What each pixel of a side `to` long takes from one `from` long: where that starts, and
/// `taps` weights that add up to ONE. Made smaller, each is the mean of those it covers;
/// larger, between the nearest two.
struct Taps {
    starts: Vec<usize>,
    weights: Vec<u16>,
    taps: usize,
}
/// So that a byte times it is a u16, of which a PC's vectors hold eight.
const ONE: u16 = 256;

impl Taps {
    fn new(from: usize, to: usize) -> Taps {
        let ratio = from as f64 / to as f64;
        let taps = if ratio > 1.0 { ratio.ceil() as usize + 1 } else { 2 }.min(from);
        let (mut starts, mut weights) = (Vec::with_capacity(to), Vec::with_capacity(to * taps));
        for d in 0..to {
            let (a, b) = if ratio > 1.0 {
                (d as f64 * ratio, (d + 1) as f64 * ratio)
            } else {
                let middle = (d as f64 + 0.5) * ratio;
                (middle - 0.5, middle + 0.5)
            };
            let start = (a.max(0.0) as usize).min(from - taps);
            // By where each pixel's share ends, so that they add up to all of it.
            let mut done = 0;
            for t in start..start + taps {
                // The first and last pixels go on beyond the picture's edges.
                let end = if t + 1 == from { 1.0 } else { (((t + 1) as f64 - a) / (b - a)).clamp(0.0, 1.0) };
                let end = (end * ONE as f64).round() as u16;
                weights.push(end - done);
                done = end;
            }
            starts.push(start);
        }
        Taps { starts, weights, taps }
    }
}

/// `from`, `w` by `h` pixels large. `swap`: with each pixel's first and third bytes
/// exchanged.
pub fn scaled(from: Rows, w: usize, h: usize, swap: bool) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    if from.w == 0 || from.h == 0 || w == 0 || h == 0 {
        return out;
    }
    let (across, down) = (Taps::new(from.w, w), Taps::new(from.h, h));
    // A phone's whole screen is a few milliseconds' work: shared.
    let threads = if from.w * from.h > 500_000 { 4 } else { 1 };
    let band = h.div_ceil(threads);
    let work = |first: usize, out: &mut [u8]| {
        let mut sums = vec![0u16; from.w * 4];
        let mut line = vec![[0f32; 4]; from.w];
        for (i, row) in out.chunks_exact_mut(w * 4).enumerate() {
            let y = first + i;
            if from.h == h && from.w == w {
                row.copy_from_slice(&from.data[y * from.stride..][..w * 4]);
            } else {
                sums.fill(0);
                for (&weight, t) in down.weights[y * down.taps..][..down.taps].iter().zip(down.starts[y]..) {
                    if weight != 0 {
                        for (sum, &v) in sums.iter_mut().zip(&from.data[t * from.stride..][..from.w * 4]) {
                            *sum = sum.wrapping_add(v as u16 * weight); // never more than 255 * ONE
                        }
                    }
                }
                for (l, s) in line.iter_mut().zip(sums.chunks_exact(4)) {
                    *l = [s[0] as f32, s[1] as f32, s[2] as f32, s[3] as f32];
                }
                for (x, p) in row.chunks_exact_mut(4).enumerate() {
                    let mut sum = [0.5 * ONE as f32 * ONE as f32; 4];
                    for (&weight, l) in across.weights[x * across.taps..][..across.taps].iter().zip(&line[across.starts[x]..]) {
                        for c in 0..4 {
                            sum[c] += l[c] * weight as f32;
                        }
                    }
                    for c in 0..4 {
                        p[c] = (sum[c] as u32 >> 16) as u8;
                    }
                }
            }
            if swap {
                row.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
            }
        }
    };
    if threads == 1 {
        work(0, &mut out);
    } else {
        std::thread::scope(|s| {
            for (i, part) in out.chunks_mut(band * w * 4).enumerate() {
                let work = &work;
                s.spawn(move || work(i * band, part));
            }
        });
    }
    out
}

/// `over`, with its alpha multiplied in, on top of `under`.
pub fn blend(under: &mut [u8], over: [u8; 4]) {
    let rest = 255 - over[3] as u32;
    for (u, o) in under.iter_mut().zip(over) {
        *u = (o as u32 + (*u as u32 * rest + 127) / 255).min(255) as u8;
    }
}

/// How much of the pixel at (x, y) is in the rectangle `r` with corners of this radius.
pub fn covered(r: Px, radius: f64, x: i32, y: i32) -> f64 {
    let (hw, hh) = (r.w as f64 / 2.0, r.h as f64 / 2.0);
    let radius = radius.min(hw).min(hh);
    let dx = ((x - r.x) as f64 + 0.5 - hw).abs() - (hw - radius);
    let dy = ((y - r.y) as f64 + 0.5 - hh).abs() - (hh - radius);
    let out = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius;
    (0.5 - out).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::super::Display;
    use super::super::frames::{FRAMES, Frame, Look};
    use super::*;

    const PHONE: Display = Display { width: 1080, height: 2400, dpi: 420 };

    fn layout(frame: Option<&'static Frame>, turns: u8, scale: f64, unit: f64) -> Layout {
        Layout::new(&Shape::new(Look { frame, hole: true }, PHONE, turns), scale, unit, &Tools::default().buttons)
    }

    fn inside(r: Px, of: Px) -> bool {
        of.has(r.x, r.y) && of.has(r.x + r.w - 1, r.y + r.h - 1)
    }

    /// Each button is on the bar, answers a press, and is on no other.
    fn check_buttons(l: &Layout) {
        for (i, (b, r)) in l.buttons.iter().enumerate() {
            assert!(inside(*r, l.bar), "{b:?} {l:?}");
            assert_eq!(l.at(r.x + r.w / 2, r.y + r.h / 2), Part::Button(*b));
            assert!(!l.buttons[..i].iter().any(|(_, o)| o.has(r.x, r.y) || o.has(r.x + r.w - 1, r.y)), "{b:?} is on another");
        }
    }

    #[test]
    fn any_buttons_fit() {
        for unit in [1.0, 1.25, 1.5, 2.0] {
            for n in 0..=Button::CHOICES.len() {
                let tools = &Button::CHOICES[..n];
                for (turns, frame) in [(0, None), (1, None), (0, Some(&FRAMES[0]))] {
                    let shape = Shape::new(Look { frame, hole: true }, PHONE, turns);
                    for room in [(1900.0, 1000.0), (1200.0, 700.0), (2500.0, 1400.0)] {
                        let l = Layout::new(&shape, fitting(&shape, room, unit, n), unit, tools);
                        check_buttons(&l);
                        assert_eq!(l.buttons.len(), n + 3);
                        assert!(l.size.1 as f64 <= room.1 + 1.0 && l.body.y >= l.bar.h, "{n} {l:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_full_screen_is_the_phone_s() {
        for (w, h) in [(1920, 1080), (2560, 1600), (1080, 1920)] {
            for turns in 0..4 {
                for frame in [None, Some(&FRAMES[0])] {
                    let shape = Shape::new(Look { frame, hole: true }, PHONE, turns);
                    let all = Px { x: 0, y: 0, w, h };
                    let l = Layout::full(&shape, (w, h), 1.25, None);
                    assert!(l.size == (w, h) && l.buttons.is_empty() && inside(l.body, all) && inside(l.screen, l.body), "{l:?}");
                    assert!(l.body.w >= w - 2 || l.body.y + l.body.h >= h - 20, "{l:?}");
                    let (x, y) = (l.screen.x + l.screen.w / 2, l.screen.y + l.screen.h - 1);
                    assert_eq!((l.at(x, y), l.at(l.screen.x, y - 9)), (Part::Screen, Part::Screen), "no edge resizes it");
                    let with = Layout::full(&shape, (w, h), 1.25, Some(&Button::CHOICES));
                    check_buttons(&with);
                    assert_eq!((with.body, with.screen, with.at(with.title.x + 9, 9)), (l.body, l.screen, Part::Grip), "the bar is over it");
                }
            }
        }
    }

    #[test]
    fn a_bar_is_never_more_than_the_screen() {
        let shape = Shape::new(Look { frame: None, hole: true }, PHONE, 0);
        for unit in [1.0, 2.0, 3.5, 5.0] {
            let l = Layout::full(&shape, (1280, 720), unit, Some(&Button::CHOICES));
            assert!(l.bar.h <= 360, "{unit}: {:?}", l.bar);
            check_buttons(&l);
        }
    }

    #[test]
    fn the_buttons_chosen_are_kept() {
        let usual = Tools::default();
        assert_eq!(usual.buttons.len(), 7);
        assert_eq!((Tools::parse(""), Tools::parse(&usual.text())), (usual.clone(), usual.clone()));
        let mine = Tools { shown: false, buttons: vec![Button::Do(Action::Mute), Button::Location] };
        assert_eq!((Tools::parse(&mine.text()), mine.now().len()), (mine.clone(), 0));
        assert_eq!(Tools::parse("buttons=location, mute,teleport\ntoolbar=off\nnew=1").buttons, mine.buttons, "in the bar's order");
        assert!(Tools::parse("buttons=").buttons.is_empty());
    }

    #[test]
    fn everything_has_its_place() {
        for unit in [1.0, 1.25, 1.5, 2.0] {
            for turns in 0..4 {
                for frame in [None, Some(&FRAMES[0])] {
                    for scale in [0.15, 0.4, 1.0] {
                        let l = layout(frame, turns, scale, unit);
                        let all = Px { x: 0, y: 0, w: l.size.0, h: l.size.1 };
                        assert!(inside(l.body, all) && inside(l.screen, l.body), "{l:?}");
                        assert!(l.body.y >= l.bar.h && l.title.w > 0);
                        check_buttons(&l);
                        let (x, y) = (l.screen.x + l.screen.w / 2, l.screen.y + l.screen.h / 2);
                        assert_eq!(l.at(x, y), Part::Screen);
                        let (u, v) = l.on_picture(x, y);
                        assert!((u - 0.5).abs() < 0.01 && (v - 0.5).abs() < 0.01);
                    }
                }
            }
        }
    }

    #[test]
    fn edges_resize_and_the_rest_moves() {
        for frame in [None, Some(&FRAMES[0])] {
            let l = layout(frame, 0, 0.4, 1.0);
            let b = l.body;
            let (mid, low) = (b.y + b.h / 2, b.y + b.h - 1);
            assert_eq!(l.at(b.x, mid), Part::Left);
            assert_eq!(l.at(b.x + b.w - 1, mid), Part::Right);
            assert_eq!(l.at(b.x + b.w / 2, low), Part::Bottom);
            assert_eq!(l.at(b.x, low), Part::BottomLeft);
            assert_eq!(l.at(b.x + b.w - 1, low), Part::BottomRight);
            assert_eq!(l.at(l.title.x + 5, l.title.y + 5), Part::Grip);
        }
        let l = layout(Some(&FRAMES[0]), 0, 0.4, 1.0);
        assert_eq!(l.at(l.body.x + l.body.w / 2, l.body.y + 10), Part::Grip, "the phone's body");
    }

    /// Pixel Accurate, and half of it: the picture isn't scaled by a row or column more.
    #[test]
    fn a_pixel_is_a_pixel() {
        for turns in 0..4 {
            for frame in [None, Some(&FRAMES[0]), Some(&FRAMES[10])] {
                let shape = Shape::new(Look { frame, hole: true }, PHONE, turns);
                for scale in [1.0, 0.5] {
                    let l = Layout::new(&shape, scale, 1.25, &[]);
                    assert_eq!((l.screen.w as f64, l.screen.h as f64), (shape.screen.w * scale, shape.screen.h * scale));
                }
            }
        }
    }

    #[test]
    fn it_fits_the_room() {
        for turns in 0..4 {
            let shape = Shape::new(Look { frame: Some(&FRAMES[0]), hole: true }, PHONE, turns);
            let l = Layout::new(&shape, fitting(&shape, (1900.0, 1000.0), 1.0, 0), 1.0, &[]);
            assert!(l.size.0 <= 1901 && l.size.1 <= 1001 && (l.size.0 >= 1899 || l.size.1 >= 999), "{:?}", l.size);
        }
    }

    #[test]
    fn scaling_keeps_the_picture() {
        // One colour stays exactly that, at any size.
        let flat: Vec<u8> = [10, 200, 255, 255].repeat(97 * 211);
        let rows = |data, w, h| Rows { data, stride: w * 4, w, h };
        for (w, h) in [(97, 211), (43, 95), (200, 300), (1, 1), (96, 210)] {
            assert!(scaled(rows(&flat, 97, 211), w, h, false).chunks_exact(4).all(|p| p == [10, 200, 255, 255]), "{w}x{h}");
        }
        assert_eq!(&scaled(rows(&flat, 97, 211), 3, 3, true)[..4], [255, 200, 10, 255]);
        // At its own size it's the same, and at half each is the mean of four.
        let noise: Vec<u8> = (0..64 * 64 * 4).map(|i: u32| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
        assert_eq!(scaled(rows(&noise, 64, 64), 64, 64, false), noise);
        let half = scaled(rows(&noise, 64, 64), 32, 32, false);
        let mean = [0, 4, 256, 260].iter().map(|&i| noise[i] as i32).sum::<i32>() / 4;
        assert!((half[0] as i32 - mean).abs() <= 1);
        // Large enough to be shared among threads: the bands meet.
        let ramp: Vec<u8> = (0..1000usize * 1000).flat_map(|i| [(i / 1000 * 255 / 999) as u8, 0, 0, 255]).collect();
        let small = scaled(rows(&ramp, 1000, 1000), 10, 401, false);
        assert!(small.chunks_exact(40).map(|r| r[0]).is_sorted() && small[0] <= 1 && small[small.len() - 4] >= 254);
    }

    #[test]
    fn blending_and_corners() {
        let mut p = [100, 100, 100, 255];
        blend(&mut p, [0, 0, 0, 0]);
        assert_eq!(p, [100, 100, 100, 255]);
        blend(&mut p, [128, 0, 0, 128]);
        assert_eq!(p, [178, 50, 50, 255]);
        let r = Px { x: 10, y: 10, w: 100, h: 50 };
        assert_eq!((covered(r, 8.0, 10, 10), covered(r, 8.0, 60, 30), covered(r, 8.0, 60, 10)), (0.0, 1.0, 1.0));
        assert_eq!((covered(r, 0.0, 10, 10), covered(r, 8.0, 5, 30)), (1.0, 0.0));
    }
}
