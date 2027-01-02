//! Cadent's General settings page in `egui`.
//!
//! Evidence for one question: which toolkit the on-demand settings window
//! should use. It is the page only; nothing it shows is saved.
//!
//! `cadent-settings-egui [light|dark|contrast] [seconds-to-stay-open]`

#![cfg_attr(windows, windows_subsystem = "windows")]

use eframe::egui::{self, Color32, RichText, Stroke};
use std::time::{Duration, Instant};

struct Scheme {
    bg: Color32,
    surface: Color32,
    border: Color32,
    text: Color32,
    dim: Color32,
    accent: Color32,
}

fn scheme(theme: &str) -> Scheme {
    let hex = Color32::from_rgb;
    match theme {
        "light" => Scheme {
            bg: hex(0xf1, 0xef, 0xf7),
            surface: hex(0xff, 0xff, 0xff),
            border: hex(0xe6, 0xe2, 0xf0),
            text: hex(0x1b, 0x18, 0x26),
            dim: hex(0x57, 0x50, 0x6e),
            accent: hex(0x7a, 0x5c, 0xff),
        },
        "contrast" => Scheme {
            bg: Color32::BLACK,
            surface: Color32::BLACK,
            border: Color32::WHITE,
            text: Color32::WHITE,
            dim: Color32::WHITE,
            accent: hex(0xff, 0xff, 0x00),
        },
        _ => Scheme {
            bg: hex(0x14, 0x11, 0x1a),
            surface: hex(0x1c, 0x17, 0x26),
            border: hex(0x30, 0x29, 0x43),
            text: hex(0xed, 0xea, 0xf6),
            dim: hex(0xa7, 0x9f, 0xc0),
            accent: hex(0x7a, 0x5c, 0xff),
        },
    }
}

struct General {
    theme: String,
    until: Option<Instant>,
    autostart: bool,
    microphone: usize,
    theme_choice: usize,
    show_overlay: bool,
    snap: bool,
}

const MICROPHONES: [&str; 3] = [
    "System default",
    "Microphone (USB Audio Device)",
    "Headset (Bluetooth)",
];
const THEMES: [&str; 3] = ["Follow system", "Light", "Dark"];
const SPECTRUM: [f32; 14] = [
    0.45, 0.62, 0.80, 0.95, 1.00, 0.92, 0.78, 0.70, 0.82, 0.95, 0.86, 0.68, 0.52, 0.40,
];

/// A switch. `egui` has none of its own; this is the one its documentation
/// shows how to write, with the name and state a screen reader needs.
fn switch(ui: &mut egui::Ui, scheme: &Scheme, on: &mut bool, name: &str) -> egui::Response {
    let size = egui::vec2(40.0, 22.0);
    let (rect, mut response) = ui.allocate_exact_size(size, egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, true, *on, name));
    let how_on = ui.ctx().animate_bool(response.id, *on);
    let track = if *on { scheme.accent } else { scheme.bg };
    ui.painter().rect(
        rect,
        11.0,
        track,
        Stroke::new(1.0, scheme.border),
        egui::StrokeKind::Inside,
    );
    let knob_x = egui::lerp((rect.left() + 11.0)..=(rect.right() - 11.0), how_on);
    let knob = if *on { Color32::WHITE } else { scheme.dim };
    ui.painter()
        .circle_filled(egui::pos2(knob_x, rect.center().y), 7.0, knob);
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            13.0,
            Stroke::new(2.0, scheme.accent),
            egui::StrokeKind::Outside,
        );
    }
    response
}

fn row(
    ui: &mut egui::Ui,
    scheme: &Scheme,
    title: &str,
    desc: &str,
    last: bool,
    control: impl FnOnce(&mut egui::Ui),
) {
    ui.horizontal(|ui| {
        ui.set_min_height(56.0);
        ui.add_space(18.0);
        ui.vertical(|ui| {
            ui.add_space(10.0);
            ui.label(RichText::new(title).size(14.0).color(scheme.text));
            ui.label(RichText::new(desc).size(12.0).color(scheme.dim));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(18.0);
            control(ui);
        });
    });
    if !last {
        ui.painter().hline(
            ui.max_rect().x_range(),
            ui.cursor().top(),
            Stroke::new(1.0, scheme.border),
        );
    }
}

fn card(ui: &mut egui::Ui, scheme: &Scheme, heading: &str, rows: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(8.0);
    ui.label(RichText::new(heading).size(11.0).strong().color(scheme.dim));
    egui::Frame::new()
        .fill(scheme.surface)
        .stroke(Stroke::new(1.0, scheme.border))
        .corner_radius(10.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            rows(ui);
        });
}

impl eframe::App for General {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(until) = self.until {
            if Instant::now() >= until {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        let scheme = scheme(&self.theme);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(scheme.bg).inner_margin(28.0))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.label(RichText::new("General").size(22.0).strong().color(scheme.text));
                    card(ui, &scheme, "SETUP", |ui| {
                        row(
                            ui,
                            &scheme,
                            "Setup",
                            "Walk through microphone, model and hotkey again",
                            true,
                            |ui| {
                                let _ = ui.button("Run setup wizard");
                            },
                        );
                    });
                    card(ui, &scheme, "BASICS", |ui| {
                        row(
                            ui,
                            &scheme,
                            "Start with Windows",
                            "Run Cadent when you sign in",
                            false,
                            |ui| {
                                switch(ui, &scheme, &mut self.autostart, "Start with Windows");
                            },
                        );
                        row(
                            ui,
                            &scheme,
                            "Microphone",
                            "Which input device dictation records from",
                            false,
                            |ui| {
                                egui::ComboBox::from_id_salt("Microphone")
                                    .selected_text(MICROPHONES[self.microphone])
                                    .show_ui(ui, |ui| {
                                        for (index, name) in MICROPHONES.iter().enumerate() {
                                            ui.selectable_value(&mut self.microphone, index, *name);
                                        }
                                    });
                            },
                        );
                        row(
                            ui,
                            &scheme,
                            "Say something to check it",
                            "The bars follow your voice",
                            false,
                            |ui| {
                                let (area, _) =
                                    ui.allocate_exact_size(egui::vec2(81.0, 22.0), egui::Sense::hover());
                                for (index, level) in SPECTRUM.iter().enumerate() {
                                    let height = (22.0 * level * 0.6).max(3.0);
                                    let bar = egui::Rect::from_min_size(
                                        egui::pos2(
                                            area.left() + index as f32 * 6.0,
                                            area.center().y - height / 2.0,
                                        ),
                                        egui::vec2(3.0, height),
                                    );
                                    ui.painter().rect_filled(bar, 1.5, scheme.accent);
                                }
                            },
                        );
                        row(
                            ui,
                            &scheme,
                            "Theme",
                            "Follows your Windows app colour mode",
                            true,
                            |ui| {
                                egui::ComboBox::from_id_salt("Theme")
                                    .selected_text(THEMES[self.theme_choice])
                                    .show_ui(ui, |ui| {
                                        for (index, name) in THEMES.iter().enumerate() {
                                            ui.selectable_value(&mut self.theme_choice, index, *name);
                                        }
                                    });
                            },
                        );
                    });
                    card(ui, &scheme, "OVERLAY", |ui| {
                        row(
                            ui,
                            &scheme,
                            "Show overlay while dictating",
                            "Failures still appear, so a failed dictation is never silent",
                            false,
                            |ui| {
                                switch(
                                    ui,
                                    &scheme,
                                    &mut self.show_overlay,
                                    "Show overlay while dictating",
                                );
                            },
                        );
                        row(
                            ui,
                            &scheme,
                            "Snap to guides",
                            "Soft-snap to the centre and the bottom margin when moving it",
                            false,
                            |ui| {
                                switch(ui, &scheme, &mut self.snap, "Snap to guides");
                            },
                        );
                        row(
                            ui,
                            &scheme,
                            "Overlay position",
                            "Drag a stand-in pill; the real one stays click-through",
                            true,
                            |ui| {
                                let _ = ui.button("Move overlay…");
                            },
                        );
                    });
                });
            });
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let theme = args.first().cloned().unwrap_or_else(|| "dark".into());
    let until = args
        .get(1)
        .and_then(|s| s.parse::<u64>().ok())
        .map(|seconds| Instant::now() + Duration::from_secs(seconds));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([720.0, 700.0])
            .with_title("Cadent Settings (egui)"),
        ..Default::default()
    };
    eframe::run_native(
        "Cadent Settings (egui)",
        options,
        Box::new(move |context| {
            let scheme = scheme(&theme);
            let mut visuals = if theme == "light" {
                egui::Visuals::light()
            } else {
                egui::Visuals::dark()
            };
            visuals.selection.bg_fill = scheme.accent;
            if theme == "contrast" {
                visuals.override_text_color = Some(scheme.text);
                visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, scheme.border);
                visuals.widgets.inactive.weak_bg_fill = Color32::BLACK;
                visuals.selection.stroke = Stroke::new(1.0, Color32::BLACK);
            }
            context.egui_ctx.set_visuals(visuals);
            Ok(Box::new(General {
                theme,
                until,
                autostart: false,
                microphone: 0,
                theme_choice: 0,
                show_overlay: true,
                snap: true,
            }))
        }),
    )
}
