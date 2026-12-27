//! Renders the real window off screen. Run with GXT165_SHOTS=dir to keep the images.
use crate::{app::*, dialogs::*, model::*, system::SystemParams};
use eframe::egui::*;
use egui_kittest::Harness;

fn harness(name: &str) -> (Harness<'static, App>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("gxt165-ui-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = dir.join("config.json");
    let path = file.clone();
    let h = Harness::builder().with_size(SIZE).wgpu().build_eframe(move |cc| App::new(&cc.egui_ctx, path, SystemParams::default()));
    (h, file)
}

fn click(h: &mut Harness<App>, x: f32, y: f32) {
    h.hover_at(pos2(x, y));
    h.run_steps(2);
    h.drag_at(pos2(x, y));
    h.run_steps(1);
    h.drop_at(pos2(x, y));
    h.run_steps(4);
}

fn key_event(h: &mut Harness<App>, key: Key, pressed: bool) {
    h.event(Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers: Modifiers::NONE });
    h.run_steps(2);
}

fn shot(h: &mut Harness<App>, name: &str) {
    // Also without images: lets popups and dialogs appear.
    h.run_steps(8);
    if let Some(dir) = std::env::var_os("GXT165_SHOTS") {
        h.render().unwrap().save(std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap();
    }
}

#[test]
fn main_window() {
    let (mut h, file) = harness("main");
    h.run_steps(3);
    shot(&mut h, "1-dpi");

    // DPI slider: the bottom is the maximum.
    click(&mut h, 939.0, 408.0);
    assert_eq!(h.state().cfg.profiles[0].dpi[1].dpi, 10_000);
    // Turning off level 1.
    click(&mut h, 771.0, 131.0);
    assert!(!h.state().cfg.profiles[0].dpi[0].on);
    shot(&mut h, "2-dpi-changed");

    // Button 4 menu, then "Triple fire".
    click(&mut h, 164.0, 156.0);
    shot(&mut h, "3-menu");
    click(&mut h, 164.0, 283.0);
    assert_eq!(h.state().cfg.profiles[0].buttons[3], Action::TripleFire);
    // The only left click cannot be given away.
    click(&mut h, 164.0, 62.0);
    click(&mut h, 164.0, 107.0);
    assert!(matches!(h.state().dialog, Some(Dialog::Message(_))));
    assert_eq!(h.state().cfg.profiles[0].buttons[0], Action::Left);

    // Every change is saved.
    let (saved, _) = crate::config::Config::load(&file);
    assert_eq!(saved, h.state().cfg);
    std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn sections_and_dialogs() {
    let (mut h, file) = harness("sections");
    for (tab, name) in [(1, "4-lighting"), (2, "6-parameters"), (3, "7-polling")] {
        h.state_mut().tab = Some(tab);
        shot(&mut h, name);
    }
    h.state_mut().tab = Some(1);
    h.state_mut().cfg.profiles[0].effect = 7;
    shot(&mut h, "5-response");
    click(&mut h, 837.0, 157.0);
    shot(&mut h, "5b-effects");
    click(&mut h, 500.0, 620.0);

    h.state_mut().dialog = Some(Dialog::fire(3, Action::Forward));
    shot(&mut h, "8-fire");
    h.state_mut().dialog = Some(Dialog::combo(3, Action::Combo { mods: 1, key1: 6, key2: 0 }));
    shot(&mut h, "9-combo");
    h.state_mut().dialog = Some(Dialog::Message("At least one button must be configured as \"click\"!".into()));
    shot(&mut h, "10-message");

    let events = (0..9).map(|i| MacroEvent { code: 4 + i / 2, down: i % 2 == 0, delay_ms: 20 * i as u32 + 1 }).collect();
    h.state_mut().cfg.macros.push(Macro { id: 1, name: "Test".into(), mode: LoopMode::Times, count: 1, events });
    let editor = MacroEditor::new(&h.state().cfg, crate::text::Layout::Abnt2);
    h.state_mut().dialog = Some(Dialog::Macros(editor));
    shot(&mut h, "11-macros");

    // Text: focus the field, type, Add.
    use egui_kittest::kittest::Queryable;
    click(&mut h, 740.0, 464.0);
    h.event(Event::Text("Olá".into()));
    h.run_steps(2);
    h.get_by_label("Add").click();
    h.run_steps(4);
    shot(&mut h, "11b-text");
    // Shift+O, l, accent, a: 10 events. Removed again to keep the rest simple.
    let Some(Dialog::Macros(editor)) = &mut h.state_mut().dialog else { panic!() };
    assert_eq!(editor.events_mut().len(), 9 + 10);
    editor.events_mut().truncate(9);
    h.run_steps(2);

    // Ctrl+C recorded with the real delays, then OK.
    click(&mut h, 775.0, 157.0);
    h.state_mut().cfg.macros.clear();
    for (key, pressed) in [(Key::ControlLeft, true), (Key::C, true), (Key::C, false), (Key::ControlLeft, false)] {
        key_event(&mut h, key, pressed);
    }
    shot(&mut h, "12-recording");
    click(&mut h, 775.0, 157.0);
    click(&mut h, 727.0, 507.0);
    let events = &h.state().cfg.macros[0].events;
    let got: Vec<_> = events[9..].iter().map(|e| (e.code, e.down)).collect();
    assert_eq!(got, [(0xe0, true), (6, true), (6, false), (0xe0, false)]);
    assert!(events[9..12].iter().all(|e| e.delay_ms > 10));
    let _ = std::fs::remove_dir_all(file.parent().unwrap());
}

#[test]
fn key_combination_capture() {
    let (mut h, file) = harness("combo");
    h.state_mut().dialog = Some(Dialog::combo(4, Action::Back));
    h.run_steps(4);
    click(&mut h, 445.0, 282.0);
    // Space and Enter would press a focused button.
    for (key, pressed) in [(Key::ShiftLeft, true), (Key::Space, true), (Key::Enter, true), (Key::Space, false), (Key::Enter, false), (Key::ShiftLeft, false)] {
        key_event(&mut h, key, pressed);
    }
    let Some(Dialog::Combo { mods, keys, capture, .. }) = &h.state().dialog else { panic!("dialog closed") };
    assert_eq!((*mods, *keys, *capture), (2, [0x2c, 0x28], false));
    let _ = std::fs::remove_dir_all(file.parent().unwrap());
}

fn wait(h: &mut Harness<App>) {
    std::thread::sleep(std::time::Duration::from_millis(150));
    h.run_steps(3);
}

#[test]
fn find_leds_and_paint() {
    let (mut h, file) = harness("zones");
    h.state_mut().dry = true;
    h.state_mut().tab = Some(1);
    h.state_mut().cfg.profiles[0].effect = ZONES;
    shot(&mut h, "13-zones");
    h.state_mut().finder = None;
    click(&mut h, 813.0, 351.0);
    assert!(matches!(h.state().dialog, Some(Dialog::Confirm(Confirm::FindLeds))));
    shot(&mut h, "14-confirm");
    // OK of the dialog.
    use egui_kittest::kittest::Queryable;
    h.get_by_label("OK").click();
    h.run_steps(3);
    wait(&mut h);
    let places = [(405.0, 285.0), (420.0, 370.0), (450.0, 470.0), (503.0, 460.0), (560.0, 470.0), (575.0, 370.0), (585.0, 285.0)];
    for (i, (x, y)) in places.into_iter().enumerate() {
        assert_eq!(h.state().finder.as_ref().unwrap().led, i);
        if i == 3 {
            shot(&mut h, "15-finder");
        }
        click(&mut h, x, y);
        wait(&mut h);
    }
    assert!(h.state().finder.is_none());
    assert_eq!(h.state().cfg.zones.unwrap()[1], [55.0, 270.0]);

    // Gradient button: top red, bottom blue, the same height the same color.
    click(&mut h, 925.0, 269.0);
    let c = h.state().cfg.profiles[0].lights[ZONES].colors;
    assert_eq!((c[0], c[2], c[6]), ([255, 0, 0], [0, 0, 255], [255, 0, 0]));
    assert_eq!(c[1], c[5]);
    shot(&mut h, "16-painted");
    let _ = std::fs::remove_dir_all(file.parent().unwrap());
}

#[test]
fn commands_palettes_and_dpi_colors() {
    use egui_kittest::kittest::Queryable;
    let (mut h, file) = harness("extras");
    h.state_mut().dry = true;
    h.run_steps(3);

    // LED color of level 2: the popup lists the 7 colors, the first is red.
    click(&mut h, 849.0, 184.0);
    shot(&mut h, "17-dpi-color");
    h.get_by_label("Blue").click();
    h.run_steps(4);
    assert_eq!(h.state().cfg.profiles[0].dpi_led[1], 3);
    click(&mut h, 889.0, 449.0);
    assert!(!h.state().cfg.dpi_notice);

    let editor = CommandEditor {
        button: 3,
        id: None,
        name: "Files".into(),
        command: "gtk-launch 'x.desktop'".into(),
        apps: vec![("Files".into(), "gtk-launch 'x.desktop'".into())],
        filter: String::new(),
        error: String::new(),
    };
    h.state_mut().dialog = Some(Dialog::Command(editor));
    shot(&mut h, "18-command");
    h.get_by_label("OK").click();
    h.run_steps(4);
    assert_eq!(h.state().cfg.profiles[0].buttons[3], Action::Run(1));
    assert_eq!(h.state().cfg.commands[0].name, "Files");
    shot(&mut h, "19-command-set");

    // The applied profile is what the background service uses.
    click(&mut h, 940.0, 614.0);
    std::thread::sleep(std::time::Duration::from_millis(300));
    h.run_steps(3);
    let cfg = &h.state().cfg;
    assert_eq!(cfg.applied.as_ref(), Some(&cfg.profiles[0]));

    // Save the seven colors as a palette.
    h.state_mut().tab = Some(1);
    h.state_mut().cfg.profiles[0].effect = ZONES;
    h.run_steps(3);
    click(&mut h, 944.0, 283.0 + 30.0);
    assert!(matches!(h.state().dialog, Some(Dialog::Name { what: Naming::Palette, .. })));
    h.get_by_label("OK").click();
    h.run_steps(4);
    assert_eq!(h.state().cfg.palettes[0].colors, h.state().cfg.profiles[0].lights[ZONES].colors);
    click(&mut h, 837.0, 313.0);
    shot(&mut h, "20-palettes");
    let _ = std::fs::remove_dir_all(file.parent().unwrap());
}
