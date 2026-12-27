//! 2D overlay. The virtual screen is always 720 units high, whatever the window size.

use std::sync::Arc;

use egui::{pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Stroke};
use glam::Vec3;

use crate::gfx::Camera;

pub const HEIGHT: f32 = 720.0;

pub struct Hud {
    painter: egui::Painter,
    pub screen: Rect,
}

impl Hud {
    pub fn painter(&self) -> &egui::Painter {
        &self.painter
    }

    pub fn center(&self) -> Pos2 {
        self.screen.center()
    }

    /// Screen position of a point in the scene, if it is in front of the camera.
    pub fn project(&self, camera: &Camera, point: Vec3) -> Option<Pos2> {
        let clip = camera.view_projection(self.screen.aspect_ratio()) * point.extend(1.0);
        let ndc = vec2(clip.x, -clip.y) / clip.w;
        (clip.w > 0.0).then(|| self.center() + ndc * self.screen.size() * 0.5)
    }

    /// Text with a soft drop shadow, so that it stays readable over the scene.
    pub fn text(&self, at: Pos2, align: Align2, size: f32, color: Color32, text: impl ToString) {
        let text = text.to_string();
        let shadow = Color32::from_black_alpha((color.a() as f32 * 0.7) as u8);
        let font = FontId::proportional(size);
        let offset = vec2(1.0, 1.0) * (size / 18.0).max(1.0);
        self.painter.text(at + offset, align, &text, font.clone(), shadow);
        self.painter.text(at, align, &text, font, color);
    }

    pub fn bar(&self, rect: Rect, fraction: f32, color: Color32) {
        self.painter.rect_filled(rect, 3.0, Color32::from_black_alpha(150));
        let mut filled = rect.shrink(2.0);
        filled.set_width(filled.width() * fraction.clamp(0.0, 1.0));
        self.painter.rect_filled(filled, 2.0, color);
    }

    pub fn tint(&self, color: Color32) {
        self.painter.rect_filled(self.screen, 0.0, color);
    }

    pub fn arrow(&self, tip: Pos2, direction: egui::Vec2, size: f32, color: Color32) {
        let side = vec2(-direction.y, direction.x) * size * 0.6;
        let base = tip - direction * size;
        let points = vec![tip, base + side, base - side];
        self.painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
    }

    /// Title, a subtitle and one line per entry, centred over a darkened scene.
    pub fn menu(&self, title: &str, color: Color32, subtitle: &str, lines: &[&str]) {
        self.tint(Color32::from_black_alpha(130));
        let top = self.center() - vec2(0.0, 40.0 + 14.0 * lines.len() as f32);
        self.text(top - vec2(0.0, 60.0), Align2::CENTER_CENTER, 68.0, color, title);
        self.text(top, Align2::CENTER_CENTER, 22.0, Color32::from_gray(225), subtitle);
        for (i, line) in lines.iter().enumerate() {
            let at = top + vec2(0.0, 56.0 + 28.0 * i as f32);
            self.text(at, Align2::CENTER_CENTER, 18.0, Color32::from_gray(185), line);
        }
    }
}

/// Turns [`Hud`] draw calls into OpenGL ones.
pub(crate) struct HudRenderer {
    context: egui::Context,
    painter: egui_glow::Painter,
}

impl HudRenderer {
    pub fn new(gl: Arc<glow::Context>) -> anyhow::Result<Self> {
        let painter = egui_glow::Painter::new(gl, "", None, false)?;
        Ok(Self { context: egui::Context::default(), painter })
    }

    pub fn render(&mut self, size: [u32; 2], draw: impl FnOnce(&Hud)) {
        let scale = size[1] as f32 / HEIGHT;
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(size[0] as f32 / scale, HEIGHT));
        let mut input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        if let Some(viewport) = input.viewports.get_mut(&egui::ViewportId::ROOT) {
            viewport.native_pixels_per_point = Some(scale);
        }
        let mut draw = Some(draw);
        let output = self.context.run(input, |context| {
            if let Some(draw) = draw.take() {
                let painter = context.layer_painter(egui::LayerId::background());
                draw(&Hud { painter, screen });
            }
        });
        let primitives = self.context.tessellate(output.shapes, output.pixels_per_point);
        self.painter.paint_and_update_textures(
            size,
            output.pixels_per_point,
            &primitives,
            &output.textures_delta,
        );
    }

    pub fn destroy(&mut self) {
        self.painter.destroy();
    }
}
