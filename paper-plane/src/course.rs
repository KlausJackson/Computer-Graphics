//! The race track: gates to fly through in order, and the smooth line that connects them.

use engine::glam::Vec3;

pub const GATE_RADIUS: f32 = 3.1;

/// The loop, chosen to pass over the desk, through the book arch and around the fan.
const GATES: [Vec3; 16] = [
    Vec3::new(4.0, 13.0, 29.0),
    Vec3::new(28.0, 14.0, 26.0),
    Vec3::new(37.0, 16.0, 6.0),
    Vec3::new(33.0, 19.5, -18.0),
    Vec3::new(17.0, 20.0, -30.0),
    Vec3::new(-8.0, 13.0, -34.0),
    Vec3::new(-28.0, 12.0, -34.0),
    Vec3::new(-35.5, 11.0, -21.0),
    Vec3::new(-27.0, 7.5, -9.0),
    Vec3::new(-8.0, 5.3, -7.0),
    Vec3::new(10.0, 6.5, -9.0),
    Vec3::new(22.0, 12.0, 2.0),
    Vec3::new(4.0, 20.0, 12.0),
    Vec3::new(-22.0, 19.0, 7.0),
    Vec3::new(-34.5, 16.0, 19.0),
    Vec3::new(-22.0, 14.0, 31.0),
];

const SAMPLES_PER_GATE: usize = 16;

#[derive(Clone, Copy, Debug)]
pub struct Gate {
    pub position: Vec3,
    /// Direction in which it has to be crossed.
    pub direction: Vec3,
}

pub struct Course {
    pub gates: Vec<Gate>,
    /// Closed racing line; gate `i` is at sample `i * SAMPLES_PER_GATE`.
    line: Vec<Vec3>,
}

impl Course {
    pub fn new() -> Self {
        let count = GATES.len();
        let line: Vec<Vec3> = (0..count * SAMPLES_PER_GATE)
            .map(|i| {
                let gate = |offset: usize| GATES[(i / SAMPLES_PER_GATE + count + offset - 1) % count];
                let t = (i % SAMPLES_PER_GATE) as f32 / SAMPLES_PER_GATE as f32;
                catmull_rom([gate(0), gate(1), gate(2), gate(3)], t)
            })
            .collect();
        let gates = (0..count)
            .map(|i| {
                let at = i * SAMPLES_PER_GATE;
                let direction = line[at + 1] - line[(at + line.len() - 1) % line.len()];
                Gate { position: GATES[i], direction: direction.normalize() }
            })
            .collect();
        Self { gates, line }
    }

    /// Point on the racing line about `distance` ahead of `position`, on the way to gate `next`.
    pub fn ahead(&self, position: Vec3, next: usize, distance: f32) -> Vec3 {
        let end = next * SAMPLES_PER_GATE + self.line.len();
        let sample = |i: usize| self.line[i % self.line.len()];
        let nearest = (end - SAMPLES_PER_GATE..=end)
            .min_by(|&a, &b| {
                sample(a).distance_squared(position).total_cmp(&sample(b).distance_squared(position))
            })
            .expect("the range is not empty");
        let mut left = distance;
        let mut index = nearest;
        while left > 0.0 {
            left -= sample(index).distance(sample(index + 1));
            index += 1;
        }
        sample(index)
    }

    /// Places for the stars that refill the boost: halfway between every other pair of gates.
    pub fn star_positions(&self) -> Vec<Vec3> {
        (0..self.gates.len())
            .step_by(2)
            .map(|i| self.line[i * SAMPLES_PER_GATE + SAMPLES_PER_GATE / 2])
            .collect()
    }
}

impl Gate {
    /// Negative in front of the ring, positive once past it.
    pub fn side(&self, p: Vec3) -> f32 {
        (p - self.position).dot(self.direction)
    }

    /// Whether moving from `a` to `b` went through the ring the right way.
    pub fn is_crossed(&self, a: Vec3, b: Vec3) -> bool {
        let (before, after) = (self.side(a), self.side(b));
        if before >= 0.0 || after < 0.0 {
            return false;
        }
        a.lerp(b, before / (before - after)).distance(self.position) < GATE_RADIUS
    }
}

fn catmull_rom([a, b, c, d]: [Vec3; 4], t: f32) -> Vec3 {
    let (t2, t3) = (t * t, t * t * t);
    0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (3.0 * b - a - 3.0 * c + d) * t3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room::Room;

    #[test]
    fn nothing_blocks_the_racing_line() {
        let (course, room) = (Course::new(), Room::new());
        for (i, &p) in course.line.iter().enumerate() {
            let gap = room.level.world.distance(p);
            assert!(gap > 1.5, "{gap} after gate {} at {p}", i / SAMPLES_PER_GATE);
        }
        for gate in &course.gates {
            assert!(room.level.world.distance(gate.position) > GATE_RADIUS, "gate at {}", gate.position);
        }
    }

    #[test]
    fn gates_count_only_in_the_right_direction() {
        let gate = Gate { position: Vec3::ZERO, direction: Vec3::X };
        assert!(gate.is_crossed(Vec3::NEG_X, Vec3::X));
        assert!(!gate.is_crossed(Vec3::X, Vec3::NEG_X));
        let aside = Vec3::Y * (GATE_RADIUS + 0.1);
        assert!(!gate.is_crossed(Vec3::NEG_X + aside, Vec3::X + aside));
    }
}
