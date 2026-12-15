//! The Controls page.

use super::*;

impl App {
    pub(super) fn page_controls(&mut self, ui: &mut egui::Ui) {
        head(ui, self.t("grp_input"), true);
        let native = play::native_keys_active(&self.s);
        self.picker_card(ui, "input", "input", if native { "input_native" } else { "input_note" }, !native);
        self.toggle_card(ui, "first_person", "first_person", "first_person_note", true);
        // The native controls' keys, while that mod (Mods) is on.
        if native {
            head(ui, self.t("grp_keys"), false);
            ui.add(egui::Label::new(RichText::new(self.t("keys_note")).font(desc()).color(c::SUB)).wrap());
            ui.add_space(8.0);
            self.key_editor(ui);
        } else {
            self.key_wait = None;
        }
        head(ui, self.t("grp_mouse"), false);
        self.picker_card(ui, "mouse_sens", "sens", "", true);
        self.toggle_card(ui, "invert_y", "invert", "invert_note", true);
        head(ui, self.t("grp_pad"), false);
        // Under SDL the DualSense's trigger effects and light bar are not sent: the switch is off there.
        let sdl = self.s.on("sdl_pads");
        self.toggle_card(ui, "ds_triggers", "triggers", if sdl { "triggers_sdl" } else { "triggers_note" }, !sdl);
        let was = self.s.on("sdl_pads");
        self.toggle_card(ui, "sdl_pads", "sdl", "sdl_note", true);
        // Turned on with SDL3 not here: fetched at once (as the status row's Get would).
        if !was && self.s.on("sdl_pads") && !play::has_sdl(self.root.layer.as_ref()) && self.task.is_none() && self.root.layer.is_some() {
            self.start_task(Work::Deps(vec![deps::Set::Sdl]));
        }
        if let Some(task) = &self.task
            && let Work::Deps(_) = task.work
        {
            let p = task.progress.lock().map(|p| p.clone()).unwrap_or_default();
            banner(ui, &format!("… {p}"), false);
        }
        banner(ui, self.t("pad_note"), false);
        self.game_options(ui, true);
    }


    /// The native controls' keys: a key cap per function, clicked to take the next key pressed.
    fn key_editor(&mut self, ui: &mut egui::Ui) {
        let ini = PathBuf::from(self.s.get("game_dir").trim()).join(nativekeys::INI);
        let Ok(text) = std::fs::read_to_string(&ini) else {
            banner(ui, &fmt(self.t("keys_unread"), &[&ini.display().to_string()]), true);
            return;
        };
        // Waiting for a key: read from Windows (both Shifts, Ctrls and Alts, Caps Lock and the
        // mouse buttons), once the click that started it is let go; Esc, or leaving the window,
        // gives up.
        if let Some((n, armed)) = self.key_wait {
            ui.ctx().request_repaint();
            let down = |vk: u16| keymap::os_down(vk);
            if !ui.ctx().input(|i| i.focused) {
                self.key_wait = None;
            } else if !armed {
                if !keymap::any_down(&down) {
                    self.key_wait = Some((n, true));
                }
            } else if let Some(key) = keymap::pressed(&down) {
                self.key_wait = None;
                if key != "Esc" {
                    self.rebind(&ini, &text, n, key);
                    return;
                }
            }
        }
        let waiting = self.key_wait.map(|(n, _)| n);
        let mut clicked = None;
        let funcs = &keymap::FUNCTIONS;
        let half = funcs.len().div_ceil(2);
        ui.columns(2, |cols| {
            for (col, ui) in cols.iter_mut().enumerate() {
                for (n, f) in funcs.iter().enumerate().skip(col * half).take(half) {
                    let now = keymap::current(&text, f);
                    let r = ui.horizontal(|ui| {
                        ui.set_height(34.0);
                        ui.label(RichText::new(self.t(&format!("kb_{}", f.id))).font(body()).color(c::TEXT));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(10.0);
                            let shown = if waiting == Some(n) { "…".to_owned() } else { now.map_or_else(|| "—".to_owned(), keymap::cap) };
                            if keycap(ui, &shown, waiting == Some(n), now.is_some()).clicked() {
                                clicked = Some(n);
                            }
                        });
                    });
                    let rect = r.response.rect;
                    ui.painter().hline(rect.left()..=rect.right() - 10.0, rect.bottom() + 0.5, Stroke::new(1.0, c::LINE));
                }
            }
        });
        if let Some(n) = clicked {
            self.key_wait = if waiting == Some(n) { None } else { Some((n, false)) };
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if button(ui, self.t("keys_default"), false, 0.0, 32.0).clicked() {
                let back = keymap::defaults(&text);
                self.key_wait = None;
                self.key_note = match std::fs::write(&ini, back) {
                    Ok(()) => self.t("keys_defaulted").to_owned(),
                    Err(e) => format!("{}: {e}", ini.display()),
                };
            }
            ui.add_space(10.0);
            let note = if waiting.is_some() { self.t("keys_waiting").to_owned() } else { self.key_note.clone() };
            ui.label(RichText::new(note).font(desc()).color(if waiting.is_some() { c::ACCENT } else { c::SUB }));
        });
    }

    /// Function `n` of `keymap::FUNCTIONS` moved to `key` in `ini` (whose text is `text`): its key
    /// and `key` swap everything they do.
    fn rebind(&mut self, ini: &Path, text: &str, n: usize, key: &str) {
        let f = &keymap::FUNCTIONS[n];
        let Some(now) = keymap::current(text, f) else { return };
        if now == key {
            return;
        }
        let swapped = keymap::swap_in(text, now, key);
        self.key_note = match std::fs::write(ini, swapped) {
            Ok(()) => fmt(self.t("keys_moved"), &[self.t(&format!("kb_{}", f.id)), &keymap::cap(key), &keymap::cap(now)]),
            Err(e) => format!("{}: {e}", ini.display()),
        };
    }
}
