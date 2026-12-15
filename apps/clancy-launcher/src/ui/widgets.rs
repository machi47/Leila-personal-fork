//! The controls every page draws with: headings, cards, switches, lists, buttons, bars.

use super::*;
use eframe::egui::FontFamily;

/// A time taken as minutes and seconds (`3:07`).
pub(super) fn clock(d: std::time::Duration) -> String {
    let s = d.as_secs();
    format!("{}:{:02}", s / 60, s % 60)
}

pub(super) fn paint_text(ui: &egui::Ui, pos: egui::Pos2, anchor: Align2, s: &str, font: FontId, color: Color32) -> Rect {
    ui.painter().text(pos, anchor, s, font, color)
}

/// A section heading: its name in bold, with air above.
pub(super) fn head(ui: &mut egui::Ui, s: &str, first: bool) {
    ui.add_space(if first { 4.0 } else { 28.0 });
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(3.0, 13.0), Sense::hover());
        ui.painter().rect_filled(r, CornerRadius::same(1), c::ACCENT);
        ui.add_space(3.0);
        ui.label(RichText::new(s.to_uppercase()).font(FontId::new(pt(10.0), FontFamily::Name("cond".into()))).color(c::SUB));
    });
    ui.add_space(2.0);
}

/// A page's title and what it is for, at its top.
pub(super) fn page_title(ui: &mut egui::Ui, title: &str, sub: &str) {
    ui.label(RichText::new(title).font(FontId::new(pt(22.0), FontFamily::Name("cond".into()))).color(c::TEXT));
    if !sub.is_empty() {
        ui.label(RichText::new(sub).font(desc()).color(c::SUB));
    }
    ui.add_space(14.0);
}

/// A card: the title and its note on the left, the control on the right.
pub(super) fn card(ui: &mut egui::Ui, title: &str, note: &str, enabled: bool, control: impl FnOnce(&mut egui::Ui)) {
    // A row of the page: no box, a hairline under it.
    let r = egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(2, 13))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::Sides::new().shrink_left().spacing(28.0).show(
                ui,
                |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(RichText::new(title).font(title_font()).color(if enabled { c::TEXT } else { c::DIM }));
                        if !note.is_empty() {
                            ui.add(egui::Label::new(RichText::new(note).font(desc()).color(c::SUB)).wrap());
                        }
                    });
                },
                |ui| {
                    ui.add_enabled_ui(enabled, control);
                },
            );
        });
    let rect = r.response.rect;
    ui.painter().hline(rect.x_range(), rect.bottom() + 0.5, Stroke::new(1.0, c::LINE));
    ui.add_space(1.0);
}

/// An on/off switch (42 x 22) with "On"/"Off" beside it; true when it changed.
pub(super) fn toggle(ui: &mut egui::Ui, value: &mut bool, on: &str, off: &str) -> bool {
    let _ = (on, off);
    let enabled = ui.is_enabled();
    let (rect, resp) = ui.allocate_exact_size(vec2(46.0, 30.0), Sense::click());
    let mut changed = false;
    if resp.clicked() {
        *value = !*value;
        changed = true;
    }
    let sw = Rect::from_center_size(rect.center(), vec2(44.0, 24.0));
    let hover = resp.hovered();
    let p = ui.painter();
    let track = if !enabled {
        c::FIELD_OFF
    } else if *value {
        if hover { c::ACCENT_HOVER } else { c::ACCENT }
    } else if hover {
        c::FIELD_HOVER
    } else {
        c::FIELD
    };
    p.rect_filled(sw, CornerRadius::same(12), track);
    let d = 18.0;
    let x = if *value { sw.right() - 3.0 - d / 2.0 } else { sw.left() + 3.0 + d / 2.0 };
    let knob = if !enabled {
        c::DIM
    } else if *value {
        c::WHITE
    } else {
        c::SUB
    };
    p.circle_filled(pos2(x, sw.center().y), d / 2.0, knob);
    if resp.has_focus() {
        ui.painter().rect_stroke(sw.expand(2.0), CornerRadius::same(14), Stroke::new(1.0, c::FOCUS), StrokeKind::Outside);
    }
    changed
}

/// The places in `values` of a list that reads as steps of one number: at least four values
/// that are numbers, in order, and at most one that is not (the default, at either end).
/// `None` for any other list (it stays a list of choices).
pub(super) fn slider_steps(values: &[String]) -> Option<Vec<usize>> {
    let numbers: Vec<(usize, f64)> = values.iter().enumerate().filter_map(|(i, v)| step_number(v).map(|n| (i, n))).collect();
    let others = values.len() - numbers.len();
    if numbers.len() < 4 || others > 1 {
        return None;
    }
    let ascending = numbers.windows(2).all(|w| w[0].1 < w[1].1);
    let descending = numbers.windows(2).all(|w| w[0].1 > w[1].1);
    (ascending || descending).then(|| numbers.into_iter().map(|(i, _)| i).collect())
}

/// A step's number: a plain one, or a percentage (`25%`).
fn step_number(value: &str) -> Option<f64> {
    let v = value.trim();
    v.strip_suffix('%').unwrap_or(v).trim().parse::<f64>().ok()
}

/// A slider over the steps `steps` of `values` (from [`slider_steps`]) with the step's label
/// beside it, and a Default button where the list has a value that is no number; true when
/// `current` changed.
pub(super) fn step_slider(ui: &mut egui::Ui, values: &[String], labels: &[String], steps: &[usize], current: &mut String, default_word: &str) -> bool {
    let default = values.iter().position(|v| step_number(v).is_none());
    let at = steps.iter().position(|&i| values[i] == *current);
    let mut changed = false;
    // The row's right side runs right to left: the value, the slider, then Default.
    ui.horizontal(|ui| {
        // At the list's default (no number): the word, not a step.
        let label = at.map_or_else(|| if default.is_some() { default_word.to_owned() } else { "\u{2014}".to_owned() }, |a| labels[steps[a]].clone());
        ui.add_sized(vec2(64.0, 30.0), egui::Label::new(RichText::new(label).font(strong()).color(if at.is_some() { c::TEXT } else { c::SUB })));
        let mut idx = at.unwrap_or(steps.len() / 2);
        let r = ui.add_sized(
            vec2(200.0, 30.0),
            egui::Slider::new(&mut idx, 0..=steps.len() - 1).show_value(false).handle_shape(egui::style::HandleShape::Circle).trailing_fill(at.is_some()),
        );
        if r.changed() && values[steps[idx]] != *current {
            *current = values[steps[idx]].clone();
            changed = true;
        }
        // Back to the default: a small button while a step is chosen; its place kept otherwise,
        // so that the slider does not move.
        if let Some(d) = default {
            if at.is_some() {
                let b = egui::Button::new(RichText::new(default_word).font(small()).color(c::SUB))
                    .fill(c::FIELD)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(8))
                    .min_size(vec2(64.0, 26.0));
                if ui.add(b).clicked() {
                    *current = values[d].clone();
                    changed = true;
                }
            } else {
                ui.add_space(64.0);
            }
        }
    });
    changed
}

/// A list of choices (250 wide); true when it changed.
pub(super) fn picker(ui: &mut egui::Ui, id: &str, values: &[String], labels: &[String], current: &mut String, width: f32) -> bool {
    // Two or three short choices: a segmented control, every choice in sight.
    if (2..=3).contains(&labels.len()) && labels.iter().all(|l| l.chars().count() <= 16) {
        return segmented(ui, id, values, labels, current);
    }
    let index = values.iter().position(|v| v == current).unwrap_or(0);
    let shown = labels.get(index).cloned().unwrap_or_default();
    let mut picked = index;
    egui::ComboBox::from_id_salt(id).width(width).height(400.0).selected_text(RichText::new(shown).font(body())).show_ui(ui, |ui| {
        for (i, l) in labels.iter().enumerate() {
            ui.selectable_value(&mut picked, i, RichText::new(l).font(body()));
        }
    });
    if (picked != index || values.get(index) != Some(current)) && picked < values.len() {
        *current = values[picked].clone();
        return true;
    }
    false
}

/// Choices side by side in one pill, the chosen one in the accent; true when it changed.
/// `id` is the row's own on its page: the rows of a page share a scope, and of two controls with
/// the same id a click on one is a click on both.
fn segmented(ui: &mut egui::Ui, id: &str, values: &[String], labels: &[String], current: &mut String) -> bool {
    let font = strong();
    let widths: Vec<f32> = labels.iter().map(|l| ui.fonts_mut(|f| f.layout_no_wrap(l.clone(), font.clone(), c::TEXT).size().x) + 26.0).collect();
    let total: f32 = widths.iter().sum::<f32>() + 8.0;
    let (rect, _) = ui.allocate_exact_size(vec2(total, 36.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(9), c::FIELD);
    let mut x = rect.left() + 4.0;
    let mut changed = false;
    for (i, (label, w)) in labels.iter().zip(&widths).enumerate() {
        let r = Rect::from_min_size(pos2(x, rect.top() + 4.0), vec2(*w, 28.0));
        let resp = ui.interact(r, ui.scope_id().with(("seg", id, i)), Sense::click());
        let sel = values.get(i) == Some(current);
        if sel {
            ui.painter().rect_filled(r, CornerRadius::same(7), c::ACCENT);
        } else if resp.hovered() && ui.is_enabled() {
            ui.painter().rect_filled(r, CornerRadius::same(7), c::FIELD_HOVER);
        }
        let color = if !ui.is_enabled() { c::DIM } else if sel { c::WHITE } else { c::SUB };
        paint_text(ui, r.center(), Align2::CENTER_CENTER, label, font.clone(), color);
        if resp.clicked() && !sel && ui.is_enabled() {
            *current = values[i].clone();
            changed = true;
        }
        x += w;
    }
    changed
}

/// A button: the accent's (`primary`) or the fields' colours.
pub(super) fn button(ui: &mut egui::Ui, s: &str, primary: bool, min_width: f32, height: f32) -> egui::Response {
    let enabled = ui.is_enabled();
    let (fill, stroke, color) = if primary {
        (if enabled { c::ACCENT } else { c::OFF }, Stroke::NONE, if enabled { c::WHITE } else { c::DIM })
    } else {
        (if enabled { c::FIELD } else { c::FIELD_OFF }, Stroke::NONE, if enabled { c::TEXT } else { c::DIM })
    };
    let b = egui::Button::new(RichText::new(s).color(color).font(if primary { cond(15.0) } else { strong() }))
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(8))
        .min_size(vec2(min_width, height));
    let r = ui.add(b);
    if primary && enabled && r.hovered() {
        ui.painter().rect_filled(r.rect, CornerRadius::same(8), Color32::from_white_alpha(14));
    }
    r
}

/// An information bar (`warn`: the warning's colour and glyph).
/// The medal of the `n`th supporter (from 0): gold, silver, bronze, then the plain field.
pub(super) fn medal_colour(n: usize) -> Color32 {
    match n {
        0 => Color32::from_rgb(0xE8, 0xB9, 0x31),
        1 => Color32::from_rgb(0xB8, 0xC0, 0xCC),
        2 => Color32::from_rgb(0xC9, 0x81, 0x4A),
        _ => c::FIELD_HOVER,
    }
}

/// A key cap (a key's name on a rounded key), clicked to change it; `waiting` lights it.
pub(super) fn keycap(ui: &mut egui::Ui, s: &str, waiting: bool, known: bool) -> egui::Response {
    let font = strong();
    let w = ui.fonts_mut(|f| f.layout_no_wrap(s.to_owned(), font.clone(), c::TEXT).size().x).max(30.0) + 22.0;
    let (r, resp) = ui.allocate_exact_size(vec2(w, 28.0), Sense::click());
    let p = ui.painter();
    let fill = if resp.hovered() { c::FIELD_HOVER } else { c::FIELD };
    p.rect_filled(r, CornerRadius::same(7), fill);
    // The key's lower edge, as on a real key.
    p.hline(r.left() + 4.0..=r.right() - 4.0, r.bottom() - 0.5, Stroke::new(1.0, c::FIELD_LINE));
    if waiting {
        p.rect_stroke(r, CornerRadius::same(7), Stroke::new(1.5, c::ACCENT), StrokeKind::Inside);
    }
    paint_text(ui, r.center(), Align2::CENTER_CENTER, s, font, if known { c::TEXT } else { c::DIM });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(super) fn banner(ui: &mut egui::Ui, s: &str, warn: bool) {
    egui::Frame::new().fill(c::FIELD).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin { left: 44, right: 16, top: 12, bottom: 12 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(RichText::new(s).font(desc()).color(c::BANNER_TEXT)).wrap());
        let r = ui.min_rect();
        let outer = r.expand2(vec2(0.0, 11.0));
        let left = outer.left() - 44.0;
        let _ = outer;
        paint_text(ui, pos2(left + 24.0, outer.center().y), Align2::CENTER_CENTER, if warn { "\u{E7BA}" } else { "\u{E946}" }, icon(11.0), if warn { c::WARN } else { c::SUB });
    });
    ui.add_space(6.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A click on one row's choice is that row's alone, though the other rows of the page have
    /// the same choices.
    #[test]
    fn a_click_on_one_rows_choice_leaves_the_others() {
        let values = ["default", "off", "on"].map(str::to_owned);
        let keys = ["vignette", "film_grain", "lens_flares"];
        let ctx = egui::Context::default();
        super::super::theme::fonts(&ctx, false);
        let mut at = Vec::new();
        let frame = |events: Vec<egui::Event>, now: &mut [String; 3], at: &mut Vec<Rect>| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 600.0))),
                events,
                ..Default::default()
            };
            at.clear();
            let mut out = ctx.run_ui(input, |ui| {
                for (key, now) in keys.iter().zip(now.iter_mut()) {
                    card(ui, key, "", true, |ui| {
                        picker(ui, key, &values, &values, now, 250.0);
                        at.push(ui.min_rect());
                    });
                }
            });
            // No window to draw it in.
            out.textures_delta.clear();
        };
        let mut after = Vec::new();
        for row in 0..keys.len() {
            let mut now = keys.map(|_| "default".to_owned());
            frame(Vec::new(), &mut now, &mut at);
            frame(Vec::new(), &mut now, &mut at);
            // The middle of the row's control: its second choice, "off".
            let there = at[row].center();
            let button = |pressed| egui::Event::PointerButton { pos: there, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            frame(vec![egui::Event::PointerMoved(there)], &mut now, &mut at);
            frame(vec![button(true)], &mut now, &mut at);
            frame(vec![button(false)], &mut now, &mut at);
            after.push(now.join(" "));
        }
        assert_eq!(after, ["off default default", "default off default", "default default off"]);
    }
}
