//! The window's picture: the bar, the phone's body and its screen, drawn into one bitmap
//! with transparency that Windows then shows as the window (UpdateLayeredWindow), so the
//! window has the phone's shape with smooth edges. A new frame redraws the screen only.

use super::super::frames::{self, Frame};
use super::super::skin::{self, Button, Layout, Px, Rows};
use super::*;
use windows_sys::Win32::Foundation::SIZE;
use windows_sys::Win32::Graphics::Gdi::*;

/// A bitmap of the window's size, top down, each pixel B, G, R, A with the alpha
/// multiplied in.
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u8,
    w: i32,
    h: i32,
}

impl Canvas {
    fn new(w: i32, h: i32) -> Option<Canvas> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            SelectObject(dc, bitmap);
            Some(Canvas { dc, bitmap, bits: bits.cast(), w, h })
        }
    }

    fn pixels(&mut self) -> &mut [u8] {
        unsafe {
            GdiFlush(); // what GDI has yet to draw
            std::slice::from_raw_parts_mut(self.bits, self.w as usize * self.h as usize * 4)
        }
    }

    /// `n` pixels of the row `y` from `x` on. They are in the canvas: the layout's parts are.
    fn row(&mut self, x: i32, y: i32, n: i32) -> &mut [u8] {
        let at = (y as usize * self.w as usize + x as usize) * 4;
        &mut self.pixels()[at..at + n as usize * 4]
    }

    fn fill(&mut self, r: Px, radius: f64, colour: [u8; 3]) {
        for y in r.y..r.y + r.h {
            let row = self.row(r.x, y, r.w);
            for (p, x) in row.chunks_exact_mut(4).zip(r.x..) {
                skin::blend(p, tinted(colour, skin::covered(r, radius, x, y)));
            }
        }
    }

    /// One line of text or an icon, in the middle of `r` from top to bottom, and across it
    /// too if `centred`; cut short with dots if it's too long.
    fn text(&mut self, r: Px, text: &str, font: &str, size: f64, colour: [u8; 3], centred: bool) {
        // GDI's text knows no transparency: drawn white on black elsewhere, its brightness is
        // how much of each pixel it covers.
        let Some(mut mask) = Canvas::new(r.w, r.h) else { return };
        unsafe {
            let face = wide(font);
            let f = CreateFontW(-(size.round() as i32), 0, 0, 0, FW_NORMAL as i32, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, ANTIALIASED_QUALITY as u32, 0, face.as_ptr());
            let old = SelectObject(mask.dc, f);
            SetTextColor(mask.dc, 0xff_ffff);
            SetBkMode(mask.dc, TRANSPARENT as i32);
            let mut at = RECT { left: 0, top: 0, right: r.w, bottom: r.h };
            let mut text: Vec<u16> = text.encode_utf16().collect();
            let how = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | if centred { DT_CENTER } else { DT_LEFT };
            DrawTextW(mask.dc, text.as_mut_ptr(), text.len() as i32, &mut at, how);
            SelectObject(mask.dc, old);
            DeleteObject(f);
        }
        for y in 0..r.h {
            let from = mask.row(0, y, r.w);
            for (p, m) in self.row(r.x, r.y + y, r.w).chunks_exact_mut(4).zip(from.chunks_exact(4)) {
                skin::blend(p, tinted(colour, m[1] as f64 / 255.0));
            }
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.bitmap);
        }
    }
}

/// `colour` (R, G, B) covering this much of a pixel.
fn tinted(colour: [u8; 3], cover: f64) -> [u8; 4] {
    let part = |v: u8| (v as f64 * cover).round() as u8;
    [part(colour[2]), part(colour[1]), part(colour[0]), part(255)]
}

/// The bar's colours, near those of Windows' own title bars.
struct Colours {
    bar: [u8; 3],
    line: [u8; 3],
    text: [u8; 3],
    hover: [u8; 3],
    press: [u8; 3],
}
const LIGHT: Colours = Colours { bar: [243; 3], line: [204; 3], text: [26; 3], hover: [226; 3], press: [212; 3] };
const DARK: Colours = Colours { bar: [32; 3], line: [70; 3], text: [255; 3], hover: [54; 3], press: [68; 3] };

/// Whether the user has Windows' apps dark (Settings > Personalization > Colors).
fn dark() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let (key, value) = (wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), wide("AppsUseLightTheme"));
    let (mut light, mut size) = (1u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_DWORD, null_mut(), (&raw mut light).cast(), &mut size) };
    light == 0
}

/// The icon font: Windows 11's, or Windows 10's, which has the same icons at the same
/// places.
fn icon_font() -> &'static str {
    static NAME: OnceLock<&str> = OnceLock::new();
    NAME.get_or_init(|| {
        const NEW: &str = "Segoe Fluent Icons";
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let face = wide(NEW);
            let f = CreateFontW(-16, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, 0, 0, face.as_ptr());
            let old = SelectObject(dc, f);
            // What GDI took, which is another font if this one isn't there.
            let mut got = [0u16; 64];
            GetTextFaceW(dc, 64, got.as_mut_ptr());
            SelectObject(dc, old);
            DeleteObject(f);
            DeleteDC(dc);
            if got.starts_with(&face) { NEW } else { "Segoe MDL2 Assets" }
        }
    })
}

fn icon(b: Button) -> &'static str {
    match b {
        Button::Menu => "\u{e700}",
        Button::Minimize => "\u{e921}",
        Button::Close => "\u{e8bb}",
        Button::Location => "\u{e7b7}",
        Button::Do(a) => match a {
            Action::Back => "\u{e72b}",
            Action::Home => "\u{e80f}",
            Action::Recents => "\u{e7c4}",
            Action::Screenshot => "\u{e722}",
            Action::RotateRight => "\u{e7ad}",
            Action::Power => "\u{e7e8}",
            Action::Notifications => "\u{ea8f}",
            Action::Settings => "\u{e713}",
            Action::VolumeUp => "\u{e995}",
            Action::VolumeDown => "\u{e993}",
            Action::Mute => "\u{e74f}",
            Action::Lock => "\u{e72e}",
            Action::PowerMenu => "\u{e712}",
            Action::RotateLeft => "\u{e7a7}",
            Action::AndroidScreenshot => "\u{e8ea}",
        },
    }
}

/// A frame's picture as it is turned: B, G, R, A rows, the alpha multiplied in.
struct Art {
    /// The frame's id, whether it has its hole, and the turns.
    of: (&'static str, bool, u8),
    w: u32,
    h: u32,
    px: Vec<u8>,
}

/// `f`'s picture, or why it can't be read.
fn decode(f: &Frame, hole: bool) -> Result<Vec<u8>, String> {
    let mut d = image_webp::WebPDecoder::new(std::io::Cursor::new(f.art)).map_err(|e| e.to_string())?;
    if d.dimensions() != f.size || !d.has_alpha() {
        return Err(format!("the picture is {:?}, alpha {}", d.dimensions(), d.has_alpha()));
    }
    let mut px = vec![0; f.size.0 as usize * f.size.1 as usize * 4];
    d.read_image(&mut px).map_err(|e| e.to_string())?;
    if !hole {
        f.without_hole(&mut px);
    }
    for p in px.chunks_exact_mut(4) {
        let a = p[3] as u32;
        let part = |v: u8| ((v as u32 * a + 127) / 255) as u8;
        (p[0], p[1], p[2]) = (part(p[2]), part(p[1]), part(p[0]));
    }
    Ok(px)
}

/// What is drawn (UI thread).
pub(super) struct Drawing {
    pub layout: Layout,
    canvas: Canvas,
    art: Option<Art>,
    /// The pixels of the frame that are over the screen: its round corners and the hole.
    /// Each by its place in the screen.
    over: Vec<(usize, [u8; 4])>,
}

/// The window drawn anew for this layout. `old` is taken apart for what can be used again.
pub(super) fn all(layout: Layout, old: Option<Drawing>) -> Option<Drawing> {
    let (w, h) = layout.size;
    let (canvas, art) = old.map_or((None, None), |d| (Some(d.canvas), d.art));
    let mut canvas = match canvas.filter(|c| (c.w, c.h) == (w, h)) {
        Some(c) => c,
        None => Canvas::new(w, h)?,
    };
    let around = [0, 0, 0, if layout.full { 255 } else { 0 }];
    canvas.pixels().chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&around));
    let mut d = Drawing { layout, canvas, art, over: Vec::new() };
    d.body();
    d.screen();
    d.bar();
    Some(d)
}

impl Drawing {
    pub fn bar(&mut self) {
        let l = &self.layout;
        if l.bar.h == 0 {
            return;
        }
        let c = if dark() { DARK } else { LIGHT };
        let radius = if l.framed && !l.full { 8.0 * l.unit } else { 0.0 };
        for y in 0..l.bar.h {
            self.canvas.row(0, y, l.bar.w).fill(0);
        }
        self.canvas.fill(l.bar, radius, c.line);
        let line = (l.unit.round() as i32).max(1);
        self.canvas.fill(Px { x: line, y: line, w: l.bar.w - 2 * line, h: l.bar.h - 2 * line }, radius - line as f64, c.bar);
        let (hover, pressed) = (HOVER.get(), PRESSED.get());
        for &(b, r) in &l.buttons {
            let mut ink = c.text;
            if hover == Some(b) || OPEN.get() == Some(b) {
                let down = pressed == Some(b) || OPEN.get() == Some(b);
                let back = match b {
                    Button::Close => {
                        ink = [255; 3];
                        [196, 43, 28]
                    }
                    _ if down => c.press,
                    _ => c.hover,
                };
                let gap = l.unit as i32;
                self.canvas.fill(Px { x: r.x + gap, y: r.y + gap, w: r.w - 2 * gap, h: r.h - 2 * gap }, 4.0 * l.unit, back);
            }
            let size = if matches!(b, Button::Minimize | Button::Close) { 10.0 } else { 16.0 };
            self.canvas.text(r, icon(b), icon_font(), size * l.unit, ink, true);
        }
        let pad = (6.0 * l.unit) as i32;
        let title = Px { x: l.title.x + pad, w: (l.title.w - pad).max(1), ..l.title };
        self.canvas.text(title, &shown_title(), "Segoe UI", 12.0 * l.unit, c.text, false);
    }

    /// The phone's body around the screen, and what of it goes over the screen.
    fn body(&mut self) {
        let (body, screen) = (self.layout.body, self.layout.screen);
        self.over.clear();
        let look = frames::look();
        let Some(f) = look.shown(display()) else { return };
        let of = (f.id, look.hole, controls::turns());
        if self.art.as_ref().is_none_or(|a| a.of != of) {
            let px = decode(f, look.hole).unwrap_or_else(|e| {
                eprintln!("zeroemu: the {}'s frame can't be drawn: {e}", f.name);
                [0, 0, 0, 0].repeat(f.size.0 as usize * f.size.1 as usize)
            });
            let (w, h, px) = controls::rotate_pixels(f.size.0, f.size.1, &px, of.2);
            self.art = Some(Art { of, w, h, px });
        }
        let Some(a) = &self.art else { return };
        let from = Rows { data: &a.px, stride: a.w as usize * 4, w: a.w as usize, h: a.h as usize };
        let art = skin::scaled(from, body.w as usize, body.h as usize, false);
        for (row, y) in art.chunks_exact(body.w as usize * 4).zip(body.y..) {
            let to = self.canvas.row(body.x, y, body.w);
            to.copy_from_slice(row);
            if self.layout.full {
                to.chunks_exact_mut(4).for_each(|p| p[3] = 255); // on black
            }
            if !(screen.y..screen.y + screen.h).contains(&y) {
                continue;
            }
            let first = (y - screen.y) as usize * screen.w as usize;
            for (p, i) in row[(screen.x - body.x) as usize * 4..].chunks_exact(4).take(screen.w as usize).zip(first..) {
                if p[3] != 0 {
                    self.over.push((i, p.try_into().unwrap()));
                }
            }
        }
    }

    /// The newest frame on the screen, or black before there is one.
    pub fn screen(&mut self) {
        let r = self.layout.screen;
        let (w, h) = (r.w as usize, r.h as usize);
        let mut px = {
            let slot = FRAME.lock().unwrap_or_else(|p| p.into_inner());
            slot.as_ref().map(|f| {
                let swap = RED_FIRST.contains(&f.fourcc);
                let (pw, ph) = part(f.w, f.h);
                let skip = (f.h - ph) as usize / 2 * f.stride as usize + (f.w - pw) as usize / 2 * 4;
                let from = Rows { data: &f.data[skip..], stride: f.stride as usize, w: pw as usize, h: ph as usize };
                // Turned once it's small, which is less to turn.
                let turns = controls::turns();
                let (tw, th) = if turns % 2 == 1 { (h, w) } else { (w, h) };
                let small = skin::scaled(from, tw, th, swap);
                if turns == 0 { small } else { controls::rotate_pixels(tw as u32, th as u32, &small, turns).2 }
            })
        }
        .unwrap_or_else(|| vec![0; w * h * 4]);
        for p in px.chunks_exact_mut(4) {
            p[3] = 255; // whatever Android left there
        }
        for &(i, over) in &self.over {
            skin::blend(&mut px[i * 4..][..4], over);
        }
        for (row, y) in px.chunks_exact(w * 4).zip(r.y..) {
            self.canvas.row(r.x, y, r.w).copy_from_slice(row);
        }
        if self.layout.full {
            self.bar(); // which is over it
        }
    }

    /// Has Windows show it: `r` of it, if only that changed.
    pub fn show(&mut self, win: HWND, r: Option<Px>) {
        unsafe {
            GdiFlush();
            let (size, from) = (SIZE { cx: self.canvas.w, cy: self.canvas.h }, POINT { x: 0, y: 0 });
            let how = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            let dirty = r.map(|r| RECT { left: r.x, top: r.y, right: r.x + r.w, bottom: r.y + r.h });
            let info = UPDATELAYEREDWINDOWINFO {
                cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                psize: &size,
                hdcSrc: self.canvas.dc,
                pptSrc: &from,
                pblend: &how,
                dwFlags: ULW_ALPHA,
                prcDirty: dirty.as_ref().map_or(null(), |d| d),
                ..std::mem::zeroed()
            };
            if UpdateLayeredWindowIndirect(win, &info) == 0 {
                static SAID: AtomicBool = AtomicBool::new(false);
                if !SAID.swap(true, Ordering::Relaxed) {
                    eprintln!("zeroemu: the window can't be drawn: {}", std::io::Error::last_os_error());
                }
            }
        }
    }

    /// The window as it is drawn: (width, height, B, G, R, A rows).
    pub fn picture(&mut self) -> (u32, u32, Vec<u8>) {
        (self.canvas.w as u32, self.canvas.h as u32, self.canvas.pixels().to_vec())
    }
}

/// A window of Windows' own controls as it draws itself, seen or not: (width, height, B, G,
/// R, A rows).
pub(super) fn window(win: HWND) -> Option<(u32, u32, Vec<u8>)> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(win, &mut r) };
    let mut c = Canvas::new(r.right - r.left, r.bottom - r.top)?;
    unsafe { SendMessageW(win, WM_PRINT, c.dc as usize, (PRF_NONCLIENT | PRF_CLIENT | PRF_ERASEBKGND | PRF_CHILDREN) as LPARAM) };
    Some((c.w as u32, c.h as u32, c.pixels().to_vec()))
}

#[cfg(test)]
mod tests {
    use super::super::super::frames::FRAMES;
    use super::*;

    /// Each frame's picture is as frames.rs says: the screen's middle is open, the body
    /// is not, and the camera is there, or is taken out.
    #[test]
    fn the_pictures_are_as_the_table_says() {
        for f in FRAMES {
            let (with, without) = (decode(f, true).unwrap(), decode(f, false).unwrap());
            let alpha = |px: &[u8], x: f64, y: f64| px[(y as usize * f.size.0 as usize + x as usize) * 4 + 3];
            let (left, top, w, h) = (f.screen.0 as f64, f.screen.1 as f64, f.screen.2 as f64, f.screen.3 as f64);
            assert_eq!(alpha(&with, left + w / 2.0, top + h / 2.0), 0, "{}", f.id);
            assert_eq!(alpha(&with, left / 2.0, top + h / 2.0), 255, "{}", f.id);
            let hole = (left + f.hole.0, top + f.hole.1);
            assert_eq!((alpha(&with, hole.0, hole.1), alpha(&without, hole.0, hole.1)), (255, 0), "{}", f.id);
        }
    }

    #[test]
    fn a_canvas_takes_text_and_shapes() {
        let mut c = Canvas::new(200, 40).unwrap();
        let all = Px { x: 0, y: 0, w: 200, h: 40 };
        c.fill(all, 8.0, [243; 3]);
        assert_eq!((c.row(0, 0, 1)[3], c.row(100, 20, 1).to_vec()), (0, vec![243, 243, 243, 255]));
        c.text(all, "zeroemu", "Segoe UI", 20.0, [0; 3], true);
        assert!(c.pixels().chunks_exact(4).any(|p| p[0] < 60 && p[3] == 255), "the text is there");
    }
}
