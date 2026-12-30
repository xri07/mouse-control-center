mod gui;
mod openrazer;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_app_id("mouse-control-center")
            .with_inner_size([420.0, 300.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Mouse Control Center",
        options,
        Box::new(|cc| {
            let ctx = cc.egui_ctx.clone();
            let (commands, updates) = openrazer::spawn(move || ctx.request_repaint());
            Ok(Box::new(gui::ControlCenter::new(commands, updates)))
        }),
    )
}
