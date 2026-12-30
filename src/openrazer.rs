//! Accesso ai mouse tramite il demone OpenRazer (D-Bus). Non dipende dalla GUI.

use std::{
    collections::HashMap,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};
use zbus::{Connection, connection, proxy};

/// Ogni lettura interroga il mouse via radio: non scendere troppo.
const REFRESH: Duration = Duration::from_secs(10);
/// Intervallo a mouse spento o appena riacceso. Il driver scrive due righe nel log del
/// kernel per ogni lettura a mouse spento: non scendere troppo nemmeno qui.
const REFRESH_WAKING: Duration = Duration::from_secs(2);
const CALL_TIMEOUT: Duration = Duration::from_secs(10);
/// Appena riacceso il mouse riporta 100% per un tempo variabile (visti da 2 a oltre 10
/// secondi). Entro questo limite un 100% è sospetto; dopo è vero, es. batteria nuova.
const FULL_DOUBT: Duration = Duration::from_secs(60);

#[proxy(
    interface = "razer.devices",
    default_service = "org.razer",
    default_path = "/org/razer"
)]
trait Devices {
    #[zbus(name = "getDevices")]
    fn get_devices(&self) -> zbus::Result<Vec<String>>;
}

#[proxy(interface = "razer.device.misc", default_service = "org.razer")]
trait Misc {
    #[zbus(name = "getDeviceType")]
    fn get_device_type(&self) -> zbus::Result<String>;
    #[zbus(name = "getDeviceName")]
    fn get_device_name(&self) -> zbus::Result<String>;
    #[zbus(name = "getPollRate")]
    fn get_poll_rate(&self) -> zbus::Result<i32>;
    #[zbus(name = "setPollRate")]
    fn set_poll_rate(&self, hz: u16) -> zbus::Result<()>;
}

#[proxy(interface = "razer.device.dpi", default_service = "org.razer")]
trait Dpi {
    #[zbus(name = "getDPI")]
    fn get_dpi(&self) -> zbus::Result<Vec<i32>>;
    #[zbus(name = "setDPI")]
    fn set_dpi(&self, x: u16, y: u16) -> zbus::Result<()>;
    #[zbus(name = "maxDPI")]
    fn max_dpi(&self) -> zbus::Result<i32>;
}

#[proxy(interface = "razer.device.power", default_service = "org.razer")]
trait Power {
    #[zbus(name = "getBattery")]
    fn get_battery(&self) -> zbus::Result<f64>;
    #[zbus(name = "isCharging")]
    fn is_charging(&self) -> zbus::Result<bool>;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Battery {
    /// Il mouse non riporta la carica.
    Unsupported,
    /// Nessuna lettura attendibile finora.
    Unknown,
    /// La lettura attuale non è attendibile: questa è l'ultima buona.
    LastKnown(f64),
    Charge(f64),
}

/// I campi `None` sono funzioni che il mouse non ha.
#[derive(Clone, Debug)]
pub struct Mouse {
    pub serial: String,
    pub name: String,
    /// `false` se il ricevitore c'è ma il mouse è spento o in standby.
    pub online: bool,
    pub battery: Battery,
    pub charging: bool,
    pub dpi: Option<i32>,
    pub max_dpi: i32,
    /// Valore memorizzato dal demone, che non lo rilegge dal mouse.
    pub poll_rate: Option<i32>,
}

#[derive(Debug, PartialEq)]
pub enum Command {
    SetDpi { serial: String, dpi: u16 },
    SetPollRate { serial: String, hz: u16 },
}

pub struct Update {
    pub mice: Result<Vec<Mouse>, String>,
    /// Errore dell'ultimo comando, se è fallito.
    pub command_error: Option<String>,
}

/// Avvia il thread D-Bus. `notify` viene chiamata dopo ogni aggiornamento.
/// Il thread termina quando il chiamante lascia cadere i canali.
pub fn spawn(notify: impl Fn() + Send + 'static) -> (Sender<Command>, Receiver<Update>) {
    let (command_tx, command_rx) = mpsc::channel();
    let (update_tx, update_rx) = mpsc::channel();
    thread::spawn(move || {
        let mut connection = None;
        let mut histories = HashMap::new();
        let mut command = None;
        loop {
            let update = zbus::block_on(step(&mut connection, &mut histories, command.take()));
            if update_tx.send(update).is_err() {
                return;
            }
            notify();
            command = match command_rx.recv_timeout(refresh_interval(&histories)) {
                Ok(command) => Some(command),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
        }
    });
    (command_tx, update_rx)
}

/// Esegue l'eventuale comando, poi rilegge tutto dal demone.
async fn step(
    slot: &mut Option<Connection>,
    histories: &mut Histories,
    command: Option<Command>,
) -> Update {
    let connection = match slot.take() {
        Some(connection) => connection,
        None => match connect().await {
            Ok(connection) => connection,
            Err(error) => {
                return Update {
                    mice: Err(format!(
                        "Bus D-Bus di sessione non raggiungibile.\n{}",
                        describe(&error)
                    )),
                    command_error: command.map(|_| "Modifica non inviata.".into()),
                };
            }
        },
    };
    let command_error = match command {
        Some(command) => execute(&connection, command)
            .await
            .err()
            .map(|error| format!("Modifica non riuscita: {}", describe(&error))),
        None => None,
    };
    let mice = read_mice(&connection, histories).await;
    if mice.is_ok() {
        *slot = Some(connection); // Dopo un errore ci si riconnette da capo.
    }
    Update {
        mice,
        command_error,
    }
}

async fn connect() -> zbus::Result<Connection> {
    connection::Builder::session()
        .method_timeout(CALL_TIMEOUT)
        .build()
        .await
}

fn device_path(serial: &str) -> String {
    format!("/org/razer/device/{serial}")
}

async fn execute(connection: &Connection, command: Command) -> zbus::Result<()> {
    match command {
        Command::SetDpi { serial, dpi } => {
            let proxy = DpiProxy::new(connection, device_path(&serial)).await?;
            // I mouse con un solo valore DPI riportano Y = 0 e rifiutano altro.
            let current = proxy.get_dpi().await?;
            if is_offline(&current) {
                return Err(zbus::Error::Failure(
                    "il mouse è spento o in standby.".into(),
                ));
            }
            let single = current.get(1).is_none_or(|y| *y == 0);
            proxy.set_dpi(dpi, if single { 0 } else { dpi }).await
        }
        Command::SetPollRate { serial, hz } => {
            let proxy = MiscProxy::new(connection, device_path(&serial)).await?;
            proxy.set_poll_rate(hz).await
        }
    }
}

async fn read_mice(
    connection: &Connection,
    histories: &mut Histories,
) -> Result<Vec<Mouse>, String> {
    let serials = async { DevicesProxy::new(connection).await?.get_devices().await }
        .await
        .map_err(|error| {
            format!(
                "Il demone OpenRazer non risponde. Controlla che sia installato e avvialo con:\n\
                 systemctl --user start openrazer-daemon\n\n{}",
                describe(&error)
            )
        })?;
    let mut mice = Vec::new();
    for serial in serials {
        match read_mouse(connection, histories, serial).await {
            Ok(mouse) => mice.extend(mouse),
            Err(error) => return Err(format!("Lettura non riuscita: {}", describe(&error))),
        }
    }
    Ok(mice)
}

/// `None` se il dispositivo non è un mouse.
async fn read_mouse(
    connection: &Connection,
    histories: &mut Histories,
    serial: String,
) -> zbus::Result<Option<Mouse>> {
    let path = device_path(&serial);
    let misc = MiscProxy::new(connection, path.as_str()).await?;
    if misc.get_device_type().await? != "mouse" {
        return Ok(None);
    }
    let dpi = DpiProxy::new(connection, path.as_str()).await?;
    let power = PowerProxy::new(connection, path.as_str()).await?;
    let charge = if_supported(power.get_battery().await)?;
    // Il DPI si legge dopo la batteria: se il mouse si spegne in mezzo, risulta spento.
    let current_dpi = if_supported(dpi.get_dpi().await)?;
    let online = !current_dpi.as_deref().is_some_and(is_offline);
    let battery =
        histories
            .entry(serial.clone())
            .or_default()
            .battery(charge, online, Instant::now());
    Ok(Some(Mouse {
        online,
        name: misc.get_device_name().await?,
        battery,
        charging: if_supported(power.is_charging().await)?.unwrap_or(false),
        dpi: current_dpi.and_then(|xy| xy.first().copied()),
        max_dpi: if_supported(dpi.max_dpi().await)?.unwrap_or(0),
        poll_rate: if_supported(misc.get_poll_rate().await)?,
        serial,
    }))
}

/// A mouse spento il driver va in timeout ma risponde con zeri, senza errore.
fn is_offline(dpi: &[i32]) -> bool {
    dpi.first() == Some(&0)
}

type Histories = HashMap<String, History>;

/// Ciò che serve ricordare di un mouse per riconoscere le letture false della batteria.
#[derive(Default)]
struct History {
    last_charge: Option<f64>,
    /// Da quando un 100% è sospetto: ultima lettura da spento, o salto improvviso a 100%.
    doubt_since: Option<Instant>,
}

impl History {
    fn battery(&mut self, charge: Option<f64>, online: bool, now: Instant) -> Battery {
        let Some(charge) = charge else {
            return Battery::Unsupported;
        };
        let full = charge >= 100.0;
        // Spento e riacceso tra due letture: si vede solo il salto.
        let jumped = full && self.last_charge.is_some_and(|last| last < 100.0);
        if !online || (jumped && self.doubt_since.is_none()) {
            self.doubt_since = Some(now);
        }
        let doubtful = full
            && self
                .doubt_since
                .is_some_and(|since| now.duration_since(since) < FULL_DOUBT);
        // 0 è una lettura fallita (vedi `is_offline`), -1 è "sconosciuta" per il demone.
        if !online || charge <= 0.0 || doubtful {
            return self
                .last_charge
                .map_or(Battery::Unknown, Battery::LastKnown);
        }
        self.doubt_since = None;
        self.last_charge = Some(charge);
        Battery::Charge(charge)
    }
}

fn refresh_interval(histories: &Histories) -> Duration {
    let doubtful = |history: &History| {
        history
            .doubt_since
            .is_some_and(|since| since.elapsed() < FULL_DOUBT)
    };
    if histories.values().any(doubtful) {
        REFRESH_WAKING
    } else {
        REFRESH
    }
}

fn if_supported<T>(result: zbus::Result<T>) -> zbus::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(zbus::Error::MethodError(name, ..))
            if name.as_str() == "org.freedesktop.DBus.Error.UnknownMethod" =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

/// Il demone risponde con l'intero traceback Python: conta solo l'ultima riga.
fn describe(error: &zbus::Error) -> String {
    let text = error.to_string();
    text.trim().lines().last().unwrap_or_default().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use Battery::*;

    #[test]
    fn last_charge_is_shown_until_a_reliable_one_arrives() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut history = History::default();
        assert_eq!(history.battery(Some(69.0), true, at(0)), Charge(69.0));
        assert_eq!(history.battery(Some(0.0), false, at(10)), LastKnown(69.0));
        assert_eq!(history.battery(Some(100.0), true, at(12)), LastKnown(69.0));
        assert_eq!(history.battery(Some(100.0), true, at(30)), LastKnown(69.0));
        assert_eq!(history.battery(Some(68.0), true, at(32)), Charge(68.0));

        // Spegnimento non visto, poi un 100% che resta: batteria nuova.
        assert_eq!(history.battery(Some(100.0), true, at(100)), LastKnown(68.0));
        assert_eq!(history.battery(Some(100.0), true, at(160)), Charge(100.0));
        assert_eq!(history.battery(Some(100.0), true, at(170)), Charge(100.0));
    }

    #[test]
    fn battery_without_history() {
        let now = Instant::now();
        let first = |charge, online| History::default().battery(charge, online, now);
        assert_eq!(first(None, true), Unsupported);
        assert_eq!(first(Some(-1.0), true), Unknown);
        assert_eq!(first(Some(0.0), false), Unknown);
        assert_eq!(first(Some(100.0), true), Charge(100.0));
    }

    #[test]
    fn refresh_is_faster_only_while_battery_is_in_doubt() {
        let mut histories = Histories::new();
        assert_eq!(refresh_interval(&histories), REFRESH);
        let history = histories.entry("S".into()).or_default();
        history.battery(Some(0.0), false, Instant::now());
        assert_eq!(refresh_interval(&histories), REFRESH_WAKING);
        let history = histories.entry("S".into()).or_default();
        history.battery(Some(69.0), true, Instant::now());
        assert_eq!(refresh_interval(&histories), REFRESH);
    }
}
