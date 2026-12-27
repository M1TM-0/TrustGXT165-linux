//! Modal dialogs: messages, names, fire key, key combination and the macro editor.
use crate::{config::Config, daemon, keys, model::*, protocol, skin::*, text::{self, Layout as KeyLayout}};
use eframe::egui::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Confirm {
    Restore,
    DeleteProfile,
    FindLeds,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Naming {
    NewProfile,
    RenameProfile,
    Palette,
}

/// "Open program": what a button starts.
pub struct CommandEditor {
    pub button: usize,
    /// None: a new one.
    pub id: Option<u32>,
    pub name: String,
    pub command: String,
    pub apps: Vec<(String, String)>,
    pub filter: String,
    pub error: String,
}

pub enum Dialog {
    Message(String),
    Confirm(Confirm),
    Name { text: String, what: Naming },
    Command(CommandEditor),
    Fire { button: usize, key: u8, interval: u8, count: u8, capture: bool },
    Combo { button: usize, mods: u8, keys: [u8; 2], capture: bool, held: Vec<u8> },
    Macros(MacroEditor),
}

pub enum Outcome {
    Keep(Dialog),
    Close,
    Action(usize, Action),
    Confirmed(Confirm),
    Named { text: String, what: Naming },
    Command { button: usize, id: Option<u32>, name: String, command: String },
    DeleteCommand(u32),
    Macros(Vec<Macro>),
}

/// None: still open; Some(true): OK; Some(false): cancelled.
fn ok_cancel(ui: &mut Ui, can_ok: bool) -> Option<bool> {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let ok = ui.add_enabled(can_ok, Button::new("OK").min_size(vec2(80.0, 26.0))).clicked();
        let cancel = ui.add_sized(vec2(80.0, 26.0), Button::new("Cancel")).clicked();
        match (ok, cancel) {
            (true, _) => Some(true),
            (_, true) => Some(false),
            _ => None,
        }
    })
    .inner
}

fn key_combo(ui: &mut Ui, id: &str, key: &mut u8, allow: impl Fn(u8) -> bool, none: bool) {
    let label = if *key == 0 { "None" } else { keys::name(*key) };
    ComboBox::from_id_salt(id).selected_text(label).width(150.0).height(260.0).show_ui(ui, |ui| {
        if none {
            ui.selectable_value(key, 0, "None");
        }
        for (code, name) in keys::KEYS.iter().filter(|k| allow(k.0)) {
            ui.selectable_value(key, *code, *name);
        }
    });
}

/// While keys are being captured no widget may react to them.
fn drop_focus(ui: &Ui) {
    ui.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
}

fn capture_button(ui: &mut Ui, capture: &mut bool) {
    let label = if *capture { "Please enter keystroke" } else { "Click here and press the keys" };
    if ui.add_sized(vec2(220.0, 28.0), Button::new(label).selected(*capture)).clicked() {
        *capture = !*capture;
    }
    if *capture {
        drop_focus(ui);
    }
}

impl Dialog {
    pub fn fire(button: usize, current: Action) -> Self {
        match current {
            Action::Fire { key, interval, count } => Dialog::Fire { button, key, interval, count, capture: false },
            _ => Dialog::Fire { button, key: 0xf0, interval: 50, count: 3, capture: false },
        }
    }

    pub fn combo(button: usize, current: Action) -> Self {
        let (mods, keys) = match current {
            Action::Combo { mods, key1, key2 } => (mods, [key1, key2]),
            _ => (0, [0, 0]),
        };
        Dialog::Combo { button, mods, keys, capture: false, held: vec![] }
    }

    pub fn show(self, ctx: &Context, skin: &Skin) -> Outcome {
        if let Dialog::Macros(editor) = self {
            return editor.show(ctx, skin);
        }
        let frame = Frame::new().fill(Color32::from_gray(0x20)).stroke(Stroke::new(1.0, GRAY)).corner_radius(4).inner_margin(20);
        Modal::new(Id::unique("dialog")).frame(frame).show(ctx, |ui| self.body(ui)).inner
    }

    fn body(mut self, ui: &mut Ui) -> Outcome {
        ui.set_max_width(420.0);
        match &mut self {
            Dialog::Message(text) => {
                ui.label(&*text);
                ui.add_space(6.0);
                if ui.add_sized(vec2(80.0, 26.0), Button::new("OK")).clicked() {
                    return Outcome::Close;
                }
            }
            Dialog::Confirm(what) => {
                ui.label(match what {
                    Confirm::Restore => "Are you sure you want to restore?\n\nThe current profile goes back to the defaults and is sent to the mouse.",
                    Confirm::FindLeds => "The mouse will light one LED at a time, in white. Each time, click on the picture where you see it.\n\nYour lighting comes back at the end.",
                    Confirm::DeleteProfile => "Are you sure you want to delete?",
                });
                match ok_cancel(ui, true) {
                    Some(true) => return Outcome::Confirmed(*what),
                    Some(false) => return Outcome::Close,
                    None => {}
                }
            }
            Dialog::Command(editor) => {
                if let Some(outcome) = editor.body(ui) {
                    return outcome;
                }
            }
            Dialog::Name { text, what } => {
                ui.label(if *what == Naming::Palette { "Name of the palette" } else { "Please input profile name" });
                let r = ui.add(TextEdit::singleline(text).char_limit(24).desired_width(220.0));
                if !r.has_focus() && !r.lost_focus() {
                    r.request_focus();
                }
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                match ok_cancel(ui, true) {
                    Some(false) => return Outcome::Close,
                    None if !enter => {}
                    _ => return Outcome::Named { text: std::mem::take(text), what: *what },
                }
            }
            Dialog::Fire { button, key, interval, count, capture } => {
                ui.heading("Fire key");
                capture_button(ui, capture);
                if *capture
                    && let Some((code, _)) = keys::events(ui).into_iter().find(|e| e.1)
                {
                    *key = code;
                    *capture = false;
                }
                Grid::new("fire").num_columns(2).spacing(vec2(16.0, 8.0)).show(ui, |ui| {
                    ui.label("Key");
                    key_combo(ui, "fire key", key, |_| true, false);
                    ui.end_row();
                    ui.label("Loop ( 1-255 )");
                    ui.add(DragValue::new(count).range(1..=255));
                    ui.end_row();
                    ui.label("Intervals ( 5-255 )");
                    ui.add(DragValue::new(interval).range(5..=255));
                    ui.end_row();
                });
                ui.small("Note: The smaller intervals value is, the faster speed of keystroke is.");
                match ok_cancel(ui, *key != 0) {
                    Some(true) => return Outcome::Action(*button, Action::Fire { key: *key, interval: *interval, count: *count }),
                    Some(false) => return Outcome::Close,
                    None => {}
                }
            }
            Dialog::Combo { button, mods, keys: chosen, capture, held } => {
                ui.heading("Key Combination");
                let was = *capture;
                capture_button(ui, capture);
                if *capture {
                    if !was {
                        held.clear();
                        *mods = 0;
                        *chosen = [0, 0];
                    }
                    for (code, down) in keys::events(ui) {
                        if !down {
                            held.retain(|k| *k != code);
                            // Everything released again: done.
                            if held.is_empty() && (*mods != 0 || chosen[0] != 0) {
                                *capture = false;
                            }
                            continue;
                        }
                        if !held.contains(&code) {
                            held.push(code);
                        }
                        if keys::is_modifier(code) {
                            *mods |= 1 << (code - 0xe0);
                        } else if chosen[0] == 0 {
                            chosen[0] = code;
                        } else if chosen[0] != code && chosen[1] == 0 {
                            chosen[1] = code;
                        }
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    for (bit, name) in MODS {
                        let mut on = *mods & bit != 0;
                        if ui.checkbox(&mut on, name).changed() {
                            *mods ^= bit;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    let plain = |k| !keys::is_modifier(k) && !keys::is_mouse(k);
                    key_combo(ui, "key 1", &mut chosen[0], plain, true);
                    ui.label("+");
                    key_combo(ui, "key 2", &mut chosen[1], plain, true);
                });
                match ok_cancel(ui, *mods != 0 || *chosen != [0, 0]) {
                    Some(true) => return Outcome::Action(*button, Action::Combo { mods: *mods, key1: chosen[0], key2: chosen[1] }),
                    Some(false) => return Outcome::Close,
                    None => {}
                }
            }
            Dialog::Macros(_) => unreachable!("shown by MacroEditor"),
        }
        Outcome::Keep(self)
    }
}

fn has_program(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).exists()))
}

fn common_actions() -> Vec<(&'static str, &'static str)> {
    let (area, full) = if has_program("hyde-shell") {
        ("hyde-shell screenshot s", "hyde-shell screenshot p")
    } else {
        ("grim -g \"$(slurp)\" - | wl-copy", "grim - | wl-copy")
    };
    vec![
        ("Screenshot of an area", area),
        ("Screenshot of the screen", full),
        ("Microphone on/off", "wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle"),
        ("Lock the screen", "loginctl lock-session"),
    ]
}

impl CommandEditor {
    fn body(&mut self, ui: &mut Ui) -> Option<Outcome> {
        ui.heading("Open program");
        ui.horizontal(|ui| {
            ComboBox::from_id_salt("apps").selected_text("Installed programs").width(180.0).height(300.0)
                .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                .show_ui(ui, |ui| {
                    ui.add(TextEdit::singleline(&mut self.filter).hint_text("Search").desired_width(200.0)).request_focus();
                    let filter = self.filter.to_lowercase();
                    for (name, command) in self.apps.iter().filter(|a| a.0.to_lowercase().contains(&filter)) {
                        if ui.selectable_label(self.command == *command, name).clicked() {
                            (self.name, self.command) = (name.clone(), command.clone());
                            ui.close();
                        }
                    }
                });
            ComboBox::from_id_salt("actions").selected_text("Common actions").width(180.0).show_ui(ui, |ui| {
                for (name, command) in common_actions() {
                    if ui.selectable_label(self.command == command, name).clicked() {
                        (self.name, self.command) = (name.into(), command.into());
                    }
                }
            });
        });
        ui.label("Name");
        ui.add(TextEdit::singleline(&mut self.name).char_limit(24).desired_width(370.0));
        ui.label("Command");
        ui.add(TextEdit::singleline(&mut self.command).desired_width(370.0));
        let ready = !self.name.trim().is_empty() && !self.command.trim().is_empty();
        let mut delete = false;
        ui.horizontal(|ui| {
            if ui.add_enabled(ready, Button::new("Test now")).clicked() {
                self.error = daemon::launch(&self.command).err().unwrap_or_default();
            }
            delete = self.id.is_some() && ui.button("Delete").on_hover_text("Buttons using it are disabled").clicked();
        });
        if !self.error.is_empty() {
            ui.colored_label(RED, &self.error);
        }
        if let (true, Some(id)) = (delete, self.id) {
            return Some(Outcome::DeleteCommand(id));
        }
        match ok_cancel(ui, ready)? {
            true => Some(Outcome::Command {
                button: self.button,
                id: self.id,
                name: self.name.trim().into(),
                command: self.command.trim().into(),
            }),
            false => Some(Outcome::Close),
        }
    }
}

/// Works on a copy; nothing changes until OK.
pub struct MacroEditor {
    macros: Vec<Macro>,
    next_id: u32,
    sel: usize,
    /// Macros assigned to a button of some profile cannot be deleted.
    in_use: Vec<u32>,
    recording: bool,
    /// Time of the last recorded event.
    last: Option<f64>,
    auto_delay: bool,
    insert: u8,
    text: String,
    layout: KeyLayout,
    note: String,
}

impl MacroEditor {
    pub fn new(cfg: &Config, layout: KeyLayout) -> Self {
        MacroEditor {
            macros: cfg.macros.clone(),
            next_id: cfg.next_macro_id(),
            sel: 0,
            in_use: cfg.profiles.iter().flat_map(protocol::used_macros).collect(),
            recording: false,
            last: None,
            auto_delay: true,
            insert: 0x04,
            text: String::new(),
            layout,
            note: String::new(),
        }
    }

    #[cfg(test)]
    pub fn events_mut(&mut self) -> &mut Vec<MacroEvent> {
        &mut self.macros[self.sel].events
    }

    fn record(&mut self, ui: &Ui) {
        drop_focus(ui);
        let now = ui.input(|i| i.time);
        for (code, down) in keys::events(ui) {
            let m = &mut self.macros[self.sel];
            let is_down = m.events.iter().rev().find(|e| e.code == code).is_some_and(|e| e.down);
            if down && is_down {
                continue;
            }
            if let (Some(t), true, Some(e)) = (self.last, self.auto_delay, m.events.last_mut()) {
                e.delay_ms = (((now - t) * 1000.0).round() as u32).clamp(1, 25_500);
            }
            self.last = Some(now);
            // Some shortcuts only report the release; add the press they lost.
            if !down && !is_down {
                m.events.push(MacroEvent { code, down: true, delay_ms: 10 });
            }
            m.events.push(MacroEvent { code, down, delay_ms: 10 });
            if protocol::macro_size(m) + 8 > protocol::MACRO_CAPACITY {
                self.recording = false;
                self.note = "The macro is full.".into();
                break;
            }
        }
        ui.ctx().request_repaint();
    }

    fn show(mut self, ctx: &Context, skin: &Skin) -> Outcome {
        let frame = Frame::new();
        Modal::new(Id::unique("macros")).frame(frame).show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(767.0, 418.0), Sense::hover());
            skin.image(ui, "macro_nr", rect.min);
            let column = |x: f32, w: f32| Rect::from_min_size(rect.min + vec2(x, 20.0), vec2(w, 378.0));
            let mut outcome = None;
            ui.scope_builder(UiBuilder::new().max_rect(column(22.0, 190.0)), |ui| self.list(ui));
            ui.scope_builder(UiBuilder::new().max_rect(column(230.0, 306.0)), |ui| self.events(ui));
            ui.scope_builder(UiBuilder::new().max_rect(column(556.0, 190.0)), |ui| outcome = self.options(ui, skin));
            match outcome {
                Some(true) => Outcome::Macros(self.macros),
                Some(false) => Outcome::Close,
                None => Outcome::Keep(Dialog::Macros(self)),
            }
        }).inner
    }

    fn list(&mut self, ui: &mut Ui) {
        ui.heading("Macro");
        ScrollArea::vertical().id_salt("macro list").max_height(270.0).min_scrolled_height(270.0).auto_shrink(false).show(ui, |ui| {
            for (i, m) in self.macros.iter().enumerate() {
                let r = ui.add_enabled(!self.recording, Button::selectable(i == self.sel, &m.name).min_size(vec2(170.0, 22.0)));
                if r.clicked() {
                    self.sel = i;
                    self.note.clear();
                }
            }
        });
        if let Some(m) = self.macros.get_mut(self.sel) {
            ui.add_enabled(!self.recording, TextEdit::singleline(&mut m.name).char_limit(20).desired_width(180.0));
        }
        ui.add_enabled_ui(!self.recording, |ui| {
            ui.horizontal(|ui| {
                if ui.button("New macro").clicked() {
                    let name = (1..).map(|i| format!("Macro{i}")).find(|n| self.macros.iter().all(|m| m.name != *n)).unwrap();
                    self.macros.push(Macro { id: self.next_id, name, mode: LoopMode::Times, count: 1, events: vec![] });
                    self.next_id += 1;
                    self.sel = self.macros.len() - 1;
                    self.note.clear();
                }
                if ui.add_enabled(self.sel < self.macros.len(), Button::new("Delete")).clicked() {
                    if self.in_use.contains(&self.macros[self.sel].id) {
                        self.note = "This item is being used and cannot be deleted.".into();
                    } else {
                        self.macros.remove(self.sel);
                        self.sel = self.sel.min(self.macros.len().saturating_sub(1));
                    }
                }
            });
        });
    }

    fn events(&mut self, ui: &mut Ui) {
        ui.heading("Key list");
        let recording = self.recording;
        let Some(m) = self.macros.get_mut(self.sel) else {
            ui.label("Please create a macro first.");
            return;
        };
        let mut remove = None;
        let mut swap = None;
        let count = m.events.len();
        ScrollArea::vertical().id_salt("events").max_height(318.0).auto_shrink(false).stick_to_bottom(recording).show(ui, |ui| {
            ui.add_enabled_ui(!recording, |ui| {
                Grid::new("event grid").num_columns(6).striped(true).min_col_width(20.0).spacing(vec2(6.0, 3.0)).show(ui, |ui| {
                    for (i, e) in m.events.iter_mut().enumerate() {
                        ui.colored_label(if e.down { Color32::from_rgb(0x7c, 0xd6, 0x7c) } else { GRAY }, if e.down { "Down" } else { "Up" });
                        ui.add_sized(vec2(80.0, 18.0), Label::new(keys::name(e.code)).truncate());
                        ui.add(DragValue::new(&mut e.delay_ms).range(1..=25_500).suffix(" ms")).on_hover_text("Delay after this event");
                        if ui.add_enabled(i > 0, Button::new("^").small()).clicked() {
                            swap = Some(i - 1);
                        }
                        if ui.add_enabled(i + 1 < count, Button::new("v").small()).clicked() {
                            swap = Some(i);
                        }
                        if ui.add(Button::new("×").small()).clicked() {
                            remove = Some(i);
                        }
                        ui.end_row();
                    }
                });
            });
        });
        if let Some(i) = swap {
            m.events.swap(i, i + 1);
        }
        if let Some(i) = remove {
            m.events.remove(i);
        }
        let used = protocol::macro_size(m);
        let color = if used > protocol::MACRO_CAPACITY { RED } else { GRAY };
        ui.horizontal(|ui| {
            ui.colored_label(color, format!("{used} / {} bytes", protocol::MACRO_CAPACITY));
            ui.colored_label(RED, &self.note);
        });
    }

    fn options(&mut self, ui: &mut Ui, skin: &Skin) -> Option<bool> {
        let label = if self.recording { "Stop record" } else { "Start record" };
        let at = ui.cursor().min + vec2(24.0, 0.0);
        let has_macro = self.sel < self.macros.len();
        if skin.button(ui, "recbtn", at, label).clicked() {
            if has_macro {
                self.recording = !self.recording;
                self.last = None;
                self.note.clear();
            } else {
                self.note = "Please select a macro first.".into();
            }
        }
        ui.add_space(38.0);
        ui.checkbox(&mut self.auto_delay, "Automatic insert delay");
        if self.recording {
            ui.colored_label(RED, "Recording: press the keys.");
            self.record(ui);
            return None;
        }
        if let Some(m) = self.macros.get_mut(self.sel) {
            ui.separator();
            ui.horizontal(|ui| {
                ui.spacing_mut().button_padding.x = 4.0;
                ui.radio_value(&mut m.mode, LoopMode::Times, "Specified cycle times");
                ui.add_enabled(m.mode == LoopMode::Times, DragValue::new(&mut m.count).range(1..=65_535));
            });
            ui.radio_value(&mut m.mode, LoopMode::UntilReleased, "Cycle until the key released");
            ui.radio_value(&mut m.mode, LoopMode::UntilAnyKey, "Cycle until any key pressed");
            ui.separator();
            ui.label("Insert event");
            key_combo(ui, "insert", &mut self.insert, |_| true, false);
            ui.horizontal(|ui| {
                for (label, down) in [("Key down", true), ("Key up", false)] {
                    if ui.button(label).clicked() {
                        m.events.push(MacroEvent { code: self.insert, down, delay_ms: 10 });
                    }
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Insert text").on_hover_text("The keyboard has to match the one set in the system");
                ui.selectable_value(&mut self.layout, KeyLayout::Abnt2, "BR");
                ui.selectable_value(&mut self.layout, KeyLayout::Us, "US");
            });
            let add = ui.horizontal(|ui| {
                ui.add(TextEdit::singleline(&mut self.text).hint_text("Text to type").desired_width(118.0));
                ui.add_enabled(!self.text.is_empty(), Button::new("Add")).clicked()
            });
            if add.inner {
                match text::events(&self.text, self.layout) {
                    Err(c) => self.note = format!("This keyboard cannot type \"{c}\"."),
                    Ok(new) => {
                        let mut longer = m.clone();
                        longer.events.extend(new);
                        let size = protocol::macro_size(&longer);
                        if size > protocol::MACRO_CAPACITY {
                            self.note = format!("Too long: it would need {size}.");
                        } else {
                            *m = longer;
                            self.text.clear();
                            self.note.clear();
                        }
                    }
                }
            }
        }
        let fits = self.macros.iter().all(|m| protocol::macro_size(m) <= protocol::MACRO_CAPACITY && !m.name.trim().is_empty());
        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| ok_cancel(ui, fits)).inner
    }
}
