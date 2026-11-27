//! The Send panel's GRBL section: pick a serial port, connect, see where the
//! machine is, jog it, set the origin, frame the job and talk to it directly.

use crate::app::App;
use cutcraft_core::grbl::{self, Dialect, GrblLink, Head, Via};
use cutcraft_core::{cutjob, machines};
use egui::{Color32, DragValue, RichText, Ui};
use std::sync::atomic::Ordering;

const BAUDS: [u32; 7] = [9600, 19200, 38400, 57600, 115200, 230400, 250000];

/// The open link, if it's still alive and the controller has answered.
fn ready(app: &App) -> Option<&GrblLink> {
    app.ps.x.grbl.as_ref().filter(|l| {
        let s = l.state();
        s.answered && !s.closed
    })
}

pub fn section(app: &mut App, ui: &mut Ui) {
    let maker3 = grbl::is_maker3(&app.doc.machine);
    let dialect = if maker3 { Dialect::Maker3 } else { Dialect::Stock };
    // a connection made for another machine plays by that machine's rules
    if !app.sending && app.ps.x.grbl.as_ref().is_some_and(|l| l.dialect != dialect) {
        app.ps.x.grbl = None;
    }
    let model = grbl::cricut_model(&app.doc.machine);
    ui.heading(match model {
        Some(m) => crate::i18n::tf("{} connection", &[&(m.label())]),
        None => crate::i18n::t("GRBL connection").into(),
    });
    if app.ps.x.grbl_scanned != Some(dialect) {
        app.ps.x.grbl_scanned = Some(dialect);
        scan(app, maker3);
    }
    let connected = app.ps.x.grbl.as_ref().is_some_and(|l| !l.state().closed);
    let o = &mut app.prefs.grbl;
    ui.add_enabled_ui(!connected, |ui| {
        ui.horizontal(|ui| {
            ui.radio_value(&mut o.via, Via::Usb, crate::i18n::t("USB"));
            ui.radio_value(&mut o.via, Via::Bluetooth, crate::i18n::t("Bluetooth"))
                .on_hover_text(crate::i18n::t("A machine paired with this computer over Bluetooth (the Cricuts on cutcutgo have it built in)"));
            ui.radio_value(&mut o.via, Via::Wifi, crate::i18n::t("Wi-Fi gateway"))
                .on_hover_text(crate::i18n::t("The machine's USB cable plugged into a CutCraft Wi-Fi gateway (an ESP32-S3 running the firmware in CutCraft's esp32 folder), reached over Wi-Fi"));
        });
    });
    match app.prefs.grbl.via {
        Via::Wifi => {
            ui.add_enabled_ui(!connected, |ui| {
                ui.horizontal(|ui| {
                    ui.label(crate::i18n::t("Address"));
                    ui.add(egui::TextEdit::singleline(&mut app.prefs.grbl.wifi_addr).desired_width(180.0))
                        .on_hover_text(crate::i18n::t("The gateway's name or IP address, e.g. cutgw.local or 192.168.1.50 (port 23 unless you add one)"));
                });
                if !maker3 {
                    ui.small(crate::i18n::t("The serial speed is set on the gateway's own settings page."));
                }
            });
        }
        Via::Bluetooth => {
            ui.add_enabled_ui(!connected, |ui| {
                ui.horizontal(|ui| {
                    ui.label(crate::i18n::t("Machine"));
                    let ports: Vec<grbl::Port> = app.ps.x.grbl_ports.iter().filter(|p| p.bluetooth_out()).cloned().collect();
                    let shown = ports.iter().find(|p| p.name == app.prefs.grbl.bt_port).map(port_label).unwrap_or_else(|| app.prefs.grbl.bt_port.clone());
                    egui::ComboBox::from_id_salt("grbl_bt").selected_text(shown).width(220.0).show_ui(ui, |ui| {
                        for p in &ports {
                            ui.selectable_value(&mut app.prefs.grbl.bt_port, p.name.clone(), port_label(p));
                        }
                        if ports.is_empty() {
                            ui.weak(crate::i18n::t("No paired machines"));
                        }
                    });
                    if ui.button("⟳").on_hover_text(crate::i18n::t("Look for paired machines again")).clicked() {
                        scan(app, maker3);
                    }
                });
                if !app.ps.x.grbl_ports.iter().any(|p| p.bluetooth_out()) {
                    ui.small(crate::i18n::t("Pair the machine first in Windows' Bluetooth settings (no PIN is needed), then ⟳."));
                }
            });
        }
        Via::Usb => {
            ui.add_enabled_ui(!connected, |ui| {
                ui.horizontal(|ui| {
                    ui.label(crate::i18n::t("Port"));
                    let ports: Vec<grbl::Port> = app.ps.x.grbl_ports.iter().filter(|p| p.bluetooth.is_none()).cloned().collect();
                    let shown = ports.iter().find(|p| p.name == app.prefs.grbl.port).map(|p| format!("{} - {}", p.name, p.description)).unwrap_or_else(|| app.prefs.grbl.port.clone());
                    egui::ComboBox::from_id_salt("grbl_port").selected_text(shown).width(220.0).show_ui(ui, |ui| {
                        for p in &ports {
                            ui.selectable_value(&mut app.prefs.grbl.port, p.name.clone(), format!("{} - {}", p.name, p.description));
                        }
                        if ports.is_empty() {
                            ui.weak(crate::i18n::t("No serial ports found"));
                        }
                    });
                    if ui.button("⟳").on_hover_text(crate::i18n::t("Look for serial ports again")).clicked() {
                        scan(app, maker3);
                    }
                });
                ui.horizontal(|ui| {
                    if !maker3 {
                        ui.label(crate::i18n::t("Speed"));
                        egui::ComboBox::from_id_salt("grbl_baud").selected_text(app.prefs.grbl.baud.to_string()).show_ui(ui, |ui| {
                            for b in BAUDS {
                                ui.selectable_value(&mut app.prefs.grbl.baud, b, b.to_string());
                            }
                        });
                    }
                    ui.label(crate::i18n::t("Name"));
                    ui.add(egui::TextEdit::singleline(&mut app.prefs.grbl.port).desired_width(110.0)).on_hover_text(crate::i18n::t("Type a port name if it isn't listed, e.g. COM5 or /dev/ttyACM0"));
                });
            });
        }
    }
    ui.horizontal(|ui| {
        if !connected {
            let can = !target(&app.prefs.grbl).trim().is_empty();
            if ui.add_enabled(can, egui::Button::new(RichText::new(crate::i18n::t("Connect")).strong())).clicked() {
                open_link(app);
            }
        } else if ui.add_enabled(!app.sending, egui::Button::new(crate::i18n::t("Disconnect"))).clicked() {
            app.ps.x.grbl = None;
            // don't connect straight back
            app.ps.x.grbl_auto_off = true;
        }
    });
    let hint = if crate::startup::first_instance() {
        crate::i18n::t("Connect with these settings by itself: 2 s after CutCraft opens, and whenever the machine is switched on later. Not after you click Disconnect, until you connect again.")
    } else {
        crate::i18n::t("Connect with these settings by itself, 2 s after CutCraft opens. Another CutCraft is already running, so this one leaves the machine to it.")
    };
    if ui.checkbox(&mut app.prefs.grbl.auto_connect, crate::i18n::t("Connect automatically")).on_hover_text(hint).changed() {
        let _ = app.prefs.save();
    }

    match app.ps.x.grbl.take() {
        Some(link) => {
            live(app, ui, &link);
            app.ps.x.grbl = Some(link);
        }
        None => {
            ui.small(if maker3 {
                if model == Some(grbl::CricutModel::Explore3) {
                    crate::i18n::t("Hold the machine's Power button (1 s with the newer bootloader, 3 s with the older) and let it home, then ⟳ and Connect. The port only exists once the machine is on.")
                } else {
                    crate::i18n::t("Hold the machine's Power button for 3 s and let it home, then ⟳ and Connect. The port only exists once the machine is on.")
                }
            } else {
                crate::i18n::t("Connect the machine by USB, pick its port and Connect. Most GRBL boards use 115200.")
            });
        }
    }
    if maker3 {
        maker3_settings(app, ui);
    } else {
        settings(app, ui);
    }
}

/// Auto-connect, called every frame: once the window has been up 2 s, and
/// then every 3 s while there's no connection, look for the machine's port
/// and connect when it appears. Only the first CutCraft running does this,
/// and never during a job or after the user disconnected.
pub fn auto_connect(app: &mut App, ctx: &egui::Context) {
    let grbl_machine = !crate::panels::is_brother(app) && crate::panels::protocol(app) == cutcraft_core::gpgl::Protocol::Grbl;
    if !app.prefs.grbl.auto_connect || !grbl_machine || app.sending || app.ps.x.grbl_auto_off || !crate::startup::first_instance() {
        return;
    }
    if app.ps.x.grbl.as_ref().is_some_and(|l| !l.state().closed) {
        app.ps.x.grbl_auto_seen = true;
        return;
    }
    let now = ctx.input(|i| i.time);
    if app.ps.x.grbl_auto_next == 0.0 {
        app.ps.x.grbl_auto_next = now + 2.0;
        // look at the ports once (this also brings older settings up to date)
        let maker3 = grbl::is_maker3(&app.doc.machine);
        scan(app, maker3);
        app.ps.x.grbl_scanned = Some(if maker3 { Dialect::Maker3 } else { Dialect::Stock });
    }
    if now < app.ps.x.grbl_auto_next {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(app.ps.x.grbl_auto_next - now));
        return;
    }
    match app.prefs.grbl.via {
        Via::Wifi => {
            // no port to watch for: try the gateway every 10 s (each try waits up to 5 s in the background)
            app.ps.x.grbl_auto_next = now + 10.0;
            ctx.request_repaint_after(std::time::Duration::from_secs(10));
            open_link(app);
            return;
        }
        Via::Bluetooth => {
            // a paired machine's port is there even when it's off: try it every 15 s
            app.ps.x.grbl_auto_next = now + 15.0;
            ctx.request_repaint_after(std::time::Duration::from_secs(15));
            if app.prefs.grbl.bt_port.trim().is_empty() {
                scan(app, grbl::is_maker3(&app.doc.machine));
            }
            if !app.prefs.grbl.bt_port.trim().is_empty() {
                open_link(app);
            }
            return;
        }
        Via::Usb => {}
    }
    app.ps.x.grbl_auto_next = now + 3.0;
    ctx.request_repaint_after(std::time::Duration::from_secs(3));
    let maker3 = grbl::is_maker3(&app.doc.machine);
    let ports = grbl::list_ports();
    let found = if maker3 {
        ports.iter().find(|p| p.usb == Some(grbl::MAKER3_USB)).map(|p| p.name.clone())
    } else {
        let want = app.prefs.grbl.port.trim();
        ports.iter().find(|p| !want.is_empty() && p.name == want).map(|p| p.name.clone())
    };
    // connect when the port appears; a failed try waits for it to come back
    let appeared = found.is_some() && !app.ps.x.grbl_auto_seen;
    app.ps.x.grbl_auto_seen = found.is_some();
    if let (true, Some(port)) = (appeared, found) {
        app.ps.x.grbl_ports = ports;
        app.ps.x.grbl_scanned = Some(if maker3 { Dialect::Maker3 } else { Dialect::Stock });
        app.prefs.grbl.port = port.clone();
        app.status = crate::i18n::tf("Connecting to the machine on {}…", &[&port]);
        open_link(app);
    }
}

/// Open the serial link with the port and speed in the settings.
fn open_link(app: &mut App) {
    app.ps.x.grbl_auto_off = false;
    let maker3 = grbl::is_maker3(&app.doc.machine);
    let dialect = if maker3 { Dialect::Maker3 } else { Dialect::Stock };
    let baud = if maker3 { 115200 } else { app.prefs.grbl.baud };
    let port = target(&app.prefs.grbl);
    let link = GrblLink::connect(&port, baud, dialect);
    // the tool last used is most likely still the one in use
    link.prefer_tool(app.prefs.cricut_mut(&app.doc.machine).active_holder);
    // the Explore 3 doesn't home at power-on, and ignores Z until it has
    if grbl::cricut_model(&app.doc.machine).is_some_and(|m| !m.homes_at_power_on()) {
        link.home_first();
    }
    // the Cricuts share a USB ID: their X steps ($100) tell them apart
    if grbl::is_maker3(&app.doc.machine) {
        link.send("$$");
    }
    app.ps.x.grbl = Some(link);
    let _ = app.prefs.save();
}

/// Connect with the last settings, from outside the Machine tab: a Cricut's
/// port is looked for again (its COM number can change), any other machine
/// uses the port it was last connected on.
pub fn quick_connect(app: &mut App) {
    if app.sending {
        return;
    }
    if app.prefs.grbl.via == Via::Wifi {
        app.status = crate::i18n::tf("Connecting to the Wi-Fi gateway at {}…", &[&(app.prefs.grbl.wifi_addr.trim())]);
        open_link(app);
        return;
    }
    let maker3 = grbl::is_maker3(&app.doc.machine);
    scan(app, maker3);
    app.ps.x.grbl_scanned = Some(if maker3 { Dialect::Maker3 } else { Dialect::Stock });
    let port = target(&app.prefs.grbl);
    if port.trim().is_empty() {
        app.status = if app.prefs.grbl.via == Via::Bluetooth {
            "No paired machine found: pair it in Windows' Bluetooth settings, or pick it in the Machine tab".into()
        } else {
            "No serial port found: switch the machine on, then try again (or pick the port in the Machine tab)".into()
        };
        return;
    }
    app.status = crate::i18n::tf("Connecting on {}…", &[&port]);
    open_link(app);
}

/// Look for serial ports and pick the likely one.
fn scan(app: &mut App, maker3: bool) {
    app.ps.x.grbl_ports = grbl::list_ports();
    let o = &mut app.prefs.grbl;
    // older settings: the Wi-Fi switch, and a Bluetooth port picked as the USB one
    if o.wifi {
        o.wifi = false;
        o.via = Via::Wifi;
    }
    if let Some(p) = app.ps.x.grbl_ports.iter().find(|p| p.name == o.port && p.bluetooth.is_some()) {
        if p.bluetooth_out() && o.via == Via::Usb {
            o.bt_port = p.name.clone();
            o.via = Via::Bluetooth;
        }
        o.port.clear();
    }
    // Bluetooth: keep the paired machine picked if it's still paired, else the first one
    if !app.ps.x.grbl_ports.iter().any(|p| p.name == o.bt_port && p.bluetooth_out()) {
        o.bt_port = app.ps.x.grbl_ports.iter().find(|p| p.bluetooth_out()).map(|p| p.name.clone()).unwrap_or_default();
    }
    // USB: a Cricut's own port when it's there
    if maker3 {
        if let Some(p) = app.ps.x.grbl_ports.iter_mut().find(|p| p.usb == Some(grbl::MAKER3_USB)) {
            p.description = "Cricut (cutcutgo)".into();
            o.port = p.name.clone();
            return;
        }
    }
    if o.port.is_empty() {
        if let Some(p) = app.ps.x.grbl_ports.iter().find(|p| p.bluetooth.is_none()) {
            o.port = p.name.clone();
        }
    }
}

/// What to open for the chosen connection: a serial port, or the Wi-Fi gateway.
fn target(o: &grbl::GrblOptions) -> String {
    match o.via {
        Via::Usb => o.port.trim().to_string(),
        Via::Bluetooth => o.bt_port.trim().to_string(),
        Via::Wifi if o.wifi_addr.trim().is_empty() => String::new(),
        Via::Wifi => format!("{}{}", grbl::WIFI_PREFIX, o.wifi_addr.trim()),
    }
}

/// A Bluetooth port as the list shows it: the machine's name first.
fn port_label(p: &grbl::Port) -> String {
    match p.description.strip_prefix("Bluetooth: ") {
        Some(name) => format!("{name} ({})", p.name),
        None => format!("{} - {}", p.name, p.description),
    }
}

/// The connected machine: status, buttons, jog, console.
fn live(app: &mut App, ui: &mut Ui, link: &GrblLink) {
    let st = link.state();
    let maker3 = link.dialect == Dialect::Maker3;
    if !st.closed {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
    }
    // ---- where it is and what it's doing
    let colour = match st.status.split(':').next().unwrap_or("") {
        "Idle" => Color32::from_rgb(90, 180, 90),
        "Run" | "Jog" | "Home" => Color32::from_rgb(80, 150, 230),
        "Hold" | "Door" => Color32::from_rgb(230, 170, 50),
        "Alarm" => Color32::from_rgb(230, 80, 80),
        _ => ui.visuals().weak_text_color(),
    };
    ui.horizontal(|ui| {
        let state = st.status.split(':').next().unwrap_or("");
        ui.label(RichText::new(format!("● {}", crate::i18n::tr(state))).color(colour).strong());
        if !st.version.is_empty() {
            ui.weak(&st.version);
        }
        if maker3 {
            ui.weak(match st.tool {
                Some(0) => crate::i18n::t("Tool: pen (T0)"),
                Some(_) if st.steering => crate::i18n::t("Tool: rotary (T1, steering on)"),
                Some(_) => crate::i18n::t("Tool: holder B (T1)"),
                None => crate::i18n::t("Tool: choosing the pen…"),
            });
        }
    });
    if st.answered {
        ui.monospace(format!("X {:>8.3}  Y {:>8.3}  Z {:>7.3}", st.wpos[0], st.wpos[1], st.wpos[2]))
            .on_hover_text(crate::i18n::tf("Work position (from your origin). Machine position: X {} Y {} Z {}", &[&format!("{:.3}", st.mpos[0]), &format!("{:.3}", st.mpos[1]), &format!("{:.3}", st.mpos[2])]));
    }
    if let Some(e) = &st.error {
        ui.colored_label(Color32::LIGHT_RED, e);
    }
    if st.alarm() && !maker3 {
        ui.small(crate::i18n::t("In alarm: Home the machine, or Unlock if it has no limit switches (make sure the position is right first)."));
    }
    if maker3 && !st.answered && !st.closed {
        ui.small(crate::i18n::t("The machine homes itself at power-on and doesn't answer until it's done (up to a minute)."));
    }
    if !st.answered || st.closed {
        return;
    }
    let busy = st.busy || app.sending;
    if maker3 {
        maker3_controls(app, ui, link, &st);
        console(app, ui, link, &st, busy, true);
        return;
    }

    // ---- machine buttons
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(!busy, egui::Button::new(crate::i18n::t("⌂ Home"))).on_hover_text(crate::i18n::t("Run the homing cycle ($H) - needs limit switches")).clicked() {
            link.send("$H");
        }
        if ui.add_enabled(!busy, egui::Button::new(crate::i18n::t("Unlock"))).on_hover_text(crate::i18n::t("Clear the alarm without homing ($X)")).clicked() {
            link.send("$X");
        }
        if ui.button(crate::i18n::t("⏸ Hold")).on_hover_text(crate::i18n::t("Pause the motion (feed hold)")).clicked() {
            link.realtime(grbl::FEED_HOLD);
        }
        if ui.button(crate::i18n::t("▶ Resume")).on_hover_text(crate::i18n::t("Carry on after a hold")).clicked() {
            link.realtime(grbl::RESUME);
        }
        if ui.button(crate::i18n::t("Reset")).on_hover_text(crate::i18n::t("Soft reset: stops at once and clears the controller's queue")).clicked() {
            link.realtime(grbl::SOFT_RESET);
        }
    });

    // ---- jog
    ui.add_enabled_ui(!busy, |ui| {
        ui.horizontal(|ui| {
            ui.label(crate::i18n::t("Jog"));
            for s in [0.1, 1.0, 10.0, 50.0] {
                ui.selectable_value(&mut app.ps.x.grbl_step, s, format!("{s} mm"));
            }
        });
        let step = app.ps.x.grbl_step;
        let feed = app.ps.x.grbl_jog_feed;
        let mut jog = None;
        egui::Grid::new("grbl_jog").spacing([4.0, 4.0]).show(ui, |ui| {
            let b = |ui: &mut Ui, t: &str| ui.add_sized([44.0, 28.0], egui::Button::new(t)).clicked();
            ui.label("");
            if b(ui, "Y+") {
                jog = Some([0.0, step, 0.0]);
            }
            ui.label("");
            ui.label("");
            if b(ui, "Z+") {
                jog = Some([0.0, 0.0, step]);
            }
            ui.end_row();
            if b(ui, "X-") {
                jog = Some([-step, 0.0, 0.0]);
            }
            if ui.add_sized([44.0, 28.0], egui::Button::new("■")).on_hover_text(crate::i18n::t("Stop jogging")).clicked() {
                link.realtime(grbl::JOG_CANCEL);
            }
            if b(ui, "X+") {
                jog = Some([step, 0.0, 0.0]);
            }
            ui.label("");
            ui.label("");
            ui.end_row();
            ui.label("");
            if b(ui, "Y-") {
                jog = Some([0.0, -step, 0.0]);
            }
            ui.label("");
            ui.label("");
            if b(ui, "Z-") {
                jog = Some([0.0, 0.0, -step]);
            }
            ui.end_row();
        });
        if let Some(d) = jog {
            link.jog(d, feed);
        }
        ui.horizontal(|ui| {
            ui.label(crate::i18n::t("Jog speed"));
            ui.add(DragValue::new(&mut app.ps.x.grbl_jog_feed).range(10.0..=20000.0).speed(10.0).suffix(" mm/min"));
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button(crate::i18n::t("Set origin here")).on_hover_text(crate::i18n::t("Make where the tool is now X0 Y0 - the page's corner goes here")).clicked() {
                link.send("G10 L20 P1 X0 Y0");
            }
            if app.prefs.grbl.head == Head::ZAxis && ui.button(crate::i18n::t("Set Z0 here")).on_hover_text(crate::i18n::t("Make the tool's height now Z0 (touch the tip on the material first)")).clicked() {
                link.send("G10 L20 P1 Z0");
            }
            if ui.button(crate::i18n::t("Go to origin")).clicked() {
                link.send(&grbl::tool_up(&app.prefs.grbl));
                link.send("G90 G0 X0 Y0");
            }
            if ui.button(crate::i18n::t("Tool up")).clicked() {
                link.send(&grbl::tool_up(&app.prefs.grbl));
            }
            if ui.button(crate::i18n::t("Frame the job")).on_hover_text(crate::i18n::t("Move round the job's outer box with the tool up (laser off), to check where it will land")).clicked() {
                let job = cutjob::generate(app.doc.page(), &app.plan);
                match grbl::frame(&job, app.doc.page().height, &app.prefs.grbl) {
                    Some(lines) => lines.iter().for_each(|l| link.send(l)),
                    None => app.status = crate::i18n::t("Nothing to cut - nothing to frame").into(),
                }
            }
        });
    });

    console(app, ui, link, &st, busy, false);
}

/// The conversation with the machine, and a line to type into.
fn console(app: &mut App, ui: &mut Ui, link: &GrblLink, st: &grbl::GrblState, busy: bool, maker3: bool) {
    egui::CollapsingHeader::new(crate::i18n::t("Console")).show(ui, |ui| {
        egui::ScrollArea::vertical().max_height(140.0).stick_to_bottom(true).show(ui, |ui| {
            for l in &st.log {
                if l.starts_with("> ") {
                    ui.monospace(RichText::new(l).weak());
                } else {
                    ui.monospace(l);
                }
            }
        });
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut app.ps.x.grbl_cmd).hint_text("G-code or $ command, e.g. $$").desired_width(200.0));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui.add_enabled(!busy, egui::Button::new(crate::i18n::t("Send"))).clicked() || enter && !busy) && !app.ps.x.grbl_cmd.trim().is_empty() {
                match if maker3 { grbl::maker3_console_ok(&app.ps.x.grbl_cmd) } else { Ok(()) } {
                    Ok(()) => link.send(&app.ps.x.grbl_cmd),
                    Err(e) => app.status = e,
                }
                app.ps.x.grbl_cmd.clear();
                r.request_focus();
            }
        });
        ui.small(crate::i18n::t("$$ lists the machine's settings, $I its build info, $# its offsets."));
    });
}

/// The machine's own settings: how the tool goes down, feeds, origin.
fn settings(app: &mut App, ui: &mut Ui) {
    let o = &mut app.prefs.grbl;
    let before = o.clone();
    egui::CollapsingHeader::new(crate::i18n::t("Machine settings")).show(ui, |ui| {
        egui::Grid::new("grbl_set").num_columns(2).show(ui, |ui| {
            ui.label(crate::i18n::t("Tool"));
            egui::ComboBox::from_id_salt("grbl_head").selected_text(Head::ALL.iter().find(|(h, _)| *h == o.head).map(|(_, n)| *n).unwrap_or("")).show_ui(ui, |ui| {
                for (h, n) in Head::ALL {
                    ui.selectable_value(&mut o.head, h, n);
                }
            });
            ui.end_row();
            match o.head {
                Head::ZAxis => {
                    ui.label(crate::i18n::t("Z up / down"));
                    ui.horizontal(|ui| {
                        ui.add(DragValue::new(&mut o.z_up).speed(0.1).suffix(" mm"));
                        ui.add(DragValue::new(&mut o.z_down).speed(0.05).suffix(" mm"));
                    });
                    ui.end_row();
                    ui.label(crate::i18n::t("Plunge speed"));
                    ui.add(DragValue::new(&mut o.plunge_feed).range(10.0..=5000.0).speed(10.0).suffix(" mm/min"));
                    ui.end_row();
                }
                Head::Servo => {
                    ui.label(crate::i18n::t("Servo up / down (S)"));
                    ui.horizontal(|ui| {
                        ui.add(DragValue::new(&mut o.servo_up).range(0.0..=10000.0));
                        ui.add(DragValue::new(&mut o.servo_down).range(0.0..=10000.0));
                    });
                    ui.end_row();
                    ui.label(crate::i18n::t("Wait for servo"));
                    ui.add(DragValue::new(&mut o.servo_wait_ms).range(0..=2000).suffix(" ms"));
                    ui.end_row();
                }
                Head::Laser => {
                    ui.label(crate::i18n::t("Full power (S)"));
                    ui.add(DragValue::new(&mut o.s_max).range(1.0..=100000.0)).on_hover_text(crate::i18n::t("The controller's $30 setting, usually 1000"));
                    ui.end_row();
                }
            }
            ui.label(crate::i18n::t("Feed"));
            ui.vertical(|ui| {
                ui.checkbox(&mut o.feed_from_speed, crate::i18n::t("From each group's Speed"));
                if o.feed_from_speed {
                    ui.add(DragValue::new(&mut o.feed_per_speed).range(10.0..=5000.0).speed(5.0).prefix("Speed × ").suffix(" mm/min"));
                } else {
                    ui.add(DragValue::new(&mut o.feed).range(10.0..=50000.0).speed(10.0).suffix(" mm/min"));
                }
            });
            ui.end_row();
            ui.label(crate::i18n::t("Origin"));
            ui.vertical(|ui| {
                ui.radio_value(&mut o.origin_bottom_left, true, crate::i18n::t("Front-left, Y away from you"));
                ui.radio_value(&mut o.origin_bottom_left, false, crate::i18n::t("Back-left, Y towards you"));
            });
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut o.return_to_origin, crate::i18n::t("Go back to the origin when done"));
            ui.end_row();
        });
        if o.head == Head::Laser {
            ui.small(crate::i18n::t("Each group's Force is its laser power (Force ÷ the machine's top Force × full power). Turn on laser mode in GRBL ($32=1)."));
        }
    });
    if *o != before {
        let _ = app.prefs.save();
    }
}

/// The Maker 3's buttons: home, pause, jog, heights.
fn maker3_controls(app: &mut App, ui: &mut Ui, link: &GrblLink, st: &grbl::GrblState) {
    let running = st.busy || app.sending;
    let idle = !running && st.status == "Idle";
    let send_all = |lines: Vec<String>| lines.iter().for_each(|l| link.send(l));
    if st.needs_home {
        ui.colored_label(Color32::from_rgb(230, 170, 50), crate::i18n::t("Home the machine before the next job: its position can't be trusted after a stop or alarm."));
    }
    // the chosen model, against what the machine says it is
    if let (Some(chosen), Some(steps)) = (grbl::cricut_model(&app.doc.machine), st.x_steps) {
        if !chosen.matches_steps(steps, st.y_steps) {
            let actual = grbl::CricutModel::from_steps(steps, st.y_steps);
            let what = match actual {
                Some(grbl::CricutModel::Maker1) => "an original Cricut Maker".to_string(),
                Some(m) => format!("a {}", m.label()),
                None => crate::i18n::tf("a different machine (X {} steps/mm)", &[&steps]),
            };
            ui.colored_label(Color32::from_rgb(230, 80, 80), crate::i18n::tf("This machine looks like {}, but {} is chosen. Its limits and heights would be wrong: pick the right machine before cutting.", &[&what, &(chosen.label())]));
            if let Some(m) = actual {
                let id = match m {
                    grbl::CricutModel::Maker1 => grbl::MAKER1_ID,
                    grbl::CricutModel::Maker3 => grbl::MAKER3_ID,
                    grbl::CricutModel::Explore3 => grbl::EXPLORE3_ID,
                };
                if ui.button(crate::i18n::tf("Switch to {}", &[&(m.label())])).clicked() {
                    app.checkpoint();
                    app.doc.machine = id.to_string();
                    app.prefs.default_machine = id.to_string();
                }
            }
        }
    }
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(!running && (idle || st.alarm()), egui::Button::new(crate::i18n::t("⌂ Home"))).on_hover_text(crate::i18n::t("Lifts both tools and finds the end of X ($H). The mat's Y position isn't homed.")).clicked() {
            link.send("$H");
        }
        if ui.add_enabled(idle, egui::Button::new(crate::i18n::t("Home tools"))).on_hover_text(crate::i18n::t("Lifts both holders only ($HZ). Do this after fitting a tool: fitting pushes the holder.")).clicked() {
            link.send("$HZ");
        }
        if ui.button(crate::i18n::t("⏸ Pause")).on_hover_text(crate::i18n::t("Slows to a stop part-way along the line. The tool stays where it is.")).clicked() {
            link.realtime(grbl::FEED_HOLD);
        }
        if ui.button(crate::i18n::t("▶ Resume")).on_hover_text(crate::i18n::t("Carries on from where it paused")).clicked() {
            link.realtime(grbl::RESUME);
        }
        if ui.button(crate::i18n::t("Reset")).on_hover_text(crate::i18n::t("Stops every motor at once and clears the queue (Ctrl-X). Also clears a stall alarm. Home afterwards.")).clicked() {
            link.realtime(grbl::SOFT_RESET);
        }
    });
    ui.small(crate::i18n::t("In a real emergency use the mains switch: these are commands over USB, and the Power button only works when the machine is idle."));
    ui.small(crate::i18n::t("To load, push the mat against the rollers until the feed button flashes, then press it; press it again to eject. CutCraft can't do this or see whether a mat is in."));
    if let Some(fit) = &st.last_fit {
        ui.small(fit);
    }

    // what a scan of holder B found becomes the tool shown for it
    if st.detected != app.ps.x.grbl_detected_seen {
        match st.detected.as_deref() {
            Some(n) => match grbl::DriveTool::from_reported(n) {
                Some(d) => app.prefs.cricut_mut(&app.doc.machine).holder_b = Some(d),
                None if n == "not found" => app.prefs.cricut_mut(&app.doc.machine).holder_b = None,
                None => {}
            },
            None => {}
        }
        app.ps.x.grbl_detected_seen = st.detected.clone();
    }
    // remember the holder in use (not mid-job: jobs park with the pen's numbers)
    if let Some(t) = st.tool.filter(|_| idle) {
        if t != app.prefs.cricut_mut(&app.doc.machine).active_holder {
            app.prefs.cricut_mut(&app.doc.machine).active_holder = t;
            link.prefer_tool(t);
            let _ = app.prefs.save();
        }
    }
    let holder_b_before = app.prefs.cricut_mut(&app.doc.machine).holder_b;
    let o = app.prefs.cricut(&app.doc.machine);
    let bed = app.prefs.cricut(&app.doc.machine).bed(app.doc.page().mat);
    let now = ui.input(|i| i.time);
    // the reported position lags a jog, and each jog is checked against it
    let settled = idle && now >= app.ps.x.grbl_jog_until;
    ui.add_enabled_ui(settled, |ui| {
        ui.horizontal(|ui| {
            ui.label(crate::i18n::t("Active tool"));
            for (t, name, tip) in [(0u8, "Pen (A)", crate::i18n::t("Holder A (T0). Lifts the current tool and changes to this one.")), (1, "Holder B", crate::i18n::t("Holder B (T1): the fine-point blade or a drive-housing tool. Lifts the current tool and changes to this one."))] {
                if ui.selectable_label(st.tool == Some(t), crate::i18n::t(name)).on_hover_text(tip).clicked() && st.tool != Some(t) {
                    send_all(grbl::maker3_select_tool(t));
                }
            }
        });
        if o.model.drive_tools() {
            ui.horizontal(|ui| {
                ui.label(crate::i18n::t("In holder B"));
                let shown = app.prefs.cricut_mut(&app.doc.machine).holder_b.map(|d| crate::i18n::t(d.label())).unwrap_or("Fine-point blade");
                let shown = crate::i18n::t(shown);
                egui::ComboBox::from_id_salt("m3_btool")
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut app.prefs.cricut_mut(&app.doc.machine).holder_b, None, crate::i18n::t("Fine-point blade"));
                        for d in grbl::DriveTool::ALL {
                            ui.selectable_value(&mut app.prefs.cricut_mut(&app.doc.machine).holder_b, Some(d), crate::i18n::t(d.label()));
                        }
                    })
                    .response
                    .on_hover_text(crate::i18n::t("Which tool is in holder B, for finding and saving its height. Detect tool fills this in for the drive-housing tools."));
                // only while the choice is what the last scan found
                let scanned = match st.detected.as_deref() {
                    Some("not found") => Some(None),
                    Some(n) => grbl::DriveTool::from_reported(n).map(Some),
                    None => None,
                };
                if scanned == Some(app.prefs.cricut_mut(&app.doc.machine).holder_b) {
                    let (tag, tip) = if app.prefs.cricut_mut(&app.doc.machine).holder_b.is_some() {
                        (crate::i18n::t("✓ detected"), crate::i18n::t("The last Detect tool found this tool in holder B"))
                    } else {
                        (crate::i18n::t("no drive-housing tool found"), crate::i18n::t("The last Detect tool found no drive-housing tool: holder B is empty, or has the fine-point blade (which can't be scanned)"))
                    };
                    ui.label(RichText::new(tag).color(Color32::from_rgb(90, 180, 90))).on_hover_text(tip);
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(crate::i18n::t("Load tool")).on_hover_text(crate::i18n::t("Lifts both holders, turns steering off and moves the carriage to the middle, so you can reach holder B")).clicked() {
                start_routine(app, link, o.model.load_tool(), false);
            }
            if o.model.drive_tools() && ui.button(crate::i18n::t("Detect tool")).on_hover_text(crate::i18n::t("Homes, then scans the tool in holder B and says which it is (30-40 s). For the drive-housing tools (with a gear on top): the fine-point blade can't be scanned.")).clicked() {
                start_routine(app, link, &grbl::MAKER3_DETECT_TOOL, true);
            }
        });
        ui.horizontal(|ui| {
            ui.label(crate::i18n::t("Jog"));
            for s in [1.0, 5.0, 10.0, 25.0] {
                ui.selectable_value(&mut app.ps.x.grbl_step, s, format!("{s} mm"));
            }
        });
        let step = app.ps.x.grbl_step;
        let mut jog = None;
        egui::Grid::new("m3_jog").spacing([4.0, 4.0]).show(ui, |ui| {
            let b = |ui: &mut Ui, t: &str| ui.add_sized([58.0, 28.0], egui::Button::new(t)).clicked();
            ui.label("");
            if b(ui, "Mat in") {
                jog = Some([0.0, step, 0.0]);
            }
            ui.label("");
            ui.label("");
            if b(ui, "Tool up") {
                jog = Some([0.0, 0.0, step]);
            }
            ui.end_row();
            if b(ui, "◀ Left") {
                jog = Some([step, 0.0, 0.0]);
            }
            ui.label("");
            if b(ui, "Right ▶") {
                jog = Some([-step, 0.0, 0.0]);
            }
            ui.label("");
            ui.label("");
            ui.end_row();
            ui.label("");
            if b(ui, "Mat out") {
                jog = Some([0.0, -step, 0.0]);
            }
            ui.label("");
            ui.label("");
            if b(ui, "Tool down") {
                jog = Some([0.0, 0.0, -step]);
            }
            ui.end_row();
        });
        if let Some(d) = jog {
            match grbl::maker3_jog(o.model, bed, st.tool, st.mpos, d) {
                Ok(lines) => {
                    send_all(lines);
                    app.ps.x.grbl_jog_until = now + 0.6;
                }
                Err(e) => app.status = e,
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(crate::i18n::t("Go to mat centre")).on_hover_text(crate::i18n::t("Tool up, then the active tool's tip over the middle of the mat's work area (the same spot for either tool)")).clicked() {
                send_all(grbl::maker3_go_centre(&o, bed));
            }
            if ui.button(crate::i18n::t("Make this the mat centre")).on_hover_text(crate::i18n::t("If Go to mat centre doesn't land on the middle of the mat, jog the tool's tip there and click: plain cuts shift to match")).clicked() {
                let centre = grbl::Maker3Options { shift_x: 0.0, shift_y: 0.0, ..o.clone() }.to_machine(cutcraft_core::kurbo::Point::new(bed.0 / 2.0, bed.1 / 2.0), bed);
                (app.prefs.cricut_mut(&app.doc.machine).shift_x, app.prefs.cricut_mut(&app.doc.machine).shift_y) = (st.mpos[0] - centre.x, st.mpos[1] - centre.y);
                let _ = app.prefs.save();
                app.status = {
                    let s = app.prefs.cricut(&app.doc.machine);
                    crate::i18n::tf("Plain cuts now shift X {} Y {} mm", &[&format!("{:+.2}", s.shift_x), &format!("{:+.2}", s.shift_y)])
                };
            }
            if ui.button(crate::i18n::t("Lift tool")).clicked() {
                send_all(grbl::maker3_tool_up());
            }
            if ui.button(crate::i18n::t("Frame the job")).on_hover_text(crate::i18n::t("Moves round the job's outer box with the tool up, to check where it will land")).clicked() {
                let job = cutjob::generate(app.doc.page(), &app.plan);
                match grbl::maker3_frame(&job, bed, &o) {
                    Ok(lines) => send_all(lines),
                    Err(e) => app.status = e,
                }
            }
            let page = app.doc.page();
            if let Some(rect) = cutcraft_core::regmarks::sensor_box(page) {
                let scan = page.regmarks.scan;
                if ui.button(crate::i18n::t("Find the printed sheet")).on_hover_text(format!("{} ({})", crate::i18n::t("Scans the printed registration box and shows where the sheet is, without cutting"), crate::i18n::t(scan.about()))).clicked() {
                    match grbl::sensor_box_crossings(app.prefs.cricut(&app.doc.machine).model, rect, scan) {
                        Ok(crossings) => {
                            app.cancel.store(false, Ordering::Relaxed);
                            *app.progress.lock().unwrap() = Default::default();
                            link.print_cut(rect, crossings, None, app.progress.clone(), app.cancel.clone());
                            app.sending = true;
                        }
                        Err(e) => app.status = e,
                    }
                }
            }
        });

        egui::CollapsingHeader::new(crate::i18n::t("Find a tool height")).show(ui, |ui| {
            ui.small(crate::i18n::t("Heights change every time a tool is re-seated. Fit the tool, click Home tools, make it the Active tool above (and say what's in holder B), Go to mat centre, then lower until it touches."));
            let z = st.mpos[2];
            ui.add_enabled_ui(st.tool.is_some(), |ui| {
                ui.horizontal(|ui| {
                    let mut to = None;
                    if ui.button(crate::i18n::t("Lower 1")).clicked() {
                        to = Some(z - 1.0);
                    }
                    if ui.button(crate::i18n::t("Lower 0.5")).clicked() {
                        to = Some(z - 0.5);
                    }
                    if ui.button(crate::i18n::t("Raise 0.5")).clicked() {
                        to = Some((z + 0.5).min(0.0));
                    }
                    if let Some(to) = to {
                        // only over the mat: near the ends of travel a tool hangs off it
                        match if to < z { grbl::maker3_can_lower(bed, st.mpos) } else { Ok(()) } {
                            Ok(()) => {
                                send_all(grbl::maker3_height(o.model, to, st.tool.unwrap_or(0)));
                                app.ps.x.grbl_jog_until = now + 0.6;
                            }
                            Err(e) => app.status = e,
                        }
                    }
                    ui.monospace(format!("Z {z:.2}"));
                });
                let which = if st.tool == Some(0) {
                    grbl::Maker3Tool::Pen
                } else if o.model.drive_tools() {
                    app.prefs.cricut_mut(&app.doc.machine).holder_b.map(grbl::Maker3Tool::Drive).unwrap_or(grbl::Maker3Tool::FinePoint)
                } else {
                    grbl::Maker3Tool::FinePoint
                };
                let name = which.label();
                if ui.button(crate::i18n::tf("Save Z {} as the {} height", &[&format!("{:.2}", z), &name])).clicked() {
                    *app.prefs.cricut_mut(&app.doc.machine).setting_mut(which).0 = z;
                    let _ = app.prefs.save();
                    app.status = crate::i18n::tf("{} height set to Z {}", &[&name, &format!("{:.2}", z)]);
                }
            });
            ui.small(crate::i18n::t("Pen: where it first marks. Blade: just past contact, deeper until one pass cuts through on fresh material (going over an old line flatters it)."));
        });
    });
    if app.prefs.cricut_mut(&app.doc.machine).holder_b != holder_b_before {
        let _ = app.prefs.save();
    }
}

/// The Maker 3's settings: heights, feeds, where the design sits.
fn maker3_settings(app: &mut App, ui: &mut Ui) {
    let bed = app.prefs.cricut(&app.doc.machine).bed(app.doc.page().mat);
    let o = app.prefs.cricut_mut(&app.doc.machine);
    let before = o.clone();
    egui::CollapsingHeader::new(crate::i18n::t("Machine settings")).show(ui, |ui| {
        egui::Grid::new("m3_set").num_columns(2).show(ui, |ui| {
            ui.label("");
            ui.weak(crate::i18n::t("Height and speed"));
            ui.end_row();
            use grbl::Maker3Tool;
            let drive = if o.model.drive_tools() { &grbl::DriveTool::ALL[..] } else { &[] };
            let tools = [Maker3Tool::Pen, Maker3Tool::FinePoint].into_iter().chain(drive.iter().copied().map(Maker3Tool::Drive));
            for tool in tools {
                let label = match tool {
                    Maker3Tool::Pen => "Pen".to_string(),
                    t => {
                        let l = t.label();
                        l[..1].to_uppercase() + &l[1..]
                    }
                };
                ui.label(label);
                ui.horizontal(|ui| {
                    let zmin = o.model.z_min(tool.holder());
                    let (z, f) = o.setting_mut(tool);
                    ui.add(DragValue::new(z).range(zmin..=0.0).speed(0.05).prefix("Z ").suffix(" mm"));
                    ui.add(DragValue::new(f).range(grbl::MAKER3_FEED_MIN..=grbl::MAKER3_FEED_MAX).speed(10.0).suffix(" mm/min"));
                });
                ui.end_row();
            }
            let shift = |ui: &mut Ui, label: &str, tip: &str, x: &mut f64, y: &mut f64| {
                ui.label(label).on_hover_text(tip);
                ui.horizontal(|ui| {
                    ui.add(DragValue::new(x).speed(0.05).fixed_decimals(2).prefix("X ").suffix(" mm"));
                    ui.add(DragValue::new(y).speed(0.05).fixed_decimals(2).prefix("Y ").suffix(" mm"));
                });
                ui.end_row();
            };
            shift(ui, crate::i18n::t("Shift plain cuts"), crate::i18n::t("If plain cuts always land a little off on the mat"), &mut o.shift_x, &mut o.shift_y);
            // in page terms: the machine's +X is the page's left
            ui.label(crate::i18n::t("Move Print & Cut cuts")).on_hover_text(crate::i18n::t("A fine adjustment for Print & Cut (on the Maker 3 it's on top of its built-in offset, so 0 / 0 is that offset). If cuts always land off the print the same way: cutting too high, move them down by that much; too far left, move them right."));
            ui.horizontal(|ui| {
                let mut right = -o.pc_nudge_x;
                if ui.add(DragValue::new(&mut right).speed(0.05).fixed_decimals(2).prefix("right ").suffix(" mm")).changed() {
                    o.pc_nudge_x = -right;
                }
                ui.add(DragValue::new(&mut o.pc_nudge_y).speed(0.05).fixed_decimals(2).prefix("down ").suffix(" mm"));
            });
            ui.end_row();
            ui.label(crate::i18n::t("Work area"));
            ui.label(crate::i18n::tf("{} x {} mm (the mat in Page setup)", &[&format!("{:.0}", bed.0), &format!("{:.1}", bed.1)]));
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut o.rotate_180, crate::i18n::t("Turn the design half a turn"));
            ui.end_row();
        });
        ui.small(crate::i18n::t("The page's top-left corner is the top-left of the mat's work area (X301 Y0 on the machine), the same for both tools: the firmware allows for where each holder sits. The machine has no limits of its own, so CutCraft keeps every move on the work area. Needs cutcutgo bringup v78 or later."));
        ui.small(crate::i18n::t("Test cut draws a letter F at the page centre: if it isn't upright and readable, this tells you the design needs turning."));
    });
    if *o != before {
        let _ = app.prefs.save();
    }
}

/// The tools a job needs, and their heights, for the check before it runs.
fn tool_checklist(job: &cutjob::CutJob, o: &grbl::Maker3Options) -> String {
    let mut s = String::new();
    for t in grbl::maker3_tools(job).unwrap_or_default() {
        let z = o.setting(t).0;
        s += &match t {
            grbl::Maker3Tool::Pen => crate::i18n::tf("- Pen in holder A (height Z{})\n", &[&format!("{:.2}", z)]),
            grbl::Maker3Tool::FinePoint => crate::i18n::tf("- Fine-point blade in holder B (height Z{})\n", &[&format!("{:.2}", z)]),
            grbl::Maker3Tool::Drive(d) => crate::i18n::tf("- {} in holder B (height Z{}) - the machine scans it first, and stops if it's a different tool\n", &[&(d.label()), &format!("{:.2}", z)]),
        };
    }
    s
}

/// Start Load tool or Detect tool. Both park with the pen selected (the
/// carriage position is given in its numbers), then hand back to holder B,
/// which is what's being worked on: T1 moves nothing, and the pen is up.
fn start_routine(app: &mut App, link: &GrblLink, lines: &[&str], detect: bool) {
    app.cancel.store(false, Ordering::Relaxed);
    *app.progress.lock().unwrap() = Default::default();
    let mut lines = lines.to_vec();
    lines.push("T1");
    link.routine(&lines, detect, app.progress.clone(), app.cancel.clone());
    app.sending = true;
}

/// Say why a job can't run, in the status bar and the Send panel.
fn refuse(app: &mut App, e: String) {
    app.status = e.clone();
    *app.progress.lock().unwrap() = cutcraft_core::device::Progress { done: true, message: crate::i18n::tf("Failed: {}", &[&e]), error: Some(e), ..Default::default() };
}

/// Check a whole Maker 3 job before any of it runs, and mark which holder
/// each part uses so it only stops where a tool has to be swapped by hand.
pub fn maker3_job(app: &mut App, job: cutjob::CutJob) -> Option<cutjob::CutJob> {
    let bed = app.prefs.cricut(&app.doc.machine).bed(app.doc.page().mat);
    match grbl::encode_maker3(&job, bed, &app.prefs.cricut(&app.doc.machine)).and_then(|_| grbl::maker3_holders(job)) {
        Ok(job) => Some(job),
        Err(e) => {
            refuse(app, e);
            None
        }
    }
}

/// Print & Cut on the Maker 3: find the printed box, then cut through the fit.
fn print_cut_maker3(app: &mut App, job: &cutjob::CutJob) {
    let page = app.doc.page();
    let Some(rect) = cutcraft_core::regmarks::sensor_box(page) else {
        return refuse(app, "The machine finds a printed box round the artwork: turn on Page ▸ Registration marks (it uses the box style for this machine).".into());
    };
    let scan = page.regmarks.scan;
    let crossings = match grbl::sensor_box_crossings(app.prefs.cricut(&app.doc.machine).model, rect, scan) {
        Ok(c) => c,
        Err(e) => return refuse(app, e),
    };
    let (bed, o, job) = (app.prefs.cricut(&app.doc.machine).bed(page.mat), app.prefs.cricut(&app.doc.machine), job.clone());
    // the cut must fit where the sheet should be, before minutes of scanning
    let nominal = |p: cutcraft_core::kurbo::Point| cutcraft_core::kurbo::Point::new(grbl::MAKER3_WORK_X - p.x, p.y) + o.pc_offset();
    if let Err(e) = grbl::encode_maker3_mapped(&job, bed, &o, &nominal) {
        return refuse(app, e);
    }
    let mut ask = crate::i18n::tf("Ready for Print & Cut on the {}?\n\n", &[&(o.model.label())]);
    ask += "- Printed at 100% / actual size, on white matt paper\n- The sheet in the mat's top-left corner, and the mat loaded with the feed button\n";
    ask += &tool_checklist(&job, &o);
    ask += &crate::i18n::tf("- Hands clear of the carriage\n\nCutCraft scans the printed box first ({}: {}), and only cuts if the sheet is found.", &[&(scan.label().to_lowercase()), &(scan.about())]);
    if !crate::app::confirm(&ask) {
        return;
    }
    let Some(link) = &app.ps.x.grbl else { return };
    let cut: grbl::CutMaker = Box::new(move |fit: &grbl::Fit| {
        let map = |p| {
            let m = fit.apply(p);
            m + o.pc_offset()
        };
        grbl::encode_maker3_mapped(&job, bed, &o, &map)
    });
    app.cancel.store(false, Ordering::Relaxed);
    *app.progress.lock().unwrap() = Default::default();
    link.print_cut(rect, crossings, Some(cut), app.progress.clone(), app.cancel.clone());
    app.sending = true;
    app.status = crate::i18n::t("Finding the printed sheet…").into();
}

/// Run a job on the Maker 3: check it, make sure the operator is ready, send.
fn send_maker3(app: &mut App, job: &cutjob::CutJob) {
    let bed = app.prefs.cricut(&app.doc.machine).bed(app.doc.page().mat);
    let lines = match grbl::encode_maker3(job, bed, &app.prefs.cricut(&app.doc.machine)) {
        Ok(l) => l,
        Err(e) => return refuse(app, e),
    };
    let mut ask = String::from("Ready to run on the Cricut Maker 3?\n\n- Mat loaded with the machine's feed button\n");
    ask += &tool_checklist(job, &app.prefs.cricut(&app.doc.machine));
    ask += "- Hands clear of the carriage";
    if !crate::app::confirm(&ask) {
        return;
    }
    let Some(link) = &app.ps.x.grbl else { return };
    app.cancel.store(false, Ordering::Relaxed);
    *app.progress.lock().unwrap() = Default::default();
    link.start_job(lines, app.progress.clone(), app.cancel.clone());
    app.sending = true;
    app.status = crate::i18n::t("Sending to the Maker 3…").into();
}

/// Send a cut job to the connected GRBL machine (with `print_cut`, finding the
/// printed sheet first, on the Maker 3).
pub fn send(app: &mut App, job: &cutjob::CutJob, print_cut: bool) {
    let maker3 = grbl::is_maker3(&app.doc.machine);
    let wanted = if maker3 { Dialect::Maker3 } else { Dialect::Stock };
    let Some(link) = ready(app).filter(|l| l.dialect == wanted) else {
        app.status = crate::i18n::t("Connect to the machine first, in the Machine tab").into();
        return;
    };
    if maker3 {
        if print_cut {
            print_cut_maker3(app, job);
        } else {
            send_maker3(app, job);
        }
        return;
    }
    let m = machines::by_id(&app.doc.machine);
    let lines = grbl::encode(job, app.doc.page().height, m.max_force, &app.prefs.grbl);
    app.cancel.store(false, Ordering::Relaxed);
    *app.progress.lock().unwrap() = Default::default();
    link.start_job(lines, app.progress.clone(), app.cancel.clone());
    app.sending = true;
    app.status = crate::i18n::t("Sending G-code to GRBL…").into();
}
