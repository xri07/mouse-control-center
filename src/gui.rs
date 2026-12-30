use crate::openrazer::{Battery, Command, Mouse, Update};
use eframe::egui;
use std::{
    collections::HashMap,
    sync::mpsc::{Receiver, Sender},
};

const POLL_RATES: [u16; 3] = [125, 500, 1000];
/// Sotto questo valore il driver OpenRazer alza da solo il DPI.
const MIN_DPI: u16 = 100;

pub struct ControlCenter {
    commands: Sender<Command>,
    updates: Receiver<Update>,
    /// `None` finché non arriva la prima risposta.
    mice: Option<Result<Vec<Mouse>, String>>,
    command_error: Option<String>,
    /// Testo DPI in corso di scrittura, per seriale.
    dpi_drafts: HashMap<String, String>,
}

impl ControlCenter {
    pub fn new(commands: Sender<Command>, updates: Receiver<Update>) -> Self {
        Self {
            commands,
            updates,
            mice: None,
            command_error: None,
            dpi_drafts: HashMap::new(),
        }
    }

    fn receive(&mut self) {
        for update in self.updates.try_iter() {
            self.mice = Some(update.mice);
            if update.command_error.is_some() {
                self.command_error = update.command_error;
            }
        }
    }

    fn show(&mut self, ui: &mut egui::Ui) {
        let mut command = None;
        match &self.mice {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Cerco il mouse…");
                });
            }
            Some(Err(error)) => {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            Some(Ok(mice)) if mice.is_empty() => {
                ui.label("Nessun mouse trovato. Collega il mouse o il suo ricevitore USB.");
            }
            Some(Ok(mice)) => {
                for mouse in mice {
                    let draft = self.dpi_drafts.entry(mouse.serial.clone()).or_default();
                    let sent = ui.push_id(&mouse.serial, |ui| show_mouse(ui, mouse, draft));
                    command = command.or(sent.inner);
                    ui.separator();
                }
            }
        }
        if let Some(command) = command {
            self.command_error =
                self.commands.send(command).err().map(|_| {
                    "Il collegamento con il demone si è interrotto: riavvia l'app.".into()
                });
        }
        if let Some(error) = &self.command_error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
    }
}

impl eframe::App for ControlCenter {
    fn logic(&mut self, _ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.receive();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| self.show(ui));
        });
    }
}

fn show_mouse(ui: &mut egui::Ui, mouse: &Mouse, draft: &mut String) -> Option<Command> {
    let mut command = None;
    ui.heading(&mouse.name);
    match mouse.battery {
        Battery::Unsupported => {}
        Battery::Unknown => {
            ui.label("Batteria: lettura in corso…");
        }
        Battery::LastKnown(charge) => {
            ui.label(format!("Batteria: {charge:.0}% (ultimo valore noto)"));
        }
        Battery::Charge(charge) => {
            let charging = if mouse.charging { " (in carica)" } else { "" };
            ui.label(format!("Batteria: {charge:.0}%{charging}"));
        }
    }
    if !mouse.online {
        ui.label(
            "Mouse spento o in standby. Accendilo o muovilo: i dati tornano in pochi secondi.",
        );
        return None;
    }

    if let Some(dpi) = mouse.dpi {
        ui.add_space(8.0);
        ui.label(format!("DPI attuali: {dpi}"));
        ui.horizontal(|ui| {
            let label = ui.label("Nuovi DPI:");
            let field = ui
                .add(
                    egui::TextEdit::singleline(draft)
                        .hint_text("es. 800")
                        .desired_width(80.0),
                )
                .labelled_by(label.id);
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let value = parse_dpi(draft, mouse.max_dpi);
            let apply = ui.add_enabled(value.is_some(), egui::Button::new("Applica"));
            // Si invia solo a scrittura finita, mai a ogni tasto.
            if let Some(dpi) = value
                && (enter || apply.clicked())
            {
                command = Some(Command::SetDpi {
                    serial: mouse.serial.clone(),
                    dpi,
                });
                draft.clear();
            }
        });
        if !draft.is_empty() && parse_dpi(draft, mouse.max_dpi).is_none() {
            ui.weak(format!("Un numero da {MIN_DPI} a {}.", mouse.max_dpi));
        }
    }

    if let Some(poll_rate) = mouse.poll_rate {
        ui.add_space(8.0);
        ui.label("Polling rate:");
        ui.horizontal(|ui| {
            for hz in POLL_RATES {
                let selected = poll_rate == i32::from(hz);
                // Si invia anche se già selezionato: il mouse può essere su un altro valore.
                if ui.selectable_label(selected, format!("{hz} Hz")).clicked() {
                    command = Some(Command::SetPollRate {
                        serial: mouse.serial.clone(),
                        hz,
                    });
                }
            }
        });
        ui.weak("È il valore noto al demone. Se il mouse ne usa un altro, clicca quello che vuoi.");
    }
    command
}

fn parse_dpi(text: &str, max: i32) -> Option<u16> {
    let dpi = text.trim().parse().ok()?;
    (dpi >= MIN_DPI && i32::from(dpi) <= max).then_some(dpi)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::openrazer;
    use egui_kittest::{Harness, kittest::Queryable};
    use std::{
        process::Command as Process,
        sync::mpsc,
        time::{Duration, Instant},
    };

    fn harness(app: ControlCenter) -> Harness<'static, ControlCenter> {
        Harness::new_ui_state(
            |ui, app: &mut ControlCenter| {
                app.receive();
                app.show(ui);
            },
            app,
        )
    }

    fn fake(
        mice: Result<Vec<Mouse>, String>,
    ) -> (Harness<'static, ControlCenter>, Receiver<Command>) {
        let (command_tx, command_rx) = mpsc::channel();
        let (update_tx, update_rx) = mpsc::channel();
        let command_error = None;
        update_tx
            .send(Update {
                mice,
                command_error,
            })
            .unwrap();
        let mut harness = harness(ControlCenter::new(command_tx, update_rx));
        harness.run();
        (harness, command_rx)
    }

    fn mouse() -> Mouse {
        Mouse {
            serial: "S".into(),
            name: "Topo".into(),
            online: true,
            battery: Battery::Charge(69.4),
            charging: false,
            dpi: Some(3200),
            max_dpi: 30000,
            poll_rate: Some(500),
        }
    }

    fn type_dpi(harness: &mut Harness<'_, ControlCenter>, text: &str) {
        harness.get_by_label("Nuovi DPI:").focus();
        harness.run();
        for digit in text.chars() {
            harness
                .get_by_label("Nuovi DPI:")
                .type_text(&digit.to_string());
            harness.run();
        }
    }

    #[test]
    fn dpi_is_sent_only_on_enter() {
        let (mut harness, commands) = fake(Ok(vec![mouse()]));
        type_dpi(&mut harness, "800");
        assert!(commands.try_recv().is_err(), "inviato un valore parziale");
        harness.key_press(egui::Key::Enter);
        harness.run();
        let sent: Vec<_> = commands.try_iter().collect();
        let serial = "S".to_owned();
        assert_eq!(sent, [Command::SetDpi { serial, dpi: 800 }]);
    }

    #[test]
    fn dpi_out_of_range_is_never_sent() {
        let (mut harness, commands) = fake(Ok(vec![mouse()]));
        type_dpi(&mut harness, "8");
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert!(commands.try_recv().is_err());
        harness.get_by_label("Un numero da 100 a 30000.");
    }

    #[test]
    fn selected_poll_rate_can_be_sent_again() {
        let (mut harness, commands) = fake(Ok(vec![mouse()]));
        harness.get_by_label("500 Hz").click();
        harness.run();
        let serial = "S".to_owned();
        assert_eq!(
            commands.try_recv(),
            Ok(Command::SetPollRate { serial, hz: 500 })
        );
    }

    #[test]
    fn offline_mouse_hides_values_and_controls() {
        let mut offline = mouse();
        offline.online = false;
        offline.dpi = Some(0);
        offline.battery = Battery::LastKnown(69.4);
        let (harness, _commands) = fake(Ok(vec![offline]));
        harness.get_by_label_contains("Mouse spento o in standby");
        harness.get_by_label("Batteria: 69% (ultimo valore noto)");
        assert!(harness.query_by_label("500 Hz").is_none());
    }

    #[test]
    fn missing_mouse_or_daemon_is_explained() {
        let (harness, _commands) = fake(Ok(vec![]));
        harness.get_by_label_contains("Nessun mouse trovato");
        let (harness, _commands) = fake(Err("Il demone non risponde".into()));
        harness.get_by_label_contains("Il demone non risponde");
    }

    fn busctl(serial: &str, args: &[&str]) -> String {
        let output = Process::new("busctl")
            .args(["--user", "call", "org.razer"])
            .arg(format!("/org/razer/device/{serial}"))
            .args(args)
            .output()
            .unwrap();
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    struct Restore {
        serial: String,
        dpi: String,
        poll_rate: String,
    }

    impl Drop for Restore {
        fn drop(&mut self) {
            let dpi = ["razer.device.dpi", "setDPI", "qq", &self.dpi, &self.dpi];
            busctl(&self.serial, &dpi);
            let poll_rate = ["razer.device.misc", "setPollRate", "q", &self.poll_rate];
            busctl(&self.serial, &poll_rate);
        }
    }

    fn wait_for(harness: &mut Harness<'_, ControlCenter>, ready: impl Fn(&Mouse) -> bool) -> Mouse {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(15) {
            harness.step();
            if let Some(Ok(mice)) = &harness.state().mice
                && let Some(mouse) = mice.first()
                && ready(mouse)
            {
                return mouse.clone();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("nessuna risposta: {:?}", harness.state().mice);
    }

    /// Cambia davvero i valori del primo mouse e poi li ripristina.
    #[test]
    #[ignore = "richiede il demone OpenRazer e un mouse collegato"]
    fn changes_reach_the_daemon() {
        let (commands, updates) = openrazer::spawn(|| {});
        let mut harness = harness(ControlCenter::new(commands, updates));
        let before = wait_for(&mut harness, |_| true);
        let _restore = Restore {
            serial: before.serial.clone(),
            dpi: before.dpi.unwrap().to_string(),
            poll_rate: before.poll_rate.unwrap().to_string(),
        };

        type_dpi(&mut harness, "850");
        harness.key_press(egui::Key::Enter);
        wait_for(&mut harness, |mouse| mouse.dpi == Some(850));
        let dpi = busctl(&before.serial, &["razer.device.dpi", "getDPI"]);
        assert_eq!(dpi, "ai 2 850 850");

        for hz in POLL_RATES {
            harness.get_by_label(&format!("{hz} Hz")).click();
            wait_for(&mut harness, |mouse| mouse.poll_rate == Some(hz.into()));
            let rate = busctl(&before.serial, &["razer.device.misc", "getPollRate"]);
            assert_eq!(rate, format!("i {hz}"));
        }
    }
}
