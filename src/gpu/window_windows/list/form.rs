//! The form that makes a device or edits one: its name, its system image, and its
//! settings, as zeroemu.app's has them. gpu/form.rs has the rules; this is its controls.
//! The list waits, disabled, while it is open.

use super::super::super::frames::{Frame, FrameChoice};
use super::*;
use crate::devices::Settings;
use std::path::PathBuf;

const NAME: i32 = 10;
const IMAGE: i32 = 11;
const NOTE: i32 = 12;
const MODEL: i32 = 13;
const PLACE: i32 = 14;
const COORDS: i32 = 15;
const MORE: i32 = 16;
const SUMMARY: i32 = 17;
// Under Advanced Settings:
const WIDTH: i32 = 20;
const HEIGHT: i32 = 21;
const DPI: i32 = 22;
const DP: i32 = 23;
const RAM: i32 = 24;
const CPUS: i32 = 25;
const NETWORK: i32 = 26;
const ZONE: i32 = 27;
/// Labels: those of what is always there, and those under Advanced Settings.
const LABEL: i32 = -1;
const MORE_LABEL: i32 = 30;

/// How high the form is up to Advanced Settings, and those.
const SHORT: i32 = 246;
const ADVANCED: i32 = 192;
const WIDE: i32 = 500;

struct Form {
    win: HWND,
    owner: HWND,
    /// The device edited, else one is made.
    editing: Option<Device>,
    /// The images' folders, in the list's order: the SDK may be looked at again meanwhile.
    images: Vec<PathBuf>,
    supports: Vec<Support>,
    /// The name suggested, which another image changes until one is typed.
    suggested: String,
    /// Raw::frame.
    frame: Option<FrameChoice>,
    /// What the items of Device, Location and Memory are.
    model_items: Vec<usize>,
    place_items: Vec<usize>,
    ram_choices: Vec<u64>,
    /// Raw::mine.
    mine: String,
    advanced: bool,
}

thread_local! {
    static FORM: RefCell<Option<Form>> = const { RefCell::new(None) };
}

/// `f` with the form. What it does to the controls, they tell the form as if the user had:
/// that isn't listened to.
fn with_form<T>(f: impl FnOnce(&mut Form) -> T) -> Option<T> {
    let was = FILLING.replace(true);
    let r = FORM.with_borrow_mut(|form| form.as_mut().map(f));
    FILLING.set(was);
    r
}

pub(super) fn is_open() -> bool {
    FORM.with_borrow(Option::is_some)
}

pub(super) fn make(owner: HWND) {
    let supports = supports();
    let Some((images, devices)) = with_list(|l| (l.images.clone(), l.devices.clone())) else { return };
    let Some(first) = default_image(&supports) else {
        let tested_why = images.iter().zip(&supports).find(|(i, _)| i.package() == sdk::tested_package()).and_then(|(_, s)| match s {
            Support::Unsupported(why) => Some(why.as_str()),
            _ => None,
        });
        let list: Vec<String> = image_titles(&images).into_iter().zip(&supports).map(|(t, s)| format!("{t}: {s}")).collect();
        let command = install_command();
        let text = format!("{}\n\nInstalled:\n{}", cant_start_text(tested_why, command.as_deref()).replace("listed below, with why the one shown can't start", "listed at the end"), list.join("\n"));
        return match command {
            Some(c) => offer(owner, "None of your system images can start", &text, &c),
            None => say(owner, "None of your system images can start", &text),
        };
    };
    let titles: Vec<String> = image_titles(&images)
        .into_iter()
        .zip(&supports)
        .map(|(t, s)| match s {
            Support::Tested => format!("{t} (tested)"),
            Support::Untested => t,
            Support::Unsupported(_) => format!("{t} (can't boot)"),
        })
        .collect();
    let name = devices::default_name(&images[first], &devices);
    let images = images.into_iter().map(|i| i.dir).collect();
    open(owner, None, "New Device", "Create", &name, &titles, first, &Raw::from_settings(&Settings::default()), (images, supports));
}

pub(super) fn edit(owner: HWND, d: Device, running: bool) {
    let image = with_list(|l| d.image_shown(&l.images)).unwrap_or_default();
    let raw = Raw::from_settings(&d.settings);
    let (name, title) = (d.name.clone(), format!("Edit “{}”", d.name));
    open(owner, Some(d), &title, "Save", &name, &[image], 0, &raw, Default::default());
    let when = if running { "It's running: a new location moves it at once, and the rest applies when it next starts." } else { "Changes apply when it next starts." };
    with_form(|f| dialog::set_text(f.win, NOTE, when));
}

#[allow(clippy::too_many_arguments)]
fn open(owner: HWND, editing: Option<Device>, title: &str, done: &str, name: &str, titles: &[String], image: usize, raw: &Raw, (images, supports): (Vec<PathBuf>, Vec<Support>)) {
    let all = models();
    let model_items: Vec<usize> = model_items(&all).into_iter().flatten().collect();
    let places: Vec<(usize, String)> = place_items().into_iter().flatten().collect();
    let ram = ram_choices(raw.ram_mb);
    let (cpus, most) = cpus_items(raw.cpus);
    let win = dialog::window("zeroemu-form", title, WS_POPUP | WS_CAPTION | WS_SYSMENU, (WIDE, SHORT + 48), owner, Some(on_message), |k| {
        let label = |text: &str, id: i32, y: i32| k.add("STATIC", text, SS_RIGHT, id, (12, y + 3, 106, 20));
        const X: i32 = 128;
        const W: i32 = 356;
        // A list's height is that of its box; Windows makes room for the list itself.
        let pick = |id: i32, y: i32, items: &mut dyn Iterator<Item = String>, now: usize| {
            let c = k.add("COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32, id, (X, y, W, 300));
            for i in items {
                unsafe { SendMessageW(c, CB_ADDSTRING, 0, wide(&i).as_ptr() as LPARAM) };
            }
            unsafe { SendMessageW(c, CB_SETCURSEL, now, 0) };
            c
        };
        let edit = |id: i32, text: &str, at| k.add("EDIT", text, WS_TABSTOP | ES_AUTOHSCROLL as u32, id, at);
        // A box to type in, with what is usual in a list.
        let typed = |id: i32, w: i32, y: i32, items: &mut dyn Iterator<Item = String>, now: &str| {
            let c = k.add("COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | (CBS_DROPDOWN | CBS_AUTOHSCROLL) as u32, id, (X, y, w, 300));
            for i in items {
                unsafe { SendMessageW(c, CB_ADDSTRING, 0, wide(&i).as_ptr() as LPARAM) };
            }
            dialog::set_text(k.win, id, now);
        };
        label("Name:", LABEL, 14);
        edit(NAME, name, (X, 14, W, 24));
        label("System image:", LABEL, 46);
        let box_ = pick(IMAGE, 46, &mut titles.iter().cloned(), image);
        if editing.is_some() {
            unsafe { EnableWindow(box_, 0) }; // a device keeps its image
        }
        k.label("", NOTE, (X, 74, W, 34));
        label("Device:", LABEL, 112);
        pick(MODEL, 112, &mut model_items.iter().map(|&i| model_title(&all, i)), 0);
        label("Location:", LABEL, 144);
        let place = super::places().iter().position(|p| *p == raw.place).and_then(|p| places.iter().position(|i| i.0 == p)).unwrap_or(0);
        pick(PLACE, 144, &mut places.iter().map(|p| p.1.clone()), place);
        label("Coordinates:", LABEL, 176);
        edit(COORDS, &raw.coords, (X, 176, W, 24));
        k.add("BUTTON", "Advanced Settings", WS_TABSTOP | (BS_AUTOCHECKBOX | BS_PUSHLIKE) as u32, MORE, (X, 210, 130, 26));
        k.add("STATIC", "", SS_ENDELLIPSIS, SUMMARY, (X + 138, 215, W - 138, 20));

        let y = SHORT;
        label("Screen:", MORE_LABEL, y);
        edit(WIDTH, &raw.width, (X, y, 64, 24));
        k.label("×", MORE_LABEL, (X + 72, y + 3, 12, 20));
        edit(HEIGHT, &raw.height, (X + 88, y, 64, 24));
        k.label("pixels", MORE_LABEL, (X + 160, y + 3, 60, 20));
        label("Density:", MORE_LABEL, y + 32);
        typed(DPI, 80, y + 32, &mut DENSITIES.iter().map(u32::to_string), &raw.dpi);
        k.label("dpi", MORE_LABEL, (X + 88, y + 35, 30, 20));
        k.label("", DP, (X + 122, y + 35, W - 122, 20));
        label("Memory:", MORE_LABEL, y + 64);
        pick(RAM, y + 64, &mut ram.iter().map(|&mb| ram_shown(mb)), ram.iter().position(|mb| *mb == raw.ram_mb).unwrap_or(0));
        label("CPU cores:", MORE_LABEL, y + 96);
        pick(CPUS, y + 96, &mut cpus.into_iter(), cpus_item(raw.cpus, most));
        label("Network:", MORE_LABEL, y + 128);
        let c = k.add("BUTTON", "Connected to the internet", WS_TABSTOP | BS_AUTOCHECKBOX as u32, NETWORK, (X, y + 128, W, 24));
        unsafe { SendMessageW(c, BM_SETCHECK, raw.network as usize, 0) };
        label("Time zone:", MORE_LABEL, y + 160);
        typed(ZONE, W, y + 160, &mut std::iter::once(raw.mine.clone()).chain(devices::time_zones()), if raw.zone.is_empty() { &raw.mine } else { &raw.zone });

        k.add("BUTTON", done, WS_TABSTOP | BS_DEFPUSHBUTTON as u32, IDOK, (308, 0, 84, 28));
        k.add("BUTTON", "Cancel", WS_TABSTOP, IDCANCEL, (400, 0, 84, 28));
    });
    let Some(win) = win else { return };
    let place_items = places.iter().map(|p| p.0).collect();
    let form = Form { win, owner, editing, images, supports, suggested: name.into(), frame: raw.frame, model_items, place_items, ram_choices: ram, mine: raw.mine.clone(), advanced: false };
    FORM.set(Some(form));
    with_form(|f| {
        // A phone chosen stays chosen, also if what was typed isn't a screen.
        if raw.phone {
            f.choose_model(models().iter().position(|m| m.phone.map(FrameChoice::Phone) == raw.frame));
        }
        f.screen_changed();
        if raw.custom {
            f.choose_model(None);
        }
        f.image_chosen();
        f.place_chosen();
        f.unfold(false);
        unsafe { EnableWindow(owner, 0) };
    });
    dialog::show(win);
    unsafe {
        SetFocus(GetDlgItem(win, NAME));
        SendDlgItemMessageW(win, NAME, 0x00b1, 0, -1); // EM_SETSEL: all of it, to type over
    }
}

impl Form {
    fn text(&self, id: i32) -> String {
        dialog::text(self.win, id)
    }

    fn set(&self, id: i32, text: &str) {
        dialog::set_text(self.win, id, text);
    }

    fn item(&self, id: i32) -> usize {
        unsafe { SendDlgItemMessageW(self.win, id, CB_GETCURSEL, 0, 0) }.max(0) as usize
    }

    /// What the controls hold now.
    fn read(&self) -> Raw {
        Raw {
            width: self.text(WIDTH),
            height: self.text(HEIGHT),
            dpi: self.text(DPI),
            frame: self.frame,
            phone: self.phone().is_some(),
            ram_mb: self.ram_choices.get(self.item(RAM)).copied().unwrap_or(RAM_DEFAULT),
            cpus: item_cpus(self.item(CPUS)),
            network: unsafe { SendDlgItemMessageW(self.win, NETWORK, BM_GETCHECK, 0, 0) } == 1,
            zone: self.text(ZONE),
            place: self.place_items.get(self.item(PLACE)).and_then(|&i| places().get(i).cloned()).unwrap_or(Place::ZoneCity),
            coords: self.text(COORDS),
            mine: self.mine.clone(),
            custom: self.model().is_none(),
        }
    }

    /// The model chosen with Device, None for Custom.
    fn model(&self) -> Option<Model> {
        self.model_items.get(self.item(MODEL)).and_then(|&i| models().into_iter().nth(i))
    }

    /// Has Device say this model, by its place in `models()`, or Custom.
    fn choose_model(&self, model: Option<usize>) {
        let item = model.and_then(|m| self.model_items.iter().position(|&i| i == m)).unwrap_or(self.model_items.len() - 1);
        unsafe { SendDlgItemMessageW(self.win, MODEL, CB_SETCURSEL, item, 0) };
    }

    /// The phone chosen with Device, in its frame: its screen keeps its shape.
    fn phone(&self) -> Option<&'static Frame> {
        let phone = self.model()?.phone?;
        (self.frame == Some(FrameChoice::Phone(phone))).then_some(phone)
    }

    /// A width or a height typed: a phone's other side follows, and its density, so that
    /// the phone shows as much as it did.
    fn side_typed(&self, id: i32) {
        let Some(phone) = self.phone() else { return };
        let Some(n) = other_side(phone, &self.text(id), id == WIDTH) else { return };
        self.set(if id == WIDTH { HEIGHT } else { WIDTH }, &n.to_string());
        if let Ok(w) = self.text(WIDTH).trim().parse() {
            self.set(DPI, &phone.density_at(w).to_string());
        }
    }

    /// After the size or density changed: the model it is, if any, and its size in dp. A
    /// phone stays that phone, whatever its screen's size, until another is chosen.
    fn screen_changed(&self) {
        let d = self.read().display();
        if self.phone().is_none() {
            self.choose_model(d.and_then(|d| model_of(&models(), d, self.frame)));
        }
        self.set(DP, &dp_shown(d));
        self.summarize();
    }

    /// Closed, Advanced Settings say what in them isn't the default.
    fn summarize(&self) {
        self.set(SUMMARY, &if self.advanced { String::new() } else { advanced_summary(&self.read()) });
    }

    /// A model chosen: its size and density in the boxes, and its frame the device's.
    fn model_chosen(&mut self) {
        let model = self.model();
        // Device no longer says a phone: its frame goes, but a choice of none stays.
        if matches!(self.frame, Some(FrameChoice::Phone(_))) {
            self.frame = None;
        }
        let Some(m) = model else {
            // Custom: its size and density are under Advanced Settings, and it stays
            // chosen until a size typed is a model's.
            self.unfold(true);
            return;
        };
        if let Some(f) = m.phone {
            self.frame = Some(FrameChoice::Phone(f));
        }
        self.set(WIDTH, &m.display.width.to_string());
        self.set(HEIGHT, &m.display.height.to_string());
        self.set(DPI, &m.display.dpi.to_string());
        self.screen_changed();
    }

    /// The coordinates are for a custom location only.
    fn place_chosen(&self) {
        let custom = self.read().place == Place::Custom;
        unsafe { EnableWindow(GetDlgItem(self.win, COORDS), custom as i32) };
    }

    /// Another image chosen: whether it can start, and its name for the device, unless one
    /// was typed.
    fn image_chosen(&mut self) {
        if self.editing.is_some() {
            return;
        }
        let i = self.item(IMAGE);
        let note = match self.supports.get(i) {
            Some(Support::Unsupported(why)) => format!("It can't boot: {why}."),
            Some(Support::Untested) => "zeroemu is tested with one image; others may not start all the way.".into(),
            _ => String::new(),
        };
        self.set(NOTE, &note);
        let name = with_list(|l| l.images.iter().find(|img| Some(&img.dir) == self.images.get(i)).map(|img| devices::default_name(img, &l.devices))).flatten();
        if let Some(name) = name.filter(|_| self.text(NAME) == self.suggested) {
            self.set(NAME, &name);
            self.suggested = name;
        }
    }

    /// Opens or closes Advanced Settings, and sizes the form for them.
    fn unfold(&mut self, on: bool) {
        self.advanced = on;
        let k = unit(self.owner);
        let px = |v: i32| (v as f64 * k).round() as i32;
        let height = SHORT + if on { ADVANCED } else { 0 };
        unsafe {
            SendDlgItemMessageW(self.win, MORE, BM_SETCHECK, on as usize, 0);
            let mut c = GetWindow(self.win, GW_CHILD);
            while !c.is_null() {
                if (WIDTH..=MORE_LABEL).contains(&GetDlgCtrlID(c)) {
                    ShowWindow(c, if on { SW_SHOWNA } else { SW_HIDE });
                }
                c = GetWindow(c, GW_HWNDNEXT);
            }
            for (id, x) in [(IDOK, 308), (IDCANCEL, 400)] {
                SetWindowPos(GetDlgItem(self.win, id), null_mut(), px(x), px(height + 6), 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
        dialog::give_client_size(self.win, (px(WIDE), px(height + 48)), middle_of(self.win));
        self.summarize();
    }

    /// Makes or changes the device: its id, or what is wrong.
    fn done(&self) -> Result<String, String> {
        let (name, raw) = (self.text(NAME), self.read());
        if let Some(d) = &self.editing {
            // What the form showed: the device's settings as it reads them back, its
            // defaults made none, so that a field left alone counts as unchanged.
            let shown = d.shown_as(Raw::from_settings(&d.settings).to_settings(&d.settings).unwrap_or_else(|_| d.settings.clone()));
            let settings = raw.to_settings(&d.settings)?;
            return with_list(|l| l.store.edit(&shown, &name, &settings)).ok_or("the list is gone")?.map(|d| d.id);
        }
        let settings = raw.to_settings(&Settings::default())?;
        let i = self.item(IMAGE);
        if !self.supports.get(i).is_some_and(Support::boots) {
            return Err("choose a system image that can start".into());
        }
        with_list(|l| {
            let image = l.images.iter().find(|img| Some(&img.dir) == self.images.get(i)).ok_or("the system image chosen isn't installed any more: choose another")?;
            l.store.create_with(&name, image, &settings)
        })
        .ok_or("the list is gone")?
        .map(|d| d.id)
    }
}

/// The user is done with the form, or not: it stays if something in it is wrong.
fn finish(win: HWND) {
    let (Some(done), Some(editing)) = (with_form(|f| f.done()), with_form(|f| f.editing.is_some())) else { return };
    match done {
        Ok(id) => {
            unsafe { DestroyWindow(win) };
            refresh(Some(&id));
        }
        Err(e) => say(win, if editing { "The device wasn't changed" } else { "The device wasn't made" }, &e),
    }
}

unsafe extern "system" fn on_message(win: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (id, what) = ((wp & 0xffff) as i32, (wp >> 16) as u32);
    unsafe {
        match message {
            WM_COMMAND if FILLING.get() => {}
            WM_COMMAND => {
                match (id, what) {
                    (IDOK, _) => finish(win),
                    (IDCANCEL, _) => {
                        DestroyWindow(win);
                    }
                    (MORE, _) => {
                        with_form(|f| f.unfold(!f.advanced));
                    }
                    (IMAGE, CBN_SELCHANGE) => {
                        with_form(Form::image_chosen);
                    }
                    (MODEL, CBN_SELCHANGE) => {
                        with_form(Form::model_chosen);
                    }
                    (PLACE, CBN_SELCHANGE) => {
                        with_form(|f| f.place_chosen());
                    }
                    (WIDTH | HEIGHT, EN_CHANGE) => {
                        with_form(|f| {
                            f.side_typed(id);
                            f.screen_changed();
                        });
                    }
                    (DPI, CBN_EDITCHANGE) => {
                        with_form(|f| f.screen_changed());
                    }
                    // The box has the old text until this returns.
                    (DPI, CBN_SELCHANGE) => {
                        with_form(|f| {
                            if let Some(d) = DENSITIES.get(f.item(DPI)) {
                                f.set(DPI, &d.to_string());
                            }
                            f.screen_changed();
                        });
                    }
                    _ => {}
                };
            }
            WM_CLOSE => {
                DestroyWindow(win);
            }
            WM_DESTROY => {
                // Before it's gone, or Windows would bring another program forward.
                if let Some(owner) = FORM.with_borrow(|f| f.as_ref().map(|f| f.owner)) {
                    EnableWindow(owner, 1);
                }
                FORM.set(None);
                dialog::gone(win);
            }
            _ => return DefWindowProcW(win, message, wp, lp),
        }
        0
    }
}

/// The form with Advanced Settings open or not, for a picture of it.
pub(super) fn shown(more: bool) -> Option<HWND> {
    with_form(|f| {
        f.unfold(more);
        f.win
    })
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    fn win() -> HWND {
        FORM.with_borrow(|f| f.as_ref().map_or(null_mut(), |f| f.win))
    }

    fn command(id: i32, what: u32) {
        unsafe { SendMessageW(win(), WM_COMMAND, id as usize | (what as usize) << 16, GetDlgItem(win(), id) as LPARAM) };
    }

    /// Chooses an item as a user does.
    fn pick(id: i32, item: usize) {
        unsafe { SendDlgItemMessageW(win(), id, CB_SETCURSEL, item, 0) };
        command(id, CBN_SELCHANGE);
    }

    fn text(id: i32) -> String {
        dialog::text(win(), id)
    }

    fn item(id: i32) -> usize {
        with_form(|f| f.item(id)).unwrap()
    }

    pub fn edit_as(name: &str, d: &Device) {
        assert_eq!((text(NAME), item(IMAGE)), (d.name.clone(), 0));
        assert!(!text(NOTE).is_empty());
        dialog::set_text(win(), NAME, "A");
        command(IDOK, 0);
        assert!(SAID.take()[0].contains("already"), "another has that name");
        dialog::set_text(win(), NAME, name);
        pick(RAM, with_form(|f| f.ram_choices.iter().position(|&mb| mb == 2048)).unwrap().unwrap());
        unsafe { SendDlgItemMessageW(win(), NETWORK, BM_SETCHECK, 0, 0) };
        command(IDOK, 0);
        assert!(win().is_null() && SAID.take().is_empty());
    }

    pub fn makes_a_device(list: HWND, img: &Image, store: &Store) {
        // The computer may have none, as the list finds when it looks again.
        let install = || with_list(|l| (l.images, l.supports) = (vec![img.clone()], Some(vec![Support::Tested])));
        install();
        make(list);
        assert_eq!((text(NAME).as_str(), text(IDOK).as_str(), text(SUMMARY).as_str()), ("Android 16 (Google Play)", "Create", "(defaults)"));
        assert_eq!(unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(list) }, 0);
        assert!(text(MODEL).starts_with("Medium Phone") && text(IMAGE).ends_with("(tested)") && text(RAM) == "4 GB");
        // A phone has its screen, and keeps its shape.
        let models = models();
        let nine = models.iter().position(|m| m.name == "Pixel 9").unwrap();
        pick(MODEL, with_form(|f| f.model_items.iter().position(|&i| i == nine)).unwrap().unwrap());
        assert_eq!((text(WIDTH), text(HEIGHT), text(DPI)), ("1080".into(), "2424".into(), "420".into()));
        dialog::set_text(win(), WIDTH, "1200");
        assert_eq!((text(HEIGHT).as_str(), text(SUMMARY).contains("1200 × 2694")), ("2694", true));
        assert_eq!(with_form(|f| f.model().map(|m| m.name)), Some(Some("Pixel 9")));
        // Custom opens Advanced Settings; a size of a model's is that model.
        pick(MODEL, models.len());
        assert!(with_form(|f| f.advanced && f.frame.is_none()).unwrap());
        dialog::set_text(win(), WIDTH, "720");
        dialog::set_text(win(), HEIGHT, "1280");
        pick(DPI, 5);
        assert_eq!((with_form(|f| f.model().map(|m| m.name)), text(DPI).as_str(), text(DP).as_str()), (Some(Some("Small Phone")), "320", "360 × 640 dp"));
        // Coordinates are for a custom place.
        let last = with_form(|f| f.place_items.len()).unwrap() - 1;
        pick(PLACE, last);
        dialog::set_text(win(), COORDS, "north");
        command(IDOK, 0);
        assert_eq!(SAID.take().len(), 1);
        dialog::set_text(win(), COORDS, "12.9716, 77.5946");
        dialog::set_text(win(), ZONE, "Asia/Kolkata");
        command(IDOK, 0);
        assert!(SAID.take().is_empty() && win().is_null());
        let d = store.find("Android 16 (Google Play)").unwrap();
        assert_eq!((d.settings.display.map(|d| d.width), d.settings.time_zone.as_deref(), d.settings.frame), (Some(720), Some("Asia/Kolkata"), None));
        assert_eq!(d.settings.location, Some(crate::location::Source::Point { lat: 12.9716, lon: 77.5946 }));
        assert_ne!(unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(list) }, 0);

        install();
        make(list);
        assert_eq!(text(NAME), "Android 16 (Google Play) 2");
        command(IDCANCEL, 0);
        assert!(win().is_null() && store.list().len() == 2);
    }
}
