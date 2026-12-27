mod app;
mod apps;
mod config;
mod daemon;
mod device;
mod dialogs;
mod keys;
mod model;
mod protocol;
mod skin;
mod system;
mod text;
#[cfg(test)]
mod ui_tests;

use eframe::egui;

fn main() -> eframe::Result {
    match std::env::args().nth(1).as_deref() {
        None => {}
        // For autostart: puts "Mouse Parameter" back after logging in.
        Some("--apply-system") => {
            if let Some(s) = config::Config::load(&config::path()).0.system
                && let Err(e) = s.apply_pointer()
            {
                eprintln!("{e}");
                std::process::exit(1);
            }
            return Ok(());
        }
        Some(arg @ ("--daemon" | "--listen")) => {
            if let Err(e) = daemon::run(arg == "--listen") {
                eprintln!("{e}");
                std::process::exit(1);
            }
            return Ok(());
        }
        Some(_) => {
            println!("Usage: gxt165 [--apply-system | --daemon | --listen]\n\n--daemon        background service: DPI notice and buttons that open programs\n--listen        prints what the mouse sends\n--apply-system  puts the pointer settings back\n\nGXT165_DRY_RUN=1 prints the packets instead of sending them.");
            return Ok(());
        }
    }
    let icon = skin::decode(include_bytes!("../packaging/gxt165.png"));
    let icon = egui::IconData {
        width: icon.resolution()[0] as u32,
        height: icon.resolution()[1] as u32,
        rgba: icon.pixels().iter().flat_map(|p| p.to_srgba_unmultiplied()).collect(),
    };
    let viewport = egui::ViewportBuilder::default()
        .with_app_id("gxt165")
        .with_title("Trust GXT 165")
        .with_icon(icon)
        .with_inner_size(app::SIZE)
        .with_min_inner_size(app::SIZE)
        .with_max_inner_size(app::SIZE)
        .with_resizable(false)
        .with_decorations(false);
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        "gxt165",
        options,
        Box::new(|cc| {
            let mut app = app::App::new(&cc.egui_ctx, config::path(), system::SystemParams::current());
            if system::keyboard_layout().is_some_and(|l| l != "br") {
                app.layout = text::Layout::Us;
            }
            Ok(Box::new(app))
        }),
    )
}
