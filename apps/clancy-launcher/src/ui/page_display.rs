//! The Display page.

use super::*;

impl App {
    pub(super) fn page_display(&mut self, ui: &mut egui::Ui) {
        head(ui, self.t("grp_window"), true);
        self.picker_card(ui, "window_mode", "window", "window_note", true);
        if system::displays().len() > 1 || self.s.get("monitor") != "primary" {
            self.picker_card(ui, "monitor", "monitor", "monitor_note", true);
        }
        self.picker_card(ui, "resolution", "resolution", "resolution_note", true);
        self.toggle_card(ui, "screen_size", "screen", "screen_note", true);
        head(ui, self.t("grp_frame"), false);
        // The cap: any whole number of frames a second, typed, dragged or stepped one by one.
        let mut rate = play::frame_rate(self.s.get("frame_rate"));
        card(ui, self.t("rate"), self.t("rate_note"), true, |ui| {
            if button(ui, "+", false, 32.0, 32.0).clicked() {
                rate += 1;
            }
            ui.add_sized(vec2(90.0, 32.0), egui::DragValue::new(&mut rate).range(play::RATE_RANGE).speed(0.25).suffix(" FPS"));
            if button(ui, "\u{2212}", false, 32.0, 32.0).clicked() {
                rate -= 1;
            }
            for (v, label) in [(60, "60"), (30, "30")] {
                if button(ui, label, rate == v, 44.0, 32.0).clicked() {
                    rate = v;
                }
            }
        });
        let rate = rate.clamp(*play::RATE_RANGE.start(), *play::RATE_RANGE.end());
        self.s.set("frame_rate", rate.to_string());
        self.toggle_card(ui, "vsync", "vsync", "vsync_note", true);
        self.toggle_card(ui, "even_pacing", "pacing", "pacing_note", true);
        self.toggle_card(ui, "hdr", "hdr", "hdr_note", true);
        let mut tenths = (self.s.get("exposure").parse::<f64>().unwrap_or(0.0) * 10.0).round() as i32;
        let lang = self.lang;
        card(ui, self.t("exposure"), self.t("exposure_note"), true, |ui| {
            let v = f64::from(tenths) / 10.0;
            let mut shown = if tenths == 0 { "0.0".to_owned() } else { format!("{v:+.1}") };
            if lang.decimal_comma() {
                shown = shown.replace('.', ",");
            }
            ui.label(RichText::new(shown).font(body()));
            let r = ui.add_sized(vec2(194.0, 32.0), egui::Slider::new(&mut tenths, -20..=20).show_value(false).handle_shape(egui::style::HandleShape::Circle).trailing_fill(true));
            if r.double_clicked() {
                tenths = 0;
            }
        });
        let v = f64::from(tenths) / 10.0;
        self.s.set("exposure", if tenths == 0 { "0".to_owned() } else { format!("{v:.1}") });
        banner(ui, self.t("live_note"), false);
    }

}
