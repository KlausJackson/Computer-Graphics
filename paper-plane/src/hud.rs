//! Position, lap, speed, boost and the menus.

use engine::{
    egui::{pos2, vec2, Align2, Color32, Rect, Stroke},
    gfx::Camera,
    glam::Vec3,
    hud::Hud,
};

use crate::{
    flight::{MAX_CHARGES, MAX_SPEED},
    game::Screen,
    race::{Plane, Race, LAPS, PLAYER},
};

const PALE: Color32 = Color32::from_rgb(222, 228, 235);
const CYAN: Color32 = Color32::from_rgb(110, 235, 255);
const GOLD: Color32 = Color32::from_rgb(255, 200, 80);
const RED: Color32 = Color32::from_rgb(240, 80, 60);

const CONTROLS: [&str; 6] = [
    "A / D  bank left and right        W / S  climb and dive        I  invert",
    "Space  boost, refilled by golden stars        Shift  brake for tight turns        R  back to the last gate",
    "Diving gains speed. Climbing costs it, and too slow means a stall.",
    "Warm air above the heaters lifts you. Fly behind a rival to catch up.",
    "Go through the rings in order. The next one glows blue.",
    "Enter  start        F11  fullscreen        Esc  quit",
];

pub fn draw(hud: &Hud, race: &Race, screen: Screen, camera: &Camera) {
    match screen {
        Screen::Title => hud.menu("PAPER PLANE", PALE, "One sheet, three folds, three laps.", &CONTROLS),
        Screen::Racing => draw_race(hud, race, camera),
        Screen::Paused => {
            hud.menu("PAUSED", PALE, "Enter to continue", &["N  new race        Q  quit"]);
        }
        Screen::Results => draw_results(hud, race),
    }
}

pub fn clock(seconds: f32) -> String {
    let seconds = seconds.max(0.0);
    format!("{}:{:05.2}", (seconds / 60.0) as u32, seconds % 60.0)
}

fn color_of(plane: &Plane) -> Color32 {
    let [r, g, b] = (plane.color.max(Vec3::splat(0.2)) * 255.0).to_array().map(|c| c as u8);
    Color32::from_rgb(r, g, b)
}

fn ordinal(place: usize) -> &'static str {
    ["1st", "2nd", "3rd"][place]
}

fn draw_race(hud: &Hud, race: &Race, camera: &Camera) {
    let player = &race.planes[PLAYER];
    let ranking = race.ranking();
    let place = ranking.iter().position(|&i| i == PLAYER).expect("the player takes part");
    let screen = hud.screen;

    hud.text(pos2(28.0, 22.0), Align2::LEFT_TOP, 46.0, PALE, ordinal(place));
    for (row, &index) in ranking.iter().enumerate() {
        let plane = &race.planes[index];
        let at = pos2(30.0, 92.0 + 22.0 * row as f32);
        hud.text(at, Align2::LEFT_CENTER, 16.0, color_of(plane), format!("{}  {}", row + 1, plane.name));
    }

    let right = screen.max.x - 28.0;
    let lap = format!("LAP {} / {LAPS}", race.lap(player).min(LAPS));
    hud.text(pos2(right, 22.0), Align2::RIGHT_TOP, 26.0, PALE, lap);
    hud.text(pos2(right, 56.0), Align2::RIGHT_TOP, 20.0, PALE, clock(race.time));
    if let Some(best) = player.best_lap {
        let text = format!("best lap {}", clock(best));
        hud.text(pos2(right, 82.0), Align2::RIGHT_TOP, 15.0, GOLD, text);
    }

    draw_gauges(hud, player);
    draw_gate_marker(hud, race, camera);
    draw_message(hud, race);
}

fn draw_gauges(hud: &Hud, player: &Plane) {
    let bottom = hud.screen.max.y;
    let speed = Rect::from_min_size(pos2(28.0, bottom - 42.0), vec2(240.0, 14.0));
    let stalling = player.flight.is_stalling();
    let color = if stalling { RED } else { CYAN };
    hud.bar(speed, player.flight.speed / MAX_SPEED, color);
    let label = format!("{:.0} km/h", player.flight.speed * 3.6);
    hud.text(speed.left_top() - vec2(0.0, 4.0), Align2::LEFT_BOTTOM, 18.0, PALE, label);

    for i in 0..MAX_CHARGES {
        let at = pos2(hud.screen.max.x - 40.0 - 34.0 * i as f32, bottom - 36.0);
        if i < player.flight.charges {
            hud.painter().circle_filled(at, 11.0, GOLD);
        }
        hud.painter().circle_stroke(at, 12.0, Stroke::new(1.5, GOLD));
    }
    let at = pos2(hud.screen.max.x - 28.0, bottom - 58.0);
    hud.text(at, Align2::RIGHT_BOTTOM, 14.0, PALE, "BOOST");
}

/// Distance to the next gate, or an arrow at the edge of the screen when it is out of view.
fn draw_gate_marker(hud: &Hud, race: &Race, camera: &Camera) {
    let player = &race.planes[PLAYER];
    let gate = race.next_gate(player).position;
    let inner = hud.screen.shrink(60.0);
    if let Some(at) = hud.project(camera, gate).filter(|&at| inner.contains(at)) {
        let distance = gate.distance(player.flight.position);
        hud.text(at, Align2::CENTER_CENTER, 15.0, CYAN, format!("{distance:.0}"));
        return;
    }
    let offset = gate - camera.position;
    let right = camera.forward.cross(camera.up).normalize_or(Vec3::X);
    let up = right.cross(camera.forward);
    let direction = vec2(offset.dot(right), -offset.dot(up)).normalized();
    let reach = (inner.width() * 0.5 / direction.x.abs().max(1e-3))
        .min(inner.height() * 0.5 / direction.y.abs().max(1e-3));
    hud.arrow(hud.center() + direction * reach, direction, 26.0, CYAN);
}

fn draw_message(hud: &Hud, race: &Race) {
    let player = &race.planes[PLAYER];
    let at = hud.center() - vec2(0.0, 150.0);
    if race.time < 0.0 {
        let count = (-race.time).ceil().min(3.0);
        hud.text(at, Align2::CENTER_CENTER, 92.0, PALE, format!("{count:.0}"));
    } else if race.time < 1.0 {
        hud.text(at, Align2::CENTER_CENTER, 92.0, GOLD, "GO");
    } else if !player.is_flying() {
        hud.text(at, Align2::CENTER_CENTER, 44.0, RED, "CRUMPLED");
    } else if player.flight.is_stalling() {
        hud.text(at, Align2::CENTER_CENTER, 30.0, RED, "STALL: dive!");
    } else if player.drafting {
        hud.text(at, Align2::CENTER_CENTER, 20.0, CYAN, "slipstream");
    }
}

fn draw_results(hud: &Hud, race: &Race) {
    let ranking = race.ranking();
    let place = ranking.iter().position(|&i| i == PLAYER).expect("the player takes part");
    let mut lines: Vec<String> = ranking
        .iter()
        .enumerate()
        .map(|(row, &index)| {
            let plane = &race.planes[index];
            let time = plane.finish_time.map_or("still flying".to_owned(), clock);
            format!("{}   {}   {time}", ordinal(row), plane.name)
        })
        .collect();
    lines.push(String::new());
    lines.push("Enter  race again        Esc  quit".to_owned());
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();

    let best =
        race.planes[PLAYER].best_lap.map_or(String::new(), |lap| format!("Your best lap: {}", clock(lap)));
    let (title, color) = match place {
        0 => ("YOU WIN", GOLD),
        1 => ("SECOND", PALE),
        _ => ("THIRD", PALE),
    };
    hud.menu(title, color, &best, &lines);
}

#[cfg(test)]
mod tests {
    use super::clock;

    #[test]
    fn clock_formats_minutes() {
        assert_eq!(clock(75.5), "1:15.50");
        assert_eq!(clock(-1.0), "0:00.00");
    }
}
