//! Plays the game by itself: for the title screen, `--autoplay` and the tests.

use engine::{glam::Vec3, sdf::World};

use crate::{
    bots::Bot,
    lamps::Lamp,
    room::VENT,
    spider::{Controls, Spider, WEB_COST},
};

const WEB_RANGE: f32 = 13.0;

#[derive(Default)]
pub struct Autopilot {
    web_cooldown: f32,
    stuck_seconds: f32,
    best_distance: f32,
}

impl Autopilot {
    pub fn controls(
        &mut self,
        spider: &Spider,
        lamps: &[Lamp],
        bots: &[Bot],
        world: &World,
        dt: f32,
    ) -> Controls {
        let goal = lamps
            .iter()
            .filter(|lamp| lamp.is_lit())
            .map(|lamp| lamp.position)
            .min_by(|a, b| a.distance(spider.position).total_cmp(&b.distance(spider.position)))
            .unwrap_or(VENT);
        let offset = goal - spider.position;

        let mut controls = Controls { walk: offset.normalize_or_zero(), sprint: true, ..Default::default() };
        if self.is_stuck(offset.length(), dt) {
            controls.jump = Some(offset.normalize_or(Vec3::Y));
        }
        self.web_cooldown -= dt;
        if self.web_cooldown <= 0.0 && spider.silk > WEB_COST {
            controls.web = nearest_threat(spider, bots, world).map(|bot| {
                self.web_cooldown = 1.2;
                (bot.position - spider.position).normalize_or(spider.forward)
            });
        }
        controls
    }

    /// True once the spider has made no progress for a while.
    fn is_stuck(&mut self, distance: f32, dt: f32) -> bool {
        let new_goal = distance > self.best_distance + 6.0;
        if new_goal || distance < self.best_distance - 0.3 || distance < 3.0 {
            self.best_distance = distance;
            self.stuck_seconds = 0.0;
        }
        self.stuck_seconds += dt;
        let stuck = self.stuck_seconds > 2.0;
        if stuck {
            self.stuck_seconds = 0.0;
        }
        stuck
    }
}

fn nearest_threat<'a>(spider: &Spider, bots: &'a [Bot], world: &World) -> Option<&'a Bot> {
    let distance = |bot: &Bot| bot.position.distance(spider.position);
    bots.iter()
        .filter(|bot| !bot.is_webbed() && distance(bot) < WEB_RANGE)
        .filter(|bot| world.line_of_sight(spider.position, bot.position))
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
}
