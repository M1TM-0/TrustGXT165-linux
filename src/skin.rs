//! The original artwork, plus the few custom-drawn controls built on it.
use eframe::egui::*;
use std::collections::HashMap;

macro_rules! images {
    ($($name:literal)*) => { &[$(($name, include_bytes!(concat!("../assets/", $name, ".png")))),*] };
}

const IMAGES: &[(&str, &[u8])] = images![
    "add_dn" "add_nr" "add_ov" "btn_dn" "btn_nr" "btn_ov" "button2_dn" "button2_nr"
    "button2_ov" "button3_dn" "button3_nr" "button3_ov" "check_dn" "check_nr" "check_ov"
    "combo2_dn" "combo2_nr" "combo2_ov" "combo_dn" "combo_nr" "combo_ov" "del_dn" "del_nr"
    "del_ov" "dot_dn" "dot_nr" "dot_ov" "dpigrid_dn" "dpigrid_nr" "exit_nr" "exit_ov"
    "header_nr" "header_ov2" "header_ov" "lbtn_nr" "lbtn_ov" "macro_nr" "main_nr" "min_nr"
    "min_ov" "mouse_nr" "msg_nr" "number1" "number2" "number3" "number4" "number5" "number6"
    "number7" "number8" "radio_dn" "radio_nr" "radio_ov" "rbtn_nr" "rbtn_ov" "recbtn_dn"
    "recbtn_nr" "recbtn_ov" "slider2" "slider"
];

pub const RED: Color32 = Color32::from_rgb(0xe2, 0x1c, 0x16);
pub const GRAY: Color32 = Color32::from_rgb(0xb0, 0xb0, 0xb0);

pub struct Skin(HashMap<&'static str, TextureHandle>);

pub fn decode(bytes: &[u8]) -> ColorImage {
    let img = image::load_from_memory(bytes).expect("embedded image").to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    ColorImage::from_rgba_unmultiplied(size, &img)
}

impl Skin {
    pub fn load(ctx: &Context) -> Self {
        let mut fonts = FontDefinitions::default();
        fonts.font_data.insert("skin".into(), FontData::from_static(include_bytes!("../assets/appfont.ttf")).into());
        fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "skin".into());
        ctx.set_fonts(fonts);
        ctx.set_theme(Theme::Dark);
        ctx.all_styles_mut(|s| {
            for (style, size) in [(TextStyle::Body, 12.5), (TextStyle::Button, 12.5), (TextStyle::Small, 11.0), (TextStyle::Heading, 15.0)] {
                s.text_styles.insert(style, FontId::proportional(size));
            }
            let v = &mut s.visuals;
            v.override_text_color = Some(Color32::from_gray(0xee));
            v.selection.bg_fill = RED;
            v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
            v.window_fill = Color32::from_gray(0x20);
            v.panel_fill = Color32::BLACK;
            v.window_stroke = Stroke::new(1.0, Color32::from_gray(0x70));
            v.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_gray(0x70));
            s.spacing.button_padding = vec2(10.0, 4.0);
            s.spacing.item_spacing = vec2(8.0, 7.0);
        });
        Skin(IMAGES.iter().map(|(n, b)| (*n, ctx.load_texture(*n, decode(b), TextureOptions::LINEAR))).collect())
    }

    /// Paints an image at its natural size.
    pub fn image(&self, ui: &Ui, name: &str, at: Pos2) -> Rect {
        let t = &self.0[name];
        let rect = Rect::from_min_size(at, t.resolution_vec2());
        ui.painter().image(t.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        rect
    }

    /// A button with `_nr` (normal), `_ov` (hover) and `_dn` (pressed) images.
    pub fn button(&self, ui: &Ui, name: &str, at: Pos2, label: &str) -> Response {
        let rect = Rect::from_min_size(at, self.0[&*format!("{name}_nr")].resolution_vec2());
        let r = ui.interact(rect, ui.scope_id().with((name, at.x as i32, at.y as i32)), Sense::click());
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, if label.is_empty() { name } else { label }));
        let state = match () {
            _ if r.is_pointer_button_down_on() => "dn",
            _ if r.hovered() || r.has_focus() => "ov",
            _ => "nr",
        };
        let image = format!("{name}_{state}");
        self.image(ui, if self.0.contains_key(&*image) { &image } else { self.fallback(name) }, at);
        // The arrow of a combo is part of the image; keep the text clear of it.
        let area = if name.starts_with("combo") { rect.with_max_x(rect.right() - 22.0) } else { rect };
        let font = FontId::proportional(if label.chars().count() > 24 { 10.0 } else { 11.5 });
        ui.painter().with_clip_rect(area).text(area.center(), Align2::CENTER_CENTER, label, font, Color32::WHITE);
        r
    }

    fn fallback(&self, name: &str) -> &'static str {
        self.0.keys().find(|k| k.strip_suffix("_nr") == Some(name)).unwrap()
    }

    pub fn check(&self, ui: &Ui, at: Pos2, on: &mut bool, label: &str) -> Response {
        let width = 18.0 + label.len() as f32 * 7.0;
        let rect = Rect::from_min_size(at - vec2(4.0, 5.0), vec2(width, 21.0));
        let mut r = ui.interact(rect, ui.scope_id().with(("check", at.x as i32, at.y as i32)), Sense::click());
        if r.clicked() {
            *on = !*on;
            r.mark_changed();
        }
        self.image(ui, if *on { "check_dn" } else if r.hovered() { "check_ov" } else { "check_nr" }, at);
        text(ui, at + vec2(16.0, 5.5), Align2::LEFT_CENTER, label);
        r
    }

    /// Horizontal slider with its value on the right.
    #[allow(clippy::too_many_arguments)]
    pub fn slider(&self, ui: &Ui, at: Pos2, width: f32, value: &mut u32, min: u32, max: u32, step: u32) -> Response {
        let rect = Rect::from_min_size(at - vec2(0.0, 10.0), vec2(width, 20.0));
        let mut r = ui.interact(rect, ui.scope_id().with(("slider", at.x as i32, at.y as i32)), Sense::click_and_drag());
        let steps = (max - min) as f32 / step as f32;
        if let Some(p) = r.interact_pointer_pos().filter(|_| r.is_pointer_button_down_on() || r.clicked()) {
            let t = ((p.x - at.x - 9.0) / (width - 18.0)).clamp(0.0, 1.0);
            let new = min + (t * steps).round() as u32 * step;
            if new != *value {
                *value = new;
                r.mark_changed();
            }
        }
        ui.painter().rect_filled(Rect::from_min_size(at - vec2(0.0, 2.0), vec2(width, 4.0)), 1.0, Color32::from_gray(0x5a));
        let t = (value.saturating_sub(min)) as f32 / (max - min) as f32;
        self.image(ui, "slider2", at + vec2(t.min(1.0) * (width - 18.0), -9.0));
        text(ui, at + vec2(width + 10.0, 0.0), Align2::LEFT_CENTER, &value.to_string());
        r
    }
}

pub fn text(ui: &Ui, at: Pos2, align: Align2, s: &str) {
    ui.painter().text(at, align, s, FontId::proportional(11.5), Color32::WHITE);
}
