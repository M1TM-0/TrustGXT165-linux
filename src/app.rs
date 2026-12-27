//! The main window: same layout as the original program.
use crate::{apps, config::Config, daemon, device, dialogs::*, model::*, skin::*, system::SystemParams, text::Layout as KeyLayout};
use eframe::egui::*;
use std::{path::PathBuf, sync::mpsc};

pub const SIZE: Vec2 = vec2(1030.0, 662.0);

pub struct App {
    pub cfg: Config,
    saved: Config,
    path: PathBuf,
    system: SystemParams,
    skin: Skin,
    /// Open section on the right.
    pub tab: Option<usize>,
    dpi_sel: usize,
    pub dialog: Option<Dialog>,
    /// Running work on the mouse.
    job: Option<mpsc::Receiver<Result<Done, String>>>,
    /// Never touch the mouse, only print.
    pub dry: bool,
    /// Profile being sent by "Apply".
    sending: Option<Profile>,
    /// Keyboard for text macros.
    pub layout: KeyLayout,
    pub finder: Option<Finder>,
    gradient: [[u8; 3]; 2],
    /// Open file chooser; true = import.
    chooser: Option<mpsc::Receiver<Option<(bool, PathBuf)>>>,
    status: String,
}

/// What a job on the mouse was for.
enum Done {
    Applied,
    /// One LED lit by the finder; the report as it was before.
    Lit(Vec<u8>),
    Restored,
}

/// "Find LEDs": lights one LED at a time and the user clicks where it is.
pub struct Finder {
    pub led: usize,
    pub found: [[f32; 2]; LEDS],
    /// Lighting to put back at the end.
    before: Option<Vec<u8>>,
}

const MOUSE: Vec2 = vec2(365.0, 100.0);

enum Pick {
    Set(Action),
    Fire,
    Combo,
    /// Edit this command, or a new one.
    Command(Option<u32>),
}

impl App {
    pub fn new(ctx: &Context, path: PathBuf, system: SystemParams) -> Self {
        let (cfg, warning) = Config::load(&path);
        App {
            saved: cfg.clone(),
            system: cfg.system.clone().unwrap_or(system),
            cfg,
            path,
            skin: Skin::load(ctx),
            tab: Some(0),
            dpi_sel: 1,
            dialog: warning.map(Dialog::Message),
            job: None,
            dry: device::dry_run(),
            sending: None,
            layout: KeyLayout::Abnt2,
            finder: None,
            gradient: [[255, 0, 0], [0, 0, 255]],
            chooser: None,
            status: String::new(),
        }
    }

    fn profile(&mut self) -> &mut Profile {
        &mut self.cfg.profiles[self.cfg.current]
    }

    fn message(&mut self, text: impl Into<String>) {
        self.dialog = Some(Dialog::Message(text.into()));
    }

    fn set_action(&mut self, button: usize, action: Action) {
        let mut buttons = self.profile().buttons;
        buttons[button] = action;
        if buttons.contains(&Action::Left) {
            self.profile().buttons = buttons;
            self.status.clear();
        } else {
            self.message("At least one button must be configured as \"click\"!");
        }
    }

    /// Sends the current profile to the mouse, in the background.
    fn apply(&mut self, ctx: &Context) {
        let (profile, macros) = (self.profile().clone(), self.cfg.macros.clone());
        self.sending = Some(profile.clone());
        self.start(ctx, move |t| device::apply(t, &profile, &macros).map(|_| Done::Applied));
    }

    fn start(&mut self, ctx: &Context, work: impl FnOnce(&mut dyn device::Transport) -> Result<Done, String> + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let (ctx, dry) = (ctx.clone(), self.dry);
        std::thread::spawn(move || {
            let _ = tx.send(device::connect(dry).and_then(|mut t| work(&mut *t)));
            ctx.request_repaint();
        });
        self.job = Some(rx);
    }

    /// Lights only the LED the finder is at.
    fn light_one(&mut self, ctx: &Context) {
        let Some(f) = &self.finder else { return };
        let mut p = Profile { effect: ZONES, ..Default::default() };
        p.lights[ZONES].colors = [[0; 3]; LEDS];
        p.lights[ZONES].colors[f.led] = [255; 3];
        self.start(ctx, move |t| device::apply_light(t, &p).map(Done::Lit));
    }

    /// Ends the finder and puts the lighting back.
    fn stop_finder(&mut self, ctx: &Context) {
        if let Some(before) = self.finder.take().and_then(|f| f.before) {
            self.start(ctx, move |t| device::restore_light(t, &before).map(|_| Done::Restored));
        }
    }

    fn finder_ui(&mut self, ui: &mut Ui, o: Pos2) {
        let ctx = ui.ctx().clone();
        let rect = Rect::from_min_size(o + MOUSE, vec2(280.0, 440.0));
        let r = ui.interact(rect, ui.scope_id().with("finder"), Sense::click());
        let Some(f) = &mut self.finder else { return };
        for (i, z) in f.found[..f.led].iter().enumerate() {
            let c = rect.min + vec2(z[0], z[1]);
            ui.painter().circle(c, 9.0, Color32::from_black_alpha(180), Stroke::new(1.5, Color32::WHITE));
            text(ui, c, Align2::CENTER_CENTER, &(i + 1).to_string());
        }
        let ready = self.job.is_none();
        let bar = Rect::from_center_size(o + vec2(505.0, 60.0), vec2(400.0, 60.0));
        ui.painter().rect(bar, 4.0, Color32::from_black_alpha(220), Stroke::new(1.0, RED), StrokeKind::Inside);
        let msg = format!("Light {} of {LEDS}: click on the picture where the mouse is lit.", f.led + 1);
        text(ui, bar.center() - vec2(0.0, 14.0), Align2::CENTER_CENTER, &msg);
        if self.skin.button(ui, "btn", bar.center() + vec2(-50.0, 2.0), "Cancel").clicked() && ready {
            self.stop_finder(&ctx);
            return;
        }
        if r.hovered() {
            ctx.set_cursor_icon(CursorIcon::Crosshair);
        }
        if let Some(p) = r.interact_pointer_pos().filter(|_| r.clicked() && ready) {
            let at = p - rect.min;
            f.found[f.led] = [at.x, at.y];
            f.led += 1;
            if f.led == LEDS {
                self.cfg.zones = Some(f.found);
                self.stop_finder(&ctx);
            } else {
                self.light_one(&ctx);
            }
        }
    }

    /// The lights on the picture, when each LED has its own color.
    fn paint_zones(&mut self, ui: &mut Ui, o: Pos2) {
        let (Some(zones), Some(1), ZONES) = (self.cfg.zones, self.tab, self.profile().effect) else { return };
        for (i, z) in zones.iter().enumerate() {
            let c = o + MOUSE + vec2(z[0], z[1]);
            let color = &mut self.cfg.profiles[self.cfg.current].lights[ZONES].colors[i];
            let [r, g, b] = *color;
            for (radius, alpha) in [(30.0, 40), (24.0, 60), (18.0, 90)] {
                ui.painter().circle_filled(c, radius, Color32::from_rgba_unmultiplied(r, g, b, alpha));
            }
            swatch(ui, c - vec2(12.0, 10.0), color);
        }
    }

    fn fill(&mut self, stops: &[[u8; 3]]) {
        // From top to bottom once the places are known, so both sides match.
        let height: [f32; LEDS] = match self.cfg.zones {
            Some(z) => z.map(|p| p[1]),
            None => std::array::from_fn(|i| i as f32),
        };
        let (min, max) = height.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        self.profile().lights[ZONES].colors = height.map(|h| gradient(stops, (h - min) / (max - min).max(1.0)));
    }

    fn zones_panel(&mut self, ui: &mut Ui, o: Pos2) {
        text(ui, o + vec2(20.0, 98.0), Align2::LEFT_CENTER, "Color of each light");
        for i in 0..LEDS {
            let at = o + vec2(20.0 + 30.0 * i as f32, 112.0);
            swatch(ui, at, &mut self.profile().lights[ZONES].colors[i]);
            text(ui, at + vec2(12.0, 30.0), Align2::CENTER_CENTER, &(i + 1).to_string());
        }
        text(ui, o + vec2(20.0, 176.0), Align2::LEFT_CENTER, "Gradient");
        for (i, x) in [76.0, 102.0].into_iter().enumerate() {
            swatch(ui, o + vec2(x, 166.0), &mut self.gradient[i]);
        }
        if self.skin.button(ui, "btn", o + vec2(132.0, 164.0), "Fill").clicked() {
            self.fill(&self.gradient.clone());
        }
        let combo = self.skin.button(ui, "combo2", o + vec2(20.0, 206.0), "Palettes");
        let mut own = None;
        let mut remove = None;
        let picked = popup(&combo, 149.0, |ui| {
            ScrollArea::vertical().max_height(110.0).show(ui, |ui| for (i, p) in self.cfg.palettes.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if ui.add_sized(vec2(118.0, 20.0), Button::selectable(false, &p.name).truncate()).clicked() {
                        own = Some(p.colors);
                        ui.close();
                    }
                    if ui.small_button("×").on_hover_text("Delete this palette").clicked() {
                        remove = Some(i);
                    }
                });
            });
            if !self.cfg.palettes.is_empty() {
                ui.separator();
            }
            PALETTES.iter().filter(|p| item(ui, p.0, false)).last()
        });
        if let Some(p) = picked.flatten() {
            self.fill(p.1);
        }
        if let Some(colors) = own {
            self.profile().lights[ZONES].colors = colors;
        }
        if let Some(i) = remove {
            self.cfg.palettes.remove(i);
        }
        if self.skin.button(ui, "add", o + vec2(178.0, 206.0), "").on_hover_text("Save these colors as a palette").clicked() {
            let text = format!("Palette{}", self.cfg.palettes.len() + 1);
            self.dialog = Some(Dialog::Name { text, what: Naming::Palette });
        }
        if self.skin.button(ui, "btn", o + vec2(20.0, 246.0), "Find LEDs").clicked() {
            self.dialog = Some(Dialog::Confirm(Confirm::FindLeds));
        }
        let hint = if self.cfg.zones.is_some() { "Click the lights on the picture to paint." } else { "Find LEDs once to paint on the picture." };
        ui.painter().text(o + vec2(20.0, 292.0), Align2::LEFT_CENTER, hint, FontId::proportional(10.5), GRAY);
    }

    fn choose_file(&mut self, import: bool, ctx: &Context) {
        let (tx, rx) = mpsc::channel();
        let (name, ctx) = (self.profile().name.clone(), ctx.clone());
        std::thread::spawn(move || {
            let d = rfd::FileDialog::new().add_filter("GXT 165 profile", &["json"]);
            let file = if import {
                d.set_title("Import profile").pick_file()
            } else {
                d.set_title("Export profile").set_file_name(format!("{name}.json")).save_file()
            };
            let _ = tx.send(file.map(|f| (import, f)));
            ctx.request_repaint();
        });
        self.chooser = Some(rx);
    }

    fn background_results(&mut self) {
        match self.job.as_ref().map(|j| j.try_recv()) {
            Some(Ok(Ok(done))) => {
                self.job = None;
                match done {
                    Done::Applied => {
                        self.status = format!("\"{}\" applied to the mouse.", self.profile().name);
                        self.cfg.applied = self.sending.take();
                    }
                    Done::Restored => self.status = "Press Apply to send your colors.".into(),
                    Done::Lit(before) => {
                        if let Some(f) = &mut self.finder {
                            f.before.get_or_insert(before);
                        }
                    }
                }
            }
            Some(Ok(Err(e))) => {
                self.job = None;
                self.finder = None;
                self.message(e);
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => {
                self.job = None;
                self.message("Applying stopped unexpectedly.");
            }
            _ => {}
        }
        match self.chooser.as_ref().map(|j| j.try_recv()) {
            Some(Ok(Some((import, file)))) => {
                self.chooser = None;
                let done = if import { self.cfg.import(&file) } else { self.cfg.export(&file) };
                match done {
                    Ok(()) => self.status = if import { "Profile imported." } else { "Profile exported." }.into(),
                    Err(e) => self.message(e),
                }
            }
            Some(Ok(None)) | Some(Err(mpsc::TryRecvError::Disconnected)) => self.chooser = None,
            _ => {}
        }
    }

    fn left_panel(&mut self, ui: &mut Ui, o: Pos2) {
        for i in 0..BUTTONS {
            let y = 50.0 + 31.0 * i as f32;
            self.skin.image(ui, &format!("number{}", i + 1), o + vec2(41.0, y - 1.0));
            let current = self.profile().buttons[i];
            let label = current.label(&self.cfg.macros, &self.cfg.commands);
            let r = self.skin.button(ui, "button2", o + vec2(75.0, y), &label);
            let pick = popup(&r, 179.0, |ui| button_menu(ui, current, &self.cfg)).flatten();
            match pick {
                Some(Pick::Set(a)) => self.set_action(i, a),
                Some(Pick::Fire) => self.dialog = Some(Dialog::fire(i, current)),
                Some(Pick::Combo) => self.dialog = Some(Dialog::combo(i, current)),
                Some(Pick::Command(id)) => {
                    let old = self.cfg.commands.iter().find(|c| Some(c.id) == id).cloned();
                    let (name, command) = old.map(|c| (c.name, c.command)).unwrap_or_default();
                    let (apps, filter, error) = (apps::installed(), String::new(), String::new());
                    self.dialog = Some(Dialog::Command(CommandEditor { button: i, id, name, command, apps, filter, error }));
                }
                None => {}
            }
        }
        if self.skin.button(ui, "btn", o + vec2(110.0, 320.0), "Macro Editor").clicked() {
            self.dialog = Some(Dialog::Macros(MacroEditor::new(&self.cfg, self.layout)));
        }

        text(ui, o + vec2(42.0, 431.0), Align2::LEFT_CENTER, "Profile");
        let name = self.profile().name.clone();
        let combo = self.skin.button(ui, "combo", o + vec2(42.0, 445.0), &name);
        let picked = popup(&combo, 189.0, |ui| {
            let mut picked = None;
            for (i, p) in self.cfg.profiles.iter().enumerate() {
                if item(ui, &p.name, i == self.cfg.current) {
                    picked = Some(i);
                }
            }
            picked
        });
        if let Some(i) = picked.flatten() {
            self.cfg.current = i;
            self.status = "Press Apply to send this profile to the mouse.".into();
        }

        if self.skin.button(ui, "add", o + vec2(42.0, 480.0), "").on_hover_text("New profile").clicked() {
            self.dialog = Some(Dialog::Name { text: self.cfg.free_name(""), what: Naming::NewProfile });
        }
        if self.skin.button(ui, "del", o + vec2(112.0, 480.0), "").on_hover_text("Delete profile").clicked() {
            if self.cfg.profiles.len() == 1 {
                self.message("Keep at least one profile.");
            } else {
                self.dialog = Some(Dialog::Confirm(Confirm::DeleteProfile));
            }
        }
        let more = self.skin.button(ui, "dot", o + vec2(182.0, 480.0), "");
        let ctx = ui.ctx().clone();
        popup(&more, 130.0, |ui| {
            if item(ui, "Rename", false) {
                self.dialog = Some(Dialog::Name { text: name.clone(), what: Naming::RenameProfile });
            }
            if item(ui, "Import profile", false) {
                self.choose_file(true, &ctx);
            }
            if item(ui, "Export profile", false) {
                self.choose_file(false, &ctx);
            }
        });
    }

    fn right_panel(&mut self, ui: &mut Ui, o: Pos2) {
        let mut y = 41.0;
        for (i, (title, height)) in
            [("DPI Setting", 398.0), ("Lighting", 321.0), ("Mouse Parameter", 301.0), ("Polling Rate", 120.0)].into_iter().enumerate()
        {
            let at = o + vec2(743.0, y);
            let open = self.tab == Some(i);
            let rect = Rect::from_min_size(at, vec2(245.0, 25.0));
            let r = ui.interact(rect, ui.scope_id().with(("header", i)), Sense::click());
            r.widget_info(|| WidgetInfo::labeled(Role::Button, true, title));
            self.skin.image(ui, if open { "header_ov" } else if r.hovered() { "header_ov2" } else { "header_nr" }, at);
            text(ui, at + vec2(10.0, 12.5), Align2::LEFT_CENTER, title);
            if r.clicked() {
                self.tab = if open { None } else { Some(i) };
            }
            y += 30.0;
            if open {
                let body = Rect::from_min_size(o + vec2(743.0, y - 4.0), vec2(244.0, height));
                ui.painter().rect_filled(body, 0.0, Color32::from_black_alpha(200));
                let at = body.min;
                match i {
                    0 => self.dpi(ui, at),
                    1 => self.lighting(ui, at),
                    2 => self.mouse_parameters(ui, at),
                    _ => self.polling(ui, at),
                }
                y += height;
            }
        }
    }

    fn dpi(&mut self, ui: &mut Ui, o: Pos2) {
        text(ui, o + vec2(21.0, 27.0), Align2::LEFT_CENTER, "ON");
        text(ui, o + vec2(52.0, 27.0), Align2::LEFT_CENTER, "DPI");
        for i in 0..DPI_LEVELS {
            let y = 44.0 + 52.0 * i as f32;
            let level = self.profile().dpi[i];
            let mut on = level.on;
            let others = self.profile().dpi.iter().enumerate().any(|(k, d)| k != i && d.on);
            if self.skin.check(ui, o + vec2(23.0, y + 15.0), &mut on, "").clicked() {
                if on || others {
                    self.profile().dpi[i].on = on;
                } else {
                    self.message("You can not disable all DPI.");
                }
            }
            let at = o + vec2(40.0, y);
            let r = ui.interact(Rect::from_min_size(at, vec2(42.0, 42.0)), ui.scope_id().with(("dpi", i)), Sense::click());
            r.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("DPI {}", i + 1)));
            if r.clicked() {
                self.dpi_sel = i;
            }
            let sel = self.dpi_sel == i;
            self.skin.image(ui, if sel || r.hovered() { "dpigrid_dn" } else { "dpigrid_nr" }, at);
            text(ui, at + vec2(21.0, 12.0), Align2::CENTER_CENTER, &format!("DPI {}", i + 1));
            ui.painter().rect_filled(Rect::from_min_size(at + vec2(4.0, 23.0), vec2(34.0, 15.0)), 0.0, Color32::BLACK);
            let color = match () {
                _ if sel => RED,
                _ if level.on => Color32::WHITE,
                _ => Color32::from_gray(0x70),
            };
            ui.painter().text(at + vec2(21.0, 31.0), Align2::CENTER_CENTER, level.dpi, FontId::proportional(11.5), color);
        }
        for i in 0..DPI_LEVELS {
            let code = self.profile().dpi_led[i];
            let rect = Rect::from_min_size(o + vec2(98.0, 57.0 + 52.0 * i as f32), vec2(18.0, 18.0));
            let r = ui.interact(rect, ui.scope_id().with(("dpi led", i)), Sense::click()).on_hover_text("LED color of this level");
            r.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("LED color {}", i + 1)));
            let [red, g, b] = DPI_COLORS.iter().find(|c| c.0 == code).map_or([0; 3], |c| c.2);
            let edge = if r.hovered() { Color32::WHITE } else { GRAY };
            ui.painter().rect(rect, 4.0, Color32::from_rgb(red, g, b), Stroke::new(1.0, edge), StrokeKind::Inside);
            let picked = popup(&r, 90.0, |ui| DPI_COLORS.iter().filter(|c| item(ui, c.1, c.0 == code)).last());
            if let Some(c) = picked.flatten() {
                self.profile().dpi_led[i] = c.0;
            }
        }
        let dash = Shape::dashed_line(&[o + vec2(138.0, 41.0), o + vec2(138.0, 350.0)], Stroke::new(1.0, Color32::from_gray(0x60)), 5.0, 4.0);
        ui.painter().extend(dash);

        text(ui, o + vec2(196.0, 29.0), Align2::CENTER_CENTER, "200");
        text(ui, o + vec2(196.0, 366.0), Align2::CENTER_CENTER, "10000");
        let track = Rect::from_min_max(o + vec2(194.0, 44.0), o + vec2(198.0, 346.0));
        ui.painter().rect_filled(track, 1.0, Color32::from_gray(0xb8));
        let r = ui.interact(track.expand2(vec2(16.0, 0.0)), ui.scope_id().with("dpi slider"), Sense::click_and_drag());
        let last = (DPI_STEPS().len() - 1) as f32;
        let sel = self.dpi_sel;
        let mut pos = dpi_position(self.profile().dpi[sel].dpi) as i32;
        if let Some(p) = r.interact_pointer_pos().filter(|_| r.is_pointer_button_down_on() || r.clicked()) {
            pos = ((p.y - track.top() - 15.0) / (track.height() - 30.0) * last).round() as i32;
        } else if r.hovered() {
            // One wheel notch is one step.
            let wheel = ui.input(|i| i.events.iter().map(|e| if let Event::MouseWheel { delta, .. } = e { delta.y } else { 0.0 }).sum::<f32>());
            pos -= wheel.signum() as i32 * (wheel != 0.0) as i32;
        }
        let pos = pos.clamp(0, last as i32);
        self.profile().dpi[sel].dpi = DPI_STEPS()[pos as usize];
        let y = track.top() + pos as f32 / last * (track.height() - 30.0);
        self.skin.image(ui, "slider", pos2(track.center().x - 15.0, y));
        text(ui, o + vec2(23.0, 382.0), Align2::LEFT_CENTER, &format!("Current DPI   {}", self.profile().dpi[sel].dpi));
        self.skin.check(ui, o + vec2(140.0, 377.0), &mut self.cfg.dpi_notice, "Show on screen")
            .on_hover_text("Shows the DPI when you change it on the mouse");
    }

    fn lighting(&mut self, ui: &mut Ui, o: Pos2) {
        text(ui, o + vec2(20.0, 37.0), Align2::LEFT_CENTER, "Effect");
        let current = self.profile().effect;
        let combo = self.skin.button(ui, "combo2", o + vec2(20.0, 50.0), EFFECTS[current].name);
        let picked = popup(&combo, 149.0, |ui| (0..EFFECTS.len()).filter(|&i| item(ui, EFFECTS[i].name, i == current)).last());
        if let Some(i) = picked.flatten() {
            self.profile().effect = i;
        }
        let current = self.profile().effect;
        if current == ZONES {
            return self.zones_panel(ui, o);
        }
        let fx = &EFFECTS[current];
        let light = &mut self.cfg.profiles[self.cfg.current].lights[current];

        if fx.colors > 0 {
            text(ui, o + vec2(20.0, 98.0), Align2::LEFT_CENTER, "Color");
            for i in 0..fx.colors {
                let at = o + vec2(20.0 + 30.0 * i as f32, 112.0);
                swatch(ui, at, &mut light.colors[i]);
                if fx.colors > 1 {
                    let mut on = light.enabled[i];
                    let others = (0..fx.colors).any(|k| k != i && light.enabled[k]);
                    // At least one color stays on.
                    if self.skin.check(ui, at + vec2(6.0, 28.0), &mut on, "").clicked() && (on || others) {
                        light.enabled[i] = on;
                    }
                }
            }
        }
        if fx.random {
            self.skin.check(ui, o + vec2(20.0, 176.0), &mut light.random, "Random Color");
        }
        if fx.speed || fx.brightness {
            text(ui, o + vec2(20.0, 211.0), Align2::LEFT_CENTER, if fx.speed { "Speed" } else { "Brightness" });
            let at = o + vec2(20.0, 229.0);
            let (value, max) = if fx.speed { (&mut light.speed, 3) } else { (&mut light.brightness, 9) };
            let mut v = *value as u32;
            self.skin.slider(ui, at, 175.0, &mut v, 1, max, 1);
            *value = v as u8;
        }
        if fx.direction {
            text(ui, o + vec2(20.0, 264.0), Align2::LEFT_CENTER, "Direction");
            for (x, image, reverse) in [(20.0, "lbtn", true), (72.0, "rbtn", false)] {
                let at = o + vec2(x, 276.0);
                let r = ui.interact(Rect::from_min_size(at, vec2(42.0, 28.0)), ui.scope_id().with(image), Sense::click());
                r.widget_info(|| WidgetInfo::labeled(Role::Button, true, image));
                if r.clicked() {
                    light.reverse = reverse;
                }
                let state = if light.reverse == reverse { "ov" } else { "nr" };
                self.skin.image(ui, &format!("{image}_{state}"), at);
            }
        }
    }

    fn mouse_parameters(&mut self, ui: &mut Ui, o: Pos2) {
        let before = self.system.clone();
        let s = &mut self.system;
        text(ui, o + vec2(20.0, 34.0), Align2::LEFT_CENTER, "Mouse Sensitivity");
        let a = self.skin.slider(ui, o + vec2(20.0, 58.0), 185.0, &mut s.sensitivity, 1, 20, 1);
        self.skin.check(ui, o + vec2(20.0, 78.0), &mut s.precision, "Improve pointer precision");
        text(ui, o + vec2(20.0, 133.0), Align2::LEFT_CENTER, "Scrolling Speed");
        let b = self.skin.slider(ui, o + vec2(20.0, 157.0), 185.0, &mut s.scroll, 1, 20, 1);
        text(ui, o + vec2(20.0, 205.0), Align2::LEFT_CENTER, "Double-Click Speed");
        let c = self.skin.slider(ui, o + vec2(20.0, 229.0), 185.0, &mut s.double_click_ms, 200, 900, 10);
        ui.painter().text(o + vec2(20.0, 266.0), Align2::LEFT_CENTER, "Desktop settings: they change right away.", FontId::proportional(10.5), GRAY);

        // Nothing is touched until the user changes something here.
        let released = [&a, &b, &c].iter().any(|r| r.drag_stopped() || r.clicked());
        let old = self.cfg.system.clone().unwrap_or_else(|| before.clone());
        if self.system != old && (released || self.system.precision != old.precision) {
            let s = self.system.clone();
            let mut done = Ok(());
            if (s.sensitivity, s.precision, s.scroll) != (old.sensitivity, old.precision, old.scroll) {
                done = s.apply_pointer();
            }
            if s.double_click_ms != old.double_click_ms {
                done = done.and(s.apply_double_click());
            }
            self.cfg.system = Some(s);
            if let Err(e) = done {
                self.message(e);
            }
        } else if self.cfg.system.is_none() && self.system != before {
            // Dragging: remember where it started.
            self.cfg.system = Some(before);
        }
    }

    fn polling(&mut self, ui: &mut Ui, o: Pos2) {
        text(ui, o + vec2(30.0, 39.0), Align2::LEFT_CENTER, "USB Polling Rate (Hz)");
        let hz = self.profile().polling_hz;
        let combo = self.skin.button(ui, "combo", o + vec2(30.0, 59.0), &format!("{hz}Hz"));
        let picked = popup(&combo, 189.0, |ui| [125, 250, 500, 1000].into_iter().filter(|&v| item(ui, &format!("{v}Hz"), v == hz)).last());
        if let Some(v) = picked.flatten() {
            self.profile().polling_hz = v;
        }
    }

    fn show_dialog(&mut self, ctx: &Context) {
        if self.job.is_some() {
            Modal::new(Id::unique("wait")).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Please wait...");
                })
            });
            return;
        }
        let Some(dialog) = self.dialog.take() else { return };
        match dialog.show(ctx, &self.skin) {
            Outcome::Keep(d) => self.dialog = Some(d),
            Outcome::Close => {}
            Outcome::Action(button, action) => self.set_action(button, action),
            Outcome::Confirmed(Confirm::DeleteProfile) => {
                self.cfg.profiles.remove(self.cfg.current);
                self.cfg.current = self.cfg.current.min(self.cfg.profiles.len() - 1);
            }
            Outcome::Confirmed(Confirm::FindLeds) => {
                self.finder = Some(Finder { led: 0, found: [[0.0; 2]; LEDS], before: None });
                self.light_one(ctx);
            }
            Outcome::Confirmed(Confirm::Restore) => {
                let name = self.profile().name.clone();
                *self.profile() = Profile { name, ..Default::default() };
                self.apply(ctx);
            }
            Outcome::Command { button, id, name, command } => {
                let id = id.unwrap_or_else(|| self.cfg.next_command_id());
                self.cfg.commands.retain(|c| c.id != id);
                self.cfg.commands.push(Launch { id, name, command });
                self.cfg.commands.sort_by_key(|c| c.id);
                self.set_action(button, Action::Run(id));
                if self.dialog.is_none() && !self.dry && !daemon::is_running() {
                    self.message("Buttons that open programs need the background service, which is not running.\n\nRun ./install.sh in the project folder once.");
                }
            }
            Outcome::DeleteCommand(id) => {
                self.cfg.commands.retain(|c| c.id != id);
                for b in self.cfg.profiles.iter_mut().flat_map(|p| &mut p.buttons) {
                    if *b == Action::Run(id) {
                        *b = Action::Disable;
                    }
                }
            }
            Outcome::Named { text, what: Naming::Palette } => {
                let name = text.trim().to_string();
                if !name.is_empty() {
                    let colors = self.profile().lights[ZONES].colors;
                    self.cfg.palettes.retain(|p| p.name != name);
                    self.cfg.palettes.push(Palette { name, colors });
                }
            }
            Outcome::Named { text, what } => {
                let rename = what == Naming::RenameProfile;
                let name = text.trim().to_string();
                let same = rename && name == self.profile().name;
                if name.is_empty() || (!same && self.cfg.profiles.iter().any(|p| p.name == name)) {
                    self.message(if name.is_empty() { "Please input profile name" } else { "There is already a profile with this name." });
                } else if rename {
                    self.profile().name = name;
                } else {
                    self.cfg.profiles.push(Profile { name, ..Default::default() });
                    self.cfg.current = self.cfg.profiles.len() - 1;
                }
            }
            Outcome::Macros(macros) => self.cfg.macros = macros,
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.background_results();

        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, Color32::BLACK);
        // Centred, in case the window manager imposes another size.
        let o = (full.min + ((full.size() - SIZE) / 2.0).max(Vec2::ZERO)).round();
        self.skin.image(ui, "main_nr", o);
        let drag = ui.interact(full, ui.scope_id().with("background"), Sense::drag());
        if drag.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        self.skin.image(ui, "mouse_nr", o + MOUSE);
        if self.finder.is_some() {
            self.finder_ui(ui, o);
            self.show_dialog(&ctx);
            return;
        }
        self.paint_zones(ui, o);

        self.left_panel(ui, o);
        self.right_panel(ui, o);

        if self.skin.button(ui, "button3", o + vec2(795.0, 600.0), "Restore").clicked() {
            self.dialog = Some(Dialog::Confirm(Confirm::Restore));
        }
        if self.skin.button(ui, "button3", o + vec2(895.0, 600.0), "Apply").clicked() {
            self.apply(&ctx);
        }
        text(ui, o + vec2(515.0, 627.0), Align2::CENTER_CENTER, &self.status);
        if self.skin.button(ui, "min", o + vec2(959.0, 12.0), "").clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }
        if self.skin.button(ui, "exit", o + vec2(982.0, 12.0), "").clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }

        self.show_dialog(&ctx);

        if self.cfg != self.saved && !ctx.input(|i| i.pointer.any_down()) {
            self.saved = self.cfg.clone();
            if let Err(e) = self.cfg.save(&self.path) {
                self.message(e);
            }
        }
    }
}

/// A color the user can click and change.
fn swatch(ui: &mut Ui, at: Pos2, color: &mut [u8; 3]) {
    let rect = Rect::from_min_size(at, vec2(24.0, 20.0));
    ui.scope_builder(UiBuilder::new().id_salt((at.x as i32, at.y as i32)).max_rect(rect), |ui| {
        ui.spacing_mut().interact_size = rect.size();
        ui.color_edit_button_srgb(color).on_hover_text("Pick a color");
    });
}

/// Drop-down under a button, in the grey of the original menus.
fn popup<R>(button: &Response, width: f32, content: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let frame = Frame::new().fill(Color32::from_rgb(0x46, 0x46, 0x4b)).stroke(Stroke::new(1.0, Color32::from_gray(0x90))).inner_margin(3);
    let shown = Popup::menu(button).width(width - 8.0).frame(frame).show(|ui| {
        ui.set_min_width(width - 8.0);
        ui.spacing_mut().item_spacing.y = 1.0;
        content(ui)
    });
    shown.map(|r| r.inner)
}

fn item(ui: &mut Ui, label: &str, selected: bool) -> bool {
    let size = vec2(ui.available_width(), 20.0);
    let clicked = ui.add_sized(size, Button::selectable(selected, label)).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

fn button_menu(ui: &mut Ui, current: Action, cfg: &Config) -> Option<Pick> {
    let (macros, commands) = (&cfg.macros, &cfg.commands);
    let mut pick = None;
    let mut entry = |ui: &mut Ui, label: &str, a: Action| {
        if item(ui, label, a == current) {
            pick = Some(Pick::Set(a));
        }
    };
    for a in [Action::Left, Action::Right, Action::Middle, Action::Forward, Action::Back, Action::TripleFire] {
        entry(ui, &a.label(macros, commands), a);
    }
    entry(ui, "Disable", Action::Disable);
    ui.menu_button("DPI", |ui| {
        for a in [Action::DpiUp, Action::DpiDown, Action::DpiLoop] {
            entry(ui, &a.label(macros, commands), a);
        }
    });
    ui.menu_button("DPI Lock", |ui| {
        for n in 1..=10 {
            entry(ui, &dpi_lock_value(n).to_string(), Action::DpiLock(n));
        }
    });
    ui.menu_button("Multimedia", |ui| {
        for (name, code) in MEDIA {
            entry(ui, name, Action::Media(*code));
        }
    });
    ui.menu_button("Macro", |ui| {
        if macros.is_empty() {
            ui.label("There are currently no available macros.");
        }
        for m in macros {
            entry(ui, &m.name, Action::Macro(m.id));
        }
    });
    let mut command = None;
    ui.menu_button("Open program", |ui| {
        for c in commands {
            entry(ui, &c.name, Action::Run(c.id));
        }
        if !commands.is_empty() {
            ui.separator();
        }
        if let Action::Run(id) = current
            && item(ui, "Edit...", false)
        {
            command = Some(Pick::Command(Some(id)));
        }
        if item(ui, "New...", false) {
            command = Some(Pick::Command(None));
        }
    });
    if command.is_some() {
        pick = command;
    }
    if item(ui, "Fire key", matches!(current, Action::Fire { .. })) {
        pick = Some(Pick::Fire);
    }
    if item(ui, "Key Combination", matches!(current, Action::Combo { .. })) {
        pick = Some(Pick::Combo);
    }
    pick
}
