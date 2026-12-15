//! The Advanced page.

use super::*;

impl App {
    pub(super) fn page_advanced(&mut self, ui: &mut egui::Ui) {
        head(ui, self.t("grp_debug"), false);
        self.toggle_card(ui, "perf_panel", "perf", "perf_note", true);
        self.toggle_card(ui, "metrics", "metrics", "metrics_note", true);
        head(ui, self.t("grp_audio"), false);
        self.picker_card(ui, "audio_lock", "audio_lock", "audio_lock_note", true);
        head(ui, self.t("grp_weather"), false);
        self.toggle_card(ui, "weather_fix", "weather", "weather_note", true);
        head(ui, self.t("grp_rt"), false);
        // A card the layer uses no micromaps on: the switch grey and off, saying why; what was
        // chosen stays saved. Not told without the Agility SDK, whose runtime reports the tier.
        if self.hw.as_ref().is_some_and(|h| h.omm == Some(false)) && play::has_agility(self.root.layer.as_ref()) {
            let (on, off) = (self.t("on"), self.t("off"));
            card(ui, self.t("rt_omm"), self.t("rt_omm_no"), false, |ui| {
                toggle(ui, &mut false, on, off);
            });
        } else {
            self.toggle_card(ui, "rt_omm", "rt_omm", "rt_omm_note", true);
        }
        head(ui, self.t("grp_pipelines"), false);
        // Off and greyed out on a card under 10 GB: over a gigabyte more of its memory.
        let small = self.hw.as_ref().is_some_and(system::holds_few_pipelines);
        if small {
            self.s.set("pipelines_all", "off");
        }
        self.toggle_card(ui, "pipelines_all", "all_pipes", "all_pipes_note", !small);
        if small {
            banner(ui, self.t("all_pipes_small"), false);
        }
        self.picker_card(ui, "pipeline_wait", "wait", "wait_note", true);
        head(ui, self.t("grp_cpu"), false);
        self.toggle_card(ui, "priority", "prio", "prio_note", true);
        self.toggle_card(ui, "mmcss", "mmcss", "mmcss_note", true);
        head(ui, self.t("grp_store"), false);
        self.toggle_card(ui, "store_ultimate", "store_ultimate", "store_ultimate_note", true);
        self.toggle_card(ui, "store_vice_city", "store_vice_city", "store_vice_city_note", true);
        let mut store_owned = self.s.get("store_owned").to_owned();
        let mut store_focused = false;
        egui::Frame::new()
            .fill(c::CARD)
            .corner_radius(CornerRadius::ZERO)
            .inner_margin(egui::Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(self.t("store_owned_title")).font(title_font()));
                ui.add(egui::Label::new(RichText::new(self.t("store_owned_note")).font(desc()).color(c::SUB)).wrap());
                ui.add_space(6.0);
                let resp = ui.add_sized(
                    vec2(ui.available_width(), 32.0),
                    egui::TextEdit::singleline(&mut store_owned)
                        .hint_text(self.t("store_owned_hint"))
                        .font(body())
                        .align(Align2::LEFT_CENTER)
                        .margin(vec2(10.0, 6.0)),
                );
                store_focused = resp.has_focus();
            });
        ui.add_space(4.0);
        self.s.set("store_owned", if store_focused { store_owned.as_str() } else { store_owned.trim() });
        head(ui, self.t("grp_extra"), false);
        let mut extra = self.s.get("extra").to_owned();
        egui::Frame::new().fill(c::CARD).corner_radius(CornerRadius::ZERO).inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(self.t("extra_title")).font(title_font()));
            ui.add(egui::Label::new(RichText::new(self.t("extra")).font(desc()).color(c::SUB)).wrap());
            ui.add_space(6.0);
            ui.add_sized(vec2(ui.available_width(), 32.0), egui::TextEdit::singleline(&mut extra).font(body()).align(Align2::LEFT_CENTER).margin(vec2(10.0, 6.0)));
        });
        self.s.set("extra", extra.trim());
    }

    /// Where the shader cache lives: Clancy's own `cache` folder by default, or one chosen (another
    /// drive with room, a faster one). Typed or picked; Default goes back to Clancy's folder.
    pub(super) fn cache_folder_card(&mut self, ui: &mut egui::Ui, bw: f32) {
        let Some(layer) = self.root.layer.clone() else { return };
        let mut dir = paths::cache_dir(&layer.home, self.s.get("cache_dir")).display().to_string();
        let (mut browse, mut default, mut typed) = (false, false, None);
        egui::Frame::new().fill(c::CARD).corner_radius(CornerRadius::ZERO).inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(self.t("cache_folder")).font(title_font()));
            ui.add(egui::Label::new(RichText::new(self.t("cache_folder_note")).font(desc()).color(c::SUB)).wrap());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let field = ui.available_width() - 2.0 * bw - 20.0;
                let edit = ui.add_sized(vec2(field, 32.0), egui::TextEdit::singleline(&mut dir).font(body()).align(Align2::LEFT_CENTER).margin(vec2(10.0, 6.0)));
                browse = button(ui, self.t("browse"), false, bw, 32.0).clicked();
                default = button(ui, self.t("b_default"), false, bw, 32.0).clicked();
                // A typed folder counts when the field is left: no moving, as a typed path may be
                // half written.
                if edit.lost_focus() && !dir.trim().is_empty() {
                    typed = Some(PathBuf::from(dir.trim().trim_end_matches('\\')));
                }
            });
        });
        ui.add_space(4.0);
        if let Some(t) = typed
            && t != paths::cache_dir(&layer.home, self.s.get("cache_dir"))
        {
            self.cache_folder_chosen(t);
        }
        if browse && self.folder_rx.is_none() {
            let (tx, rx) = channel();
            let (title, start) = (self.t("cache_folder_note").to_owned(), dir.clone());
            std::thread::spawn(move || {
                let _ = tx.send(paths::pick_folder(&title, &start, true));
            });
            self.folder_rx = Some((rx, "cache_dir"));
        }
        if default {
            self.cache_folder_chosen(layer.home.join("cache"));
        }
    }

    /// A new folder for the shader cache: kept, and what the old one holds offered to move there
    /// (a cache left behind means every shader compiled again).
    pub(super) fn cache_folder_chosen(&mut self, to: PathBuf) {
        let Some(layer) = self.root.layer.clone() else { return };
        let from = paths::cache_dir(&layer.home, self.s.get("cache_dir"));
        if paths::nested(&from, &to) && from != to {
            self.say(self.t("m_cache_nested"), Kind::Warning);
            return;
        }
        if to == layer.home.join("cache") {
            self.s.set("cache_dir", "");
        } else {
            self.s.set("cache_dir", to.display().to_string().trim_end_matches('\\'));
        }
        self.cache_sizes = None;
        let mb = paths::folder_mb(&from);
        if from != to && mb > 0 {
            let ask = fmt(self.t("m_cache_move"), &[&mb.to_string(), &to.display().to_string()]);
            self.ask(ask, Kind::Question, Then::MoveCache(from, to));
        }
    }

}
