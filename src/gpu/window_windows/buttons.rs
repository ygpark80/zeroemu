//! Choose Buttons…: a check box for each button that the bar can have, as the Mac's
//! Customize Toolbar. The bar changes with each.

use super::*;

/// The first check box; the others follow, in Button::CHOICES's order.
const FIRST: i32 = 100;
const USUAL: i32 = 10;
/// Check boxes in a column.
const DOWN: i32 = 8;

thread_local! {
    static CHOOSER: Cell<HWND> = const { Cell::new(null_mut()) };
}

pub(super) fn choose(owner: HWND) {
    if !CHOOSER.get().is_null() {
        unsafe { SetForegroundWindow(CHOOSER.get()) };
        return;
    }
    let win = dialog::window("zeroemu-buttons", "Choose Buttons", WS_POPUP | WS_CAPTION | WS_SYSMENU, (400, 290), owner, Some(on_message), |k| {
        k.label("The buttons on the bar above the phone. All that they do is in the ☰ menu too.", -1, (16, 12, 368, 20));
        for (b, i) in Button::CHOICES.into_iter().zip(0..) {
            let name = match b {
                Button::Do(a) => a.title(),
                _ => "Location",
            };
            let first = if i == 0 { WS_GROUP } else { 0 };
            k.add("BUTTON", name, WS_TABSTOP | first | BS_AUTOCHECKBOX as u32, FIRST + i, (16 + 190 * (i / DOWN), 42 + 24 * (i % DOWN), 184, 22));
        }
        k.add("BUTTON", "Usual Buttons", WS_TABSTOP, USUAL, (16, 246, 110, 28));
        k.add("BUTTON", "Done", WS_TABSTOP | BS_DEFPUSHBUTTON as u32, IDOK, (300, 246, 84, 28));
    });
    let Some(win) = win else { return };
    CHOOSER.set(win);
    check(win);
    dialog::show(win);
}

/// Checks those that the bar has.
fn check(win: HWND) {
    let has = tools().buttons;
    for (b, i) in Button::CHOICES.iter().zip(FIRST..) {
        unsafe { SendDlgItemMessageW(win, i, BM_SETCHECK, has.contains(b) as usize, 0) };
    }
}

unsafe extern "system" fn on_message(win: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_COMMAND => {
                let id = (wp & 0xffff) as i32;
                let Some(bar) = hwnd() else { return 0 };
                let new = match id {
                    IDOK | IDCANCEL => {
                        DestroyWindow(win);
                        return 0;
                    }
                    USUAL => Tools::default(),
                    _ if (FIRST..FIRST + Button::CHOICES.len() as i32).contains(&id) => {
                        let on = |i: i32| SendDlgItemMessageW(win, i, BM_GETCHECK, 0, 0) == 1;
                        let buttons = Button::CHOICES.into_iter().zip(FIRST..).filter(|&(_, i)| on(i)).map(|(b, _)| b).collect();
                        // Whoever chooses buttons wants to see them.
                        Tools { shown: true, buttons }
                    }
                    _ => return 0,
                };
                menu::saved("choice", set_tools(bar, |t| *t = new));
                check(win);
            }
            WM_CLOSE => {
                DestroyWindow(win);
            }
            WM_DESTROY => {
                CHOOSER.set(null_mut());
                dialog::gone(win);
            }
            _ => return DefWindowProcW(win, message, wp, lp),
        }
        0
    }
}
