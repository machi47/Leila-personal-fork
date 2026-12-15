//! The Quality page.

use super::*;

impl App {
    /// The profiles at the top of Graphics: the whole picture at once, light, balanced or high,
    /// or the recommendation for this PC; each lists its changes before they are applied.
    pub(super) fn profile_card(&mut self, ui: &mut egui::Ui) {
        let has_hw = self.hw.is_some();
        let mut picked = None;
        let names = [self.t("prof_light"), self.t("prof_balanced"), self.t("prof_high"), self.t("prof_reco")];
        card(ui, self.t("prof_title"), self.t("prof_note"), has_hw, |ui| {
            for (n, name) in names.iter().enumerate().rev() {
                if button(ui, name, n == 3, 0.0, 32.0).clicked() {
                    picked = Some(n);
                }
            }
        });
        match picked {
            Some(0) => self.profile(system::Profile::Light),
            Some(1) => self.profile(system::Profile::Balanced),
            Some(2) => self.profile(system::Profile::High),
            Some(_) => self.recommend(false, false),
            None => {}
        }
    }

    pub(super) fn page_quality(&mut self, ui: &mut egui::Ui) {
        let fsr = play::has_fsr(self.root.layer.as_ref());
        // The shortcuts take DLSS on an NVIDIA card that has it here (as the profiles and the
        // suggestion do), FSR elsewhere.
        let by = if self.has_nvidia && play::has_dlss(self.root.layer.as_ref()) { "dlss" } else { "fsr" };
        ui.horizontal(|ui| {
            ui.add_space(0.0);
            ui.label(RichText::new(self.t("grp_aa").to_uppercase()).font(cond(11.5)).color(c::SUB));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for (key, mode) in [("pre_fps", "performance"), ("pre_balanced", "quality"), ("pre_best", "native")] {
                    let value = format!("{by} {mode}");
                    let label = format!("v_{by}_{mode}");
                    let sel = self.s.get("upscaler") == value && (by == "dlss" || self.s.get("fsr_version") == "newest") && self.s.get("sharpening") == "default";
                    let r = ui.add_enabled_ui(fsr || by == "dlss", |ui| {
                        egui::Button::new(RichText::new(self.t(key)).font(head_font(10.0)).color(if sel { c::TEXT } else { c::SUB }))
                            .fill(c::FIELD)
                            .stroke(Stroke::new(if sel { 1.5 } else { 1.0 }, if sel { c::ACCENT } else { c::FIELD_LINE }))
                            .corner_radius(CornerRadius::same(5))
                            .min_size(vec2(60.0, 30.0))
                            .ui(ui)
                    });
                    if r.inner.on_hover_text(fmt(self.t("pre_tip"), &[self.t(&label)])).clicked() {
                        self.s.set("upscaler", &value);
                        if by == "fsr" {
                            self.s.set("fsr_version", "newest");
                        }
                        self.s.set("sharpening", "default");
                    }
                }
                ui.label(RichText::new(self.t("presets")).font(desc()).color(c::SUB));
            });
        });
        ui.add_space(4.0);
        self.picker_card(ui, "upscaler", "upscaler", "upscaler_note", true);
        let uses_fsr = fsr && self.s.get("upscaler") != "game taa";
        // Clancy's upscaler at PLAY (`play::menu_choices`): DLSS where its DLL is here, else the
        // same mode by FSR; FSR where its DLLs are. Frame generation needs one of them: its inputs
        // come with the upscaler's dispatch. DLSS alone is enough (1.7.7: it asked for FSR).
        let dlss = play::has_dlss(self.root.layer.as_ref());
        let chosen = self.s.get("upscaler").to_owned();
        let upscaled = if chosen.starts_with("dlss ") { dlss || fsr } else { chosen.starts_with("fsr ") && fsr };
        self.picker_card(ui, "fsr_version", "fsr_version", "fsr_version_note", uses_fsr);
        // The DLSS upscaler's version, where DLSS is here and asked for; an older one is fetched
        // when picked.
        if dlss {
            let was = self.s.get("dlss_version").to_owned();
            self.picker_card(ui, "dlss_version", "dlss_version", "dlss_version_note", chosen.starts_with("dlss ") && self.task.is_none());
            let now = self.s.get("dlss_version").to_owned();
            if now != was
                && let Some(n) = deps::DLSS_OLDER.iter().position(|(v, _)| *v == now)
                && play::dlss_older_dir(self.root.layer.as_ref(), &now).is_none()
                && self.task.is_none()
            {
                self.start_task(Work::Deps(vec![deps::Set::DlssOlder(n)]));
            }
            if let Some(task) = &self.task
                && let Work::Deps(sets) = &task.work
                && sets.iter().any(|s| matches!(s, deps::Set::DlssOlder(_)))
            {
                let p = task.progress.lock().map(|p| p.clone()).unwrap_or_default();
                banner(ui, &format!("… {p}"), false);
            }
        }
        self.picker_card(ui, "sharpening", "sharpening", "sharpening_note", upscaled);
        self.picker_card(ui, "frame_generation", "framegen", "framegen_note", upscaled);
        // DLSS frame generation's backend: Streamline only on an NVIDIA card with it fetched and
        // DLSS's frames asked for; otherwise the picker is off and Clancy's own is used.
        if self.has_nvidia {
            let usable = play::streamline_usable(&self.s, self.root.layer.as_ref());
            self.picker_card(ui, "fg_backend", "fg_backend", "fg_backend_note", usable);
        }
        let up = self.s.get("upscaler");
        if !fsr && !dlss {
            banner(ui, self.t("no_upscaler"), true);
        } else if !upscaled && up != "game taa" {
            banner(ui, self.t("no_fsr"), true);
        } else if up.ends_with(" native") && self.s.get("console") == "series-s" && play::native_stopped_as_series_s(self.root.layer.as_ref()) {
            // The game stopped at boot as Series S at native size: PLAY makes it quality.
            banner(ui, self.t("native_series_s"), true);
        } else if !up.ends_with(" native") && up != "game taa" {
            banner(ui, self.t("upscaling_note"), false);
        }
        // Frame generation on a card of 8 GB or less: its own frames take memory the card has
        // little of (players' 8 GB cards that lost the device were at or past their budget).
        if self.s.get("frame_generation") != "off" && self.hw.as_ref().is_some_and(|h| h.vram_gb > 0.0 && h.vram_gb < 9.0) {
            banner(ui, self.t("fg_small_card"), true);
        }
        head(ui, self.t("grp_memory"), false);
        self.picker_card(ui, "texture_detail", "texture", "texture_note", true);
        self.picker_card(ui, "stream_budget", "budget", "budget_note", true);
        self.picker_card(ui, "texture_upgrades", "upgrades", "upgrades_note", true);
        head(ui, self.t("grp_ultra"), false);
        let was_ultra = self.s.on("quality_ultra");
        self.toggle_card(ui, "quality_ultra", "ultra", "ultra_note", true);
        if was_ultra
            && !self.s.on("quality_ultra")
            && let Some(layer) = &self.root.layer
            && let Err(e) = play::ultra_off(layer, self.s.get("game_dir"))
        {
            eprintln!("ultra quality not put back: {e}");
        }
    }

}
