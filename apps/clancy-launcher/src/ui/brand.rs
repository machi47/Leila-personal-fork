//! The Clancy mark (the brand kit's app icon): a broken C in signal red, a red
//! bar down its middle and the C's mirror in paper, drawn from its outline as
//! convex pieces, so that it is sharp at any size; and the window's icon made
//! from the same pieces.

use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke};

/// Signal red, paper and charcoal of the brand kit.
pub(super) const RED: Color32 = Color32::from_rgb(0xE1, 0x26, 0x2F);
pub(super) const PAPER: Color32 = Color32::from_rgb(0xE8, 0xE1, 0xD6);
pub(super) const CHARCOAL: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x0C);

/// The mark's pieces in a 1024 square, each convex and clockwise (y down):
/// the red C (top arm, stem, bottom arm), the red bar, the paper pieces
/// (each arm of the mirror in two).
const PIECES: [(bool, &[(f32, f32)]); 8] = [
    (true, &[(163.0, 296.0), (410.0, 133.0), (410.0, 308.0), (278.0, 388.0)]),
    (true, &[(163.0, 296.0), (278.0, 388.0), (278.0, 635.0), (163.0, 727.0)]),
    (true, &[(163.0, 727.0), (278.0, 635.0), (410.0, 716.0), (410.0, 890.0)]),
    (true, &[(471.0, 102.0), (543.0, 102.0), (543.0, 920.0), (471.0, 920.0)]),
    (false, &[(614.0, 133.0), (861.0, 296.0), (727.0, 318.0), (614.0, 245.0)]),
    (false, &[(727.0, 318.0), (861.0, 296.0), (861.0, 482.0), (727.0, 400.0)]),
    (false, &[(614.0, 890.0), (614.0, 778.0), (727.0, 708.0), (861.0, 727.0)]),
    (false, &[(727.0, 708.0), (727.0, 624.0), (861.0, 542.0), (861.0, 727.0)]),
];
/// The square the pieces fill, in the same units: the icon's mark without its margin.
const BOUNDS: (f32, f32, f32, f32) = (163.0, 102.0, 861.0, 920.0);

/// The mark's pieces placed in `rect` (kept square, centred), each a
/// convex polygon of its colour.
pub(super) fn mark_shapes(rect: Rect) -> Vec<Shape> {
    let (x0, y0, x1, y1) = BOUNDS;
    let scale = (rect.width() / (x1 - x0)).min(rect.height() / (y1 - y0));
    let origin = rect.center() - egui::vec2((x1 - x0) * scale / 2.0, (y1 - y0) * scale / 2.0);
    PIECES
        .iter()
        .map(|(red, points)| {
            let points: Vec<Pos2> = points.iter().map(|&(x, y)| origin + egui::vec2((x - x0) * scale, (y - y0) * scale)).collect();
            Shape::convex_polygon(points, if *red { RED } else { PAPER }, Stroke::NONE)
        })
        .collect()
}

/// Paints the mark in `rect`.
pub(super) fn paint_mark(painter: &egui::Painter, rect: Rect) {
    painter.extend(mark_shapes(rect));
}

/// Whether `(x, y)` lies in the convex clockwise polygon `points`.
fn inside(points: &[(f32, f32)], x: f32, y: f32) -> bool {
    (0..points.len()).all(|i| {
        let (ax, ay) = points[i];
        let (bx, by) = points[(i + 1) % points.len()];
        (bx - ax) * (y - ay) - (by - ay) * (x - ax) >= 0.0
    })
}

/// The window's icon, `n` pixels square: the mark on a charcoal rounded
/// square, as the app icon is, each pixel the mean of 4 x 4 samples.
pub(super) fn icon_rgba(n: usize) -> Vec<u8> {
    const SAMPLES: usize = 4;
    let full = 1024.0;
    let radius = 170.0;
    let mut rgba = vec![0u8; n * n * 4];
    for py in 0..n {
        for px in 0..n {
            let mut sum = [0.0f32; 4];
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let x = (px as f32 + (sx as f32 + 0.5) / SAMPLES as f32) / n as f32 * full;
                    let y = (py as f32 + (sy as f32 + 0.5) / SAMPLES as f32) / n as f32 * full;
                    // The rounded square: inside unless past a corner's circle.
                    let (cx, cy) = (x.clamp(10.0 + radius, full - 10.0 - radius), y.clamp(10.0 + radius, full - 10.0 - radius));
                    if !(10.0..=full - 10.0).contains(&x)
                        || !(10.0..=full - 10.0).contains(&y)
                        || (x - cx).powi(2) + (y - cy).powi(2) > radius * radius
                    {
                        continue;
                    }
                    let colour = PIECES
                        .iter()
                        .find(|(_, points)| inside(points, x, y))
                        .map_or(CHARCOAL, |(red, _)| if *red { RED } else { PAPER });
                    for (s, c) in sum.iter_mut().zip([colour.r(), colour.g(), colour.b(), 255]) {
                        *s += f32::from(c);
                    }
                }
            }
            let i = (py * n + px) * 4;
            let count = (SAMPLES * SAMPLES) as f32;
            // Colours weighted by their coverage (alpha), as a straight-alpha icon has them.
            let alpha = sum[3] / count;
            for k in 0..3 {
                rgba[i + k] = if sum[3] > 0.0 { (sum[k] / sum[3] * 255.0).round() as u8 } else { 0 };
            }
            rgba[i + 3] = alpha.round() as u8;
        }
    }
    rgba
}

/// The mark's centre line (x) in the 1024 square, for a test.
#[cfg(test)]
const BAR_X: f32 = 507.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_piece_is_convex_and_clockwise() {
        for (n, (_, points)) in PIECES.iter().enumerate() {
            for i in 0..points.len() {
                let (ax, ay) = points[i];
                let (bx, by) = points[(i + 1) % points.len()];
                let (cx, cy) = points[(i + 2) % points.len()];
                let turn = (bx - ax) * (cy - by) - (by - ay) * (cx - bx);
                assert!(turn >= 0.0, "piece {n} turns the wrong way at point {}", (i + 1) % points.len());
            }
        }
    }

    #[test]
    fn the_icon_has_the_mark_on_its_square_and_clear_corners() {
        let n = 64;
        let rgba = icon_rgba(n);
        let at = |x: usize, y: usize| &rgba[(y * n + x) * 4..(y * n + x) * 4 + 4];
        assert_eq!(at(0, 0)[3], 0, "a corner stays clear");
        let bar = (BAR_X / 1024.0 * n as f32) as usize;
        assert_eq!(at(bar, n / 2), &[RED.r(), RED.g(), RED.b(), 255], "the bar is red");
        assert_eq!(at(n / 2 + 6, n / 2), &[CHARCOAL.r(), CHARCOAL.g(), CHARCOAL.b(), 255], "between the pieces, charcoal");
        let paper = (800.0 / 1024.0 * n as f32) as usize;
        assert_eq!(at(paper, (380.0 / 1024.0 * n as f32) as usize), &[PAPER.r(), PAPER.g(), PAPER.b(), 255]);
    }
}
