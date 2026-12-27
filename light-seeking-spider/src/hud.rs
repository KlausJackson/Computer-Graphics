//! Health, silk, visibility and the menus.

use engine::{
    egui::{pos2, vec2, Align2, Color32, Rect, Stroke},
    gfx::Camera,
    glam::Vec3,
    hud::Hud,
};

use crate::{
    bots::Mode,
    game::{can_zip, Hunt, Outcome, Screen},
    room::VENT,
    spider::{MAX_HEALTH, MAX_SILK},
};

const RED: Color32 = Color32::from_rgb(230, 60, 50);
const AMBER: Color32 = Color32::from_rgb(255, 190, 70);
const PALE: Color32 = Color32::from_rgb(215, 225, 235);
const GREEN: Color32 = Color32::from_rgb(120, 220, 130);

const CONTROLS: [&str; 6] = [
    "WASD  crawl on floor, walls and ceiling        Shift  sprint (noisy)",
    "Space  jump where you look        Right click  zip along a thread",
    "Left click  shoot a web, then touch the wrapped hunter to destroy it",
    "Stay close to a lamp to drain it. Shadows hide you; torches do not.",
    "Drain all four, then leave through the vent in the ceiling.",
    "Click to start        F11  fullscreen        Esc  quit",
];

pub fn draw(hud: &Hud, hunt: &Hunt, screen: Screen, camera: &Camera) {
    match screen {
        Screen::Title => {
            hud.menu("LIGHT SEEKING SPIDER", PALE, "Drink the light. Fear the lights that move.", &CONTROLS);
        }
        Screen::Playing => draw_play(hud, hunt, camera),
        Screen::Paused => {
            hud.menu("PAUSED", PALE, "Click to continue", &["R  restart level        Q  quit"]);
        }
        Screen::Over => draw_result(hud, hunt),
    }
}

fn draw_result(hud: &Hud, hunt: &Hunt) {
    let stats = &hunt.stats;
    let summary = format!(
        "Level {}     time {:.0} s     hunters destroyed {}     times spotted {}",
        hunt.level_number, stats.seconds, stats.destroyed, stats.times_spotted
    );
    if hunt.outcome == Outcome::Escaped {
        hud.menu("ESCAPED", GREEN, &summary, &["Enter  next level        Esc  quit"]);
    } else {
        hud.menu("SQUASHED", RED, &summary, &["Enter  try again        Esc  quit"]);
    }
}

fn draw_play(hud: &Hud, hunt: &Hunt, camera: &Camera) {
    if hunt.pain > 0.02 {
        hud.tint(Color32::from_rgba_unmultiplied(190, 20, 10, (hunt.pain * 90.0) as u8));
    }
    draw_bot_markers(hud, hunt, camera);
    draw_bars(hud, hunt);
    draw_visibility(hud, hunt);
    draw_lamps(hud, hunt);
    draw_objective(hud, hunt, camera);

    let color = if can_zip(hunt) { GREEN } else { Color32::from_white_alpha(110) };
    hud.painter().circle_stroke(hud.center(), 7.0, Stroke::new(1.5, color));
    hud.painter().circle_filled(hud.center(), 1.5, color);
}

/// A growing "?" over suspicious hunters, "!" over chasing ones.
fn draw_bot_markers(hud: &Hud, hunt: &Hunt, camera: &Camera) {
    for bot in &hunt.bots {
        let (mark, color) = match bot.mode {
            Mode::Chase { .. } => ("!", RED),
            Mode::Search { .. } => ("?", AMBER),
            Mode::Webbed { .. } => ("POUNCE", GREEN),
            Mode::Patrol if bot.suspicion > 0.05 => ("?", PALE.gamma_multiply(0.3 + bot.suspicion)),
            Mode::Patrol => continue,
        };
        if let Some(at) = hud.project(camera, bot.position + Vec3::Y * 1.3) {
            let size = if mark == "POUNCE" { 17.0 } else { 30.0 };
            hud.text(at, Align2::CENTER_BOTTOM, size, color, mark);
        }
    }
}

fn draw_bars(hud: &Hud, hunt: &Hunt) {
    let bottom = hud.screen.max.y;
    let bar = |row: f32| Rect::from_min_size(pos2(96.0, bottom - 72.0 + row * 24.0), vec2(230.0, 14.0));
    for (row, name, value, color) in [
        (0.0, "HEALTH", hunt.spider.health / MAX_HEALTH, RED),
        (1.0, "SILK", hunt.spider.silk / MAX_SILK, PALE),
    ] {
        let rect = bar(row);
        hud.text(rect.left_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, 14.0, PALE, name);
        hud.bar(rect, value, color);
    }
}

/// An eye that opens as the spider gets easier to see.
fn draw_visibility(hud: &Hud, hunt: &Hunt) {
    let at = pos2(hud.center().x, hud.screen.max.y - 56.0);
    let hunted = hunt.bots.iter().any(|bot| bot.is_chasing());
    let (label, color) = match hunt.exposure {
        _ if hunted => ("HUNTED", RED),
        e if e > 0.6 => ("EXPOSED", AMBER),
        e if e > 0.3 => ("DIM", PALE),
        _ => ("HIDDEN", GREEN),
    };
    let (width, opening) = (30.0, 2.0 + 14.0 * hunt.exposure);
    let lid = |sign: f32| {
        (0..=16)
            .map(|i| {
                let x = i as f32 / 8.0 - 1.0;
                at + vec2(x * width, sign * opening * (1.0 - x * x))
            })
            .collect()
    };
    let stroke = Stroke::new(2.0, color);
    hud.painter().line(lid(1.0), stroke);
    hud.painter().line(lid(-1.0), stroke);
    hud.painter().circle_filled(at, opening * 0.55, color);
    hud.text(at + vec2(0.0, 28.0), Align2::CENTER_CENTER, 14.0, color, label);
}

fn draw_lamps(hud: &Hud, hunt: &Hunt) {
    let right = hud.screen.max.x;
    hud.text(
        pos2(right - 24.0, 62.0),
        Align2::RIGHT_CENTER,
        15.0,
        PALE,
        format!("LEVEL {}     HUNTERS {}", hunt.level_number, hunt.bots.len()),
    );
    for (i, lamp) in hunt.lamps.iter().enumerate() {
        let at = pos2(right - 36.0 - 34.0 * (3 - i) as f32, 32.0);
        let [r, g, b] = (lamp.color.max(Vec3::splat(0.12)) * 255.0).to_array().map(|c| c as u8);
        let color = Color32::from_rgb(r, g, b);
        hud.painter().circle_filled(at, 11.0, Color32::from_black_alpha(150));
        hud.painter().circle_filled(at, 9.0 * lamp.energy, color);
        hud.painter().circle_stroke(at, 11.0, Stroke::new(1.5, color));
    }
}

fn draw_objective(hud: &Hud, hunt: &Hunt, camera: &Camera) {
    let at = pos2(hud.center().x, 36.0);
    if let Some(index) = hunt.feeding {
        hud.text(at, Align2::CENTER_CENTER, 20.0, AMBER, "DRAINING");
        let rect = Rect::from_center_size(at + vec2(0.0, 24.0), vec2(220.0, 10.0));
        hud.bar(rect, 1.0 - hunt.lamps[index].energy, AMBER);
        return;
    }
    if !hunt.vent_is_open() {
        let text = format!("Drain the lamps: {} left", hunt.lamps_left());
        hud.text(at, Align2::CENTER_CENTER, 18.0, PALE, text);
        return;
    }
    hud.text(at, Align2::CENTER_CENTER, 20.0, GREEN, "The vent is open. Get out!");
    if let Some(at) = hud.project(camera, VENT) {
        let distance = hunt.spider.position.distance(VENT);
        hud.text(at, Align2::CENTER_CENTER, 16.0, GREEN, format!("VENT {distance:.0} m"));
    }
}
