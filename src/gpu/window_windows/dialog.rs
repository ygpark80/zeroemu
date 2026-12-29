//! What zeroemu's windows of Windows' own controls have in common, and the smallest of
//! them. Custom Location…: a small window that asks for a latitude and a longitude, checked as
//! device.ini's location is (Source::parse). Android's window goes on meanwhile.

use super::*;
use crate::location::{self, Source};
use windows_sys::Win32::Graphics::Gdi::{COLOR_BTNFACE, CreateFontW, DEFAULT_CHARSET, HFONT};
use windows_sys::Win32::System::ApplicationInstallationAndServicing::{ACTCTXW, ActivateActCtx, CreateActCtxW, DeactivateActCtx};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;

/// How a label shows its text (winuser.h).
pub(super) const SS_CENTER: u32 = 1;
pub(super) const SS_RIGHT: u32 = 2;
pub(super) const SS_ENDELLIPSIS: u32 = 0x4000;

/// One of them, being filled. Sizes and places are at 96 dots an inch.
pub(super) struct Kit {
    pub win: HWND,
    unit: f64,
}

type Place = (i32, i32, i32, i32);

impl Kit {
    pub fn px(&self, v: i32) -> i32 {
        (v as f64 * self.unit).round() as i32
    }

    /// A control with this text and number.
    pub fn add(&self, class: &str, text: &str, style: u32, id: i32, (x, y, w, h): Place) -> HWND {
        let edge = if class == "EDIT" { WS_EX_CLIENTEDGE } else { 0 };
        let (class, text) = (wide(class), wide(text));
        unsafe {
            let c = CreateWindowExW(edge, class.as_ptr(), text.as_ptr(), WS_CHILD | WS_VISIBLE | style, self.px(x), self.px(y), self.px(w), self.px(h), self.win, id as usize as _, GetModuleHandleW(null()), null());
            SendMessageW(c, WM_SETFONT, font(self.unit) as usize, 1);
            c
        }
    }

    pub fn label(&self, text: &str, id: i32, at: Place) -> HWND {
        self.add("STATIC", text, 0, id, at)
    }
}

/// Windows' own font for a window with this many pixels to one. Kept: there are few.
fn font(unit: f64) -> HFONT {
    let size = (12.0 * unit).round() as i32;
    FONTS.with_borrow_mut(|all| match all.iter().find(|f| f.0 == size) {
        Some(f) => f.1,
        None => {
            let face = wide("Segoe UI");
            let f = unsafe { CreateFontW(-size, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, 0, 0, face.as_ptr()) };
            all.push((size, f));
            f
        }
    })
}

/// A window, not shown yet, with a client area of (w, h), over the middle of `owner`, or of
/// the screen. `fill` adds its controls.
pub(super) fn window(class: &str, title: &str, style: u32, (w, h): (i32, i32), owner: HWND, does: WNDPROC, fill: impl FnOnce(&Kit)) -> Option<HWND> {
    let (class, title) = (wide(class), wide(title));
    unsafe {
        let module = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: does,
            hInstance: module,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: app_icon(),
            hbrBackground: (COLOR_BTNFACE + 1) as usize as _,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        let extra = if owner.is_null() { WS_EX_APPWINDOW } else { WS_EX_DLGMODALFRAME };
        // On its owner's screen from the start, for that one's size of things.
        let (x, y) = if owner.is_null() { (0, 0) } else { middle_of(owner) };
        let win = CreateWindowExW(extra, class.as_ptr(), title.as_ptr(), style, x, y, 100, 100, owner, null_mut(), module, null());
        if win.is_null() {
            return None;
        }
        OPEN_ONES.with_borrow_mut(|o| o.push(win));
        let kit = Kit { win, unit: super::unit(if owner.is_null() { win } else { owner }) };
        let middle = if owner.is_null() {
            let r = work_area(win);
            ((r.left + r.right) / 2, (r.top + r.bottom) / 2)
        } else {
            middle_of(owner)
        };
        give_client_size(win, (kit.px(w), kit.px(h)), middle);
        styled(|| fill(&kit));
        Some(win)
    }
}

/// Sizes the window to have (w, h) pixels inside, about this middle.
pub(super) fn give_client_size(win: HWND, (w, h): (i32, i32), middle: (i32, i32)) {
    unsafe {
        let mut r = RECT { left: 0, top: 0, right: w, bottom: h };
        AdjustWindowRectExForDpi(&mut r, GetWindowLongPtrW(win, GWL_STYLE) as u32, 0, GetWindowLongPtrW(win, GWL_EXSTYLE) as u32, GetDpiForWindow(win));
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let (x, y) = kept_on(work_area(win), (middle.0 - w / 2, middle.1 - h / 2), (w, h));
        SetWindowPos(win, null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

pub(super) fn show(win: HWND) {
    unsafe { ShowWindow(win, if background() { SW_SHOWNOACTIVATE } else { SW_SHOW }) };
}

/// As its WM_DESTROY.
pub(super) fn gone(win: HWND) {
    OPEN_ONES.with_borrow_mut(|o| o.retain(|&w| w != win));
}

/// The text in a control.
pub(super) fn text(win: HWND, id: i32) -> String {
    unsafe {
        let c = GetDlgItem(win, id);
        let mut text = vec![0u16; GetWindowTextLengthW(c) as usize + 1];
        let n = GetWindowTextW(c, text.as_mut_ptr(), text.len() as i32) as usize;
        String::from_utf16_lossy(&text[..n])
    }
}

pub(super) fn set_text(win: HWND, id: i32, text: &str) {
    unsafe { SetDlgItemTextW(win, id, wide(text).as_ptr()) };
}

/// Whether the message was one of the windows': Tab, Enter and Escape are in it.
pub(super) fn took(m: &MSG) -> bool {
    let open = OPEN_ONES.with_borrow(Clone::clone);
    open.iter().rev().any(|&w| unsafe { (m.hwnd == w || IsChild(w, m.hwnd) != 0) && IsDialogMessageW(w, m) != 0 })
}

const LAT: i32 = 10;
const LON: i32 = 11;
const WHY: i32 = 12;

thread_local! {
    static DIALOG: Cell<HWND> = const { Cell::new(null_mut()) };
    static OPEN_ONES: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) };
    static FONTS: RefCell<Vec<(i32, HFONT)>> = const { RefCell::new(Vec::new()) };
}

/// Runs `f` with the controls of Windows' present look. A program without a manifest gets
/// those of Windows 95; shell32.dll's manifest asks for the present ones.
pub(super) fn styled<T>(f: impl FnOnce() -> T) -> T {
    static CONTEXT: OnceLock<usize> = OnceLock::new();
    unsafe {
        let context = *CONTEXT.get_or_init(|| {
            let mut dll = [0u16; 280];
            let n = windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(dll.as_mut_ptr(), 260) as usize;
            let name = wide(r"\shell32.dll");
            dll[n.min(260)..][..name.len()].copy_from_slice(&name);
            let ask = ACTCTXW {
                cbSize: size_of::<ACTCTXW>() as u32,
                dwFlags: 8, // ACTCTX_FLAG_RESOURCE_NAME_VALID
                lpSource: dll.as_ptr(),
                lpResourceName: 124 as *const u16,
                ..std::mem::zeroed()
            };
            CreateActCtxW(&ask) as usize
        });
        let mut cookie = 0;
        let on = context as isize != -1 && ActivateActCtx(context as _, &mut cookie) != 0;
        let r = f();
        if on {
            DeactivateActCtx(0, cookie);
        }
        r
    }
}

/// Opens it over `owner`, starting where the device is.
pub(super) fn ask(owner: HWND) {
    if !DIALOG.get().is_null() {
        unsafe { SetForegroundWindow(DIALOG.get()) };
        return;
    }
    let (here, _) = location::fix();
    let (lat, lon) = here.map(|f| (format!("{:.6}", f.lat), format!("{:.6}", f.lon))).unwrap_or_default();
    let win = window("zeroemu-location", "Custom Location", WS_POPUP | WS_CAPTION | WS_SYSMENU, (340, 190), owner, Some(on_message), |k| {
        k.label("Where the device's GPS says it is, in degrees. North and east are positive, south and west negative.", WHY, (16, 12, 308, 50));
        k.label("Latitude:", -1, (16, 71, 80, 20));
        k.add("EDIT", &lat, WS_TABSTOP | ES_AUTOHSCROLL as u32, LAT, (100, 68, 224, 24));
        k.label("Longitude:", -1, (16, 103, 80, 20));
        k.add("EDIT", &lon, WS_TABSTOP | ES_AUTOHSCROLL as u32, LON, (100, 100, 224, 24));
        k.add("BUTTON", "OK", WS_TABSTOP | BS_DEFPUSHBUTTON as u32, IDOK, (148, 146, 84, 28));
        k.add("BUTTON", "Cancel", WS_TABSTOP, IDCANCEL, (240, 146, 84, 28));
    });
    let Some(win) = win else { return };
    DIALOG.set(win);
    show(win);
    unsafe {
        SetFocus(GetDlgItem(win, LAT));
        SendDlgItemMessageW(win, LAT, 0x00b1, 0, -1); // EM_SETSEL: all of it, to type over
    }
}

fn typed(win: HWND, id: i32) -> String {
    text(win, id).trim().to_string()
}

unsafe extern "system" fn on_message(win: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_COMMAND if (wp & 0xffff) as i32 == IDOK => {
                if let Ok(source @ Source::Point { .. }) = Source::parse(&format!("{},{}", typed(win, LAT), typed(win, LON))) {
                    DestroyWindow(win);
                    menu::go_to(source);
                } else {
                    set_text(win, WHY, "Latitude is a number of degrees from -90 to 90, and longitude from -180 to 180, such as 37.4220 and -122.0841.");
                    MessageBeep(MB_ICONWARNING);
                }
            }
            WM_COMMAND if (wp & 0xffff) as i32 == IDCANCEL => {
                DestroyWindow(win);
            }
            WM_CLOSE => {
                DestroyWindow(win);
            }
            WM_DESTROY => {
                DIALOG.set(null_mut());
                gone(win);
            }
            _ => return DefWindowProcW(win, message, wp, lp),
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_takes_a_place_on_earth_only() {
        let _one = location::TESTS_THAT_SET.lock().unwrap_or_else(|p| p.into_inner());
        let was = location::current();
        location::set(Source::Point { lat: 10.0, lon: 20.0 });
        unsafe {
            ask(GetDesktopWindow());
            let win = DIALOG.get();
            assert!(!win.is_null());
            assert_eq!((typed(win, LAT), typed(win, LON)), ("10.000000".into(), "20.000000".into()), "it starts where the device is");
            SetDlgItemTextW(win, LAT, wide("95").as_ptr());
            SendMessageW(win, WM_COMMAND, IDOK as usize, 0);
            assert_eq!((DIALOG.get(), location::current()), (win, Source::Point { lat: 10.0, lon: 20.0 }), "it asks again");
            SetDlgItemTextW(win, LAT, wide(" -48.5 ").as_ptr());
            SendMessageW(win, WM_COMMAND, IDOK as usize, 0);
            assert!(DIALOG.get().is_null() && location::current() == Source::Point { lat: -48.5, lon: 20.0 });

            ask(GetDesktopWindow());
            SendMessageW(DIALOG.get(), WM_COMMAND, IDCANCEL as usize, 0);
            assert!(DIALOG.get().is_null() && location::current() == Source::Point { lat: -48.5, lon: 20.0 });
        }
        location::set(was);
    }
}
