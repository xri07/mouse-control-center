# Mouse Control Center

[English](README.md)

App Linux leggera per i mouse supportati da [OpenRazer](https://openrazer.github.io).
Mostra nome e batteria del mouse, e permette di leggere e cambiare DPI e polling rate (125, 500, 1000 Hz).

Provata solo con Razer Viper V3 HyperSpeed (1532:00B8), OpenRazer 3.12.4, CachyOS e Hyprland (Wayland).
Altri mouse OpenRazer dovrebbero comparire, ma non sono stati provati.

Progetto indipendente, non affiliato a Razer Inc. né approvato da essa.

## Installazione

1. Installa OpenRazer seguendo la [guida ufficiale](https://openrazer.github.io/#download). Su Arch e derivate:

   ```sh
   sudo pacman -S openrazer-daemon
   ```

   Servono anche gli header del tuo kernel, il tuo utente nel gruppo indicato dalla guida
   (`plugdev`; nel pacchetto Arch 3.12.4 i file del driver appartengono a `openrazer`) e un riavvio.

2. Installa [Rust](https://www.rust-lang.org/tools/install), poi:

   ```sh
   git clone https://github.com/xri07/mouse-control-center.git
   cd mouse-control-center
   ./install.sh
   ```

   Installa app, voce di menu e icona in `~/.local`. `~/.local/bin` deve essere nel `PATH`
   (in fish: `fish_add_path ~/.local/bin`).

   Per disinstallare:

   ```sh
   rm ~/.local/bin/mouse-control-center \
      ~/.local/share/applications/mouse-control-center.desktop \
      ~/.local/share/icons/hicolor/scalable/apps/mouse-control-center.svg
   ```

## Uso

Apri **Mouse Control Center** dal launcher, oppure esegui `mouse-control-center`.

- **DPI**: scrivi il valore e premi Invio o "Applica". Finché scrivi, al mouse non arriva nulla.
- **Polling rate**: clicca il valore che vuoi.
- I dati si aggiornano ogni 10 secondi e dopo ogni modifica, oppure ogni 2 secondi se il mouse è spento o appena riacceso.

## Problemi noti

- **Il polling rate mostrato può essere sbagliato all'avvio.** Il demone riporta l'ultimo valore che
  ricorda, senza rileggerlo dal mouse. Clicca il valore che vuoi, anche se è già selezionato, per riallinearli.
- **Una batteria nuova impiega circa un minuto a mostrare 100%.** Appena riacceso, il mouse provato riporta
  per poco un 100% falso: l'app mostra l'ultimo valore noto finché la lettura non è attendibile.
- **Con il mouse spento e l'app aperta**, il driver OpenRazer scrive dei timeout nel log del kernel.
- **"Il demone OpenRazer non risponde"**: avvialo con `systemctl --user start openrazer-daemon`.
- Il DPI impostato vale per entrambi gli assi e non cambia i livelli del pulsante DPI del mouse.

## Sviluppo

- `src/openrazer.rs`: thread D-Bus, indipendente dalla GUI
- `src/gui.rs`: interfaccia e relativi test

```sh
cargo clippy --all-targets -- -D warnings
cargo test
# Cambia davvero DPI e polling rate del mouse, poi rimette i valori riportati dal demone:
cargo test -- --ignored
```

## Licenza

[GPL-3.0-or-later](LICENSE)
