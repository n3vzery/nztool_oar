//! Lucide-inspired crisp vector iconography for egui
//!
//! Replaces raw emojis and low-res glyphs with resolution-independent,
//! stroke-consistent vector icons matching the Lucide design language:
//! - 24x24 normalized coordinate grid
//! - 1.8px-2.0px stroke weight
//! - Round line joins and caps
//! - High contrast and theme color adaptation

use eframe::egui::{self, Color32, Painter, Pos2, Rect, Stroke, vec2};
use eframe::epaint::PathShape;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Home,
    Timer,
    Settings,
    Refresh,
    Info,
    Play,
    Power,
    Check,
    Download,
    Folder,
    Trash,
    Gamepad,
    Volume,
    Wrench,
    ExternalLink,
    FileText,
}

/// Renders a Lucide icon centered in the given rect
pub fn paint_icon(painter: &Painter, icon: Icon, rect: Rect, color: Color32, stroke_width: f32) {
    let center = rect.center();
    let size = rect.width().min(rect.height());
    let s = size / 24.0;
    let stroke = Stroke::new(stroke_width, color);

    let p = |x: f32, y: f32| -> Pos2 { egui::pos2(center.x + x * s, center.y + y * s) };

    match icon {
        Icon::Home => {
            // Roof peak -> left eaves -> right eaves
            let roof = vec![p(-9.0, -1.0), p(0.0, -9.0), p(9.0, -1.0)];
            painter.add(PathShape::line(roof, stroke));

            // House walls & base
            let walls = vec![p(-7.0, -1.0), p(-7.0, 8.5), p(7.0, 8.5), p(7.0, -1.0)];
            painter.add(PathShape::line(walls, stroke));

            // Centered door
            let door = vec![p(-2.5, 8.5), p(-2.5, 2.5), p(2.5, 2.5), p(2.5, 8.5)];
            painter.add(PathShape::line(door, stroke));
        }

        Icon::Timer => {
            // Watch body
            painter.circle_stroke(p(0.0, 1.5), 8.0 * s, stroke);

            // Top crown & button
            painter.line_segment([p(0.0, -6.5), p(0.0, -9.5)], stroke);
            painter.line_segment([p(-3.0, -9.5), p(3.0, -9.5)], stroke);

            // Clock hands (pointing to ~12:15)
            painter.line_segment([p(0.0, 1.5), p(0.0, -3.5)], stroke);
            painter.line_segment([p(0.0, 1.5), p(3.5, 1.5)], stroke);
        }

        Icon::Settings => {
            // Modern Lucide Sliders / Controls (cleanest at 16-24px)
            // Top track & thumb
            painter.line_segment([p(-9.0, -5.5), p(9.0, -5.5)], stroke);
            painter.circle_filled(p(-3.0, -5.5), 2.4 * s, color);

            // Middle track & thumb
            painter.line_segment([p(-9.0, 0.5), p(9.0, 0.5)], stroke);
            painter.circle_filled(p(3.5, 0.5), 2.4 * s, color);

            // Bottom track & thumb
            painter.line_segment([p(-9.0, 6.5), p(9.0, 6.5)], stroke);
            painter.circle_filled(p(-1.0, 6.5), 2.4 * s, color);
        }

        Icon::Refresh => {
            // 270-degree arc simulation using smooth segments
            let mut arc_pts = Vec::with_capacity(12);
            let r = 7.0 * s;
            let center_arc = p(0.0, 0.0);
            for i in 0..10 {
                let angle = std::f32::consts::PI * (-0.75 + 1.5 * (i as f32 / 9.0));
                arc_pts.push(egui::pos2(
                    center_arc.x + r * angle.cos(),
                    center_arc.y + r * angle.sin(),
                ));
            }
            painter.add(PathShape::line(arc_pts, stroke));

            // Arrow head at top end
            let arrow_tip = p(0.0, -7.0);
            painter.line_segment([arrow_tip, p(3.5, -7.0)], stroke);
            painter.line_segment([arrow_tip, p(0.0, -3.5)], stroke);
        }

        Icon::Info => {
            // Circular container
            painter.circle_stroke(center, 8.5 * s, stroke);
            // Info dot
            painter.circle_filled(p(0.0, -3.5), 1.2 * s, color);
            // Info stem
            painter.line_segment([p(0.0, -1.0), p(0.0, 4.5)], stroke);
        }

        Icon::Play => {
            let pts = vec![p(-4.0, -6.5), p(6.5, 0.0), p(-4.0, 6.5)];
            painter.add(PathShape::closed_line(pts, stroke));
        }

        Icon::Power => {
            // Top vertical pin
            painter.line_segment([p(0.0, -8.5), p(0.0, -1.0)], stroke);

            // Open arc
            let mut arc_pts = Vec::with_capacity(10);
            let r = 7.0 * s;
            for i in 0..10 {
                let angle = std::f32::consts::PI * (-0.25 + 1.5 * (i as f32 / 9.0));
                arc_pts.push(egui::pos2(
                    center.x + r * angle.cos(),
                    center.y + r * angle.sin(),
                ));
            }
            painter.add(PathShape::line(arc_pts, stroke));
        }

        Icon::Check => {
            let check = vec![p(-6.0, 0.5), p(-1.5, 5.0), p(6.5, -4.5)];
            painter.add(PathShape::line(check, stroke));
        }

        Icon::Download => {
            // Down arrow
            painter.line_segment([p(0.0, -6.5), p(0.0, 3.0)], stroke);
            painter.line_segment([p(-3.5, -0.5), p(0.0, 3.0)], stroke);
            painter.line_segment([p(3.5, -0.5), p(0.0, 3.0)], stroke);

            // Tray
            let tray = vec![p(-7.0, 4.5), p(-7.0, 7.5), p(7.0, 7.5), p(7.0, 4.5)];
            painter.add(PathShape::line(tray, stroke));
        }

        Icon::Folder => {
            let tab = vec![
                p(-8.0, 7.0),
                p(-8.0, -4.5),
                p(-3.0, -4.5),
                p(-1.0, -2.5),
                p(8.0, -2.5),
                p(8.0, 7.0),
            ];
            painter.add(PathShape::closed_line(tab, stroke));
        }

        Icon::Trash => {
            // Lid & handle
            painter.line_segment([p(-7.5, -4.5), p(7.5, -4.5)], stroke);
            painter.line_segment([p(-2.5, -4.5), p(-2.5, -7.0)], stroke);
            painter.line_segment([p(-2.5, -7.0), p(2.5, -7.0)], stroke);
            painter.line_segment([p(2.5, -7.0), p(2.5, -4.5)], stroke);

            // Bin outline
            let bin = vec![p(-5.5, -4.5), p(-4.5, 7.5), p(4.5, 7.5), p(5.5, -4.5)];
            painter.add(PathShape::line(bin, stroke));

            // Inner ribs
            painter.line_segment([p(-1.8, -1.5), p(-1.8, 4.5)], stroke);
            painter.line_segment([p(1.8, -1.5), p(1.8, 4.5)], stroke);
        }

        Icon::Gamepad => {
            // Gamepad body
            let body = Rect::from_center_size(p(0.0, 0.5), vec2(17.0 * s, 11.0 * s));
            painter.rect_stroke(body, 3.0 * s, stroke);

            // D-pad plus
            painter.line_segment([p(-5.0, -1.5), p(-5.0, 2.5)], stroke);
            painter.line_segment([p(-7.0, 0.5), p(-3.0, 0.5)], stroke);

            // Action dots
            painter.circle_filled(p(3.5, -0.5), 1.0 * s, color);
            painter.circle_filled(p(5.5, 1.5), 1.0 * s, color);
        }

        Icon::Volume => {
            // Speaker cone
            let cone = vec![
                p(-6.0, -3.0),
                p(-3.0, -3.0),
                p(1.5, -7.0),
                p(1.5, 7.0),
                p(-3.0, 3.0),
                p(-6.0, 3.0),
            ];
            painter.add(PathShape::closed_line(cone, stroke));

            // Sound wave
            let wave = vec![p(4.5, -4.0), p(6.5, 0.0), p(4.5, 4.0)];
            painter.add(PathShape::line(wave, stroke));
        }

        Icon::Wrench => {
            // Handle
            painter.line_segment([p(-6.5, 6.5), p(1.5, -1.5)], stroke);

            // Open jaw at top-right
            let head = vec![
                p(1.5, -1.5),
                p(3.0, -5.5),
                p(1.0, -6.5),
                p(4.5, -7.5),
                p(7.5, -4.5),
                p(6.5, -1.0),
                p(5.5, -3.0),
                p(1.5, -1.5),
            ];
            painter.add(PathShape::line(head, stroke));
        }

        Icon::ExternalLink => {
            // Cutout box
            let box_pts = vec![
                p(1.5, -4.5),
                p(-6.5, -4.5),
                p(-6.5, 6.5),
                p(4.5, 6.5),
                p(4.5, -1.5),
            ];
            painter.add(PathShape::line(box_pts, stroke));

            // Diagonal arrow
            painter.line_segment([p(-0.5, 0.5), p(6.5, -6.5)], stroke);
            painter.line_segment([p(2.5, -6.5), p(6.5, -6.5)], stroke);
            painter.line_segment([p(6.5, -6.5), p(6.5, -2.5)], stroke);
        }

        Icon::FileText => {
            // Document outline
            let doc = vec![
                p(-5.5, -7.5),
                p(2.0, -7.5),
                p(6.5, -3.0),
                p(6.5, 7.5),
                p(-5.5, 7.5),
            ];
            painter.add(PathShape::closed_line(doc, stroke));
            // Corner fold
            painter.line_segment([p(2.0, -7.5), p(2.0, -3.0)], stroke);
            painter.line_segment([p(2.0, -3.0), p(6.5, -3.0)], stroke);
            // Text lines
            painter.line_segment([p(-3.0, 0.0), p(3.5, 0.0)], stroke);
            painter.line_segment([p(-3.0, 3.5), p(1.5, 3.5)], stroke);
        }
    }
}
