//! Grid path finding for the hunters.

use std::{cmp::Reverse, collections::BinaryHeap};

use engine::{
    glam::{IVec3, Vec3},
    sdf::World,
};

const CELL: f32 = 1.25;

/// The free cells of the room for a bot of a given size.
pub struct Nav {
    origin: Vec3,
    size: IVec3,
    free: Vec<bool>,
}

impl Nav {
    /// For bots that fly anywhere with `clearance` around them.
    pub fn flying(world: &World, clearance: f32) -> Self {
        let size = ((world.max - world.min) / CELL).floor().as_ivec3();
        Self::new(world, world.min + CELL * 0.5, size, clearance)
    }

    /// For bots that drive on the floor with their centre at `height`.
    pub fn driving(world: &World, height: f32, clearance: f32) -> Self {
        let mut size = ((world.max - world.min) / CELL).floor().as_ivec3();
        size.y = 1;
        let origin = (world.min + CELL * 0.5).with_y(height);
        Self::new(world, origin, size, clearance)
    }

    fn new(world: &World, origin: Vec3, size: IVec3, clearance: f32) -> Self {
        let mut nav = Self { origin, size, free: Vec::new() };
        nav.free = (0..size.element_product())
            .map(|i| world.distance(nav.center(nav.cell(i))) > clearance)
            .collect();
        nav
    }

    pub fn random_point(&self, rng: &mut fastrand::Rng) -> Vec3 {
        loop {
            let index = rng.i32(0..self.free.len() as i32);
            if self.free[index as usize] {
                return self.center(self.cell(index));
            }
        }
    }

    /// Waypoints from `from` to the free cell nearest to `to`; empty if there is no way.
    pub fn path(&self, from: Vec3, to: Vec3) -> Vec<Vec3> {
        let (Some(start), Some(goal)) = (self.nearest_free(from), self.nearest_free(to)) else {
            return Vec::new();
        };
        let goal_cell = self.cell(goal);
        // Costs are fixed-point so that they can be ordered in the heap.
        let cost = |offset: IVec3| (offset.as_vec3().length() * 100.0) as u32;
        let mut best = vec![u32::MAX; self.free.len()];
        let mut previous = vec![-1; self.free.len()];
        let mut open = BinaryHeap::from([Reverse((0, start))]);
        best[start as usize] = 0;
        while let Some(Reverse((_, index))) = open.pop() {
            if index == goal {
                return self.trace(&previous, goal);
            }
            let cell = self.cell(index);
            for step in neighbours() {
                let Some(next) = self.index(cell + step).filter(|&n| self.free[n as usize]) else {
                    continue;
                };
                let total = best[index as usize] + cost(step);
                if total < best[next as usize] {
                    best[next as usize] = total;
                    previous[next as usize] = index;
                    open.push(Reverse((total + cost(goal_cell - self.cell(next)), next)));
                }
            }
        }
        Vec::new()
    }

    fn trace(&self, previous: &[i32], goal: i32) -> Vec<Vec3> {
        let mut path = vec![self.center(self.cell(goal))];
        let mut index = previous[goal as usize];
        while index >= 0 {
            path.push(self.center(self.cell(index)));
            index = previous[index as usize];
        }
        path.reverse();
        path
    }

    fn nearest_free(&self, point: Vec3) -> Option<i32> {
        let center = ((point - self.origin) / CELL).round().as_ivec3();
        let center = center.clamp(IVec3::ZERO, self.size - 1);
        (0..6).find_map(|radius: i32| {
            let range = || -radius..=radius;
            range()
                .flat_map(|x| range().flat_map(move |y| range().map(move |z| IVec3::new(x, y, z))))
                .filter(|offset| offset.abs().max_element() == radius)
                .filter_map(|offset| self.index(center + offset))
                .filter(|&i| self.free[i as usize])
                .min_by(|&a, &b| {
                    let distance = |i| self.center(self.cell(i)).distance_squared(point);
                    distance(a).total_cmp(&distance(b))
                })
        })
    }

    fn cell(&self, index: i32) -> IVec3 {
        let IVec3 { x, y, .. } = self.size;
        IVec3::new(index % x, index / x % y, index / (x * y))
    }

    fn index(&self, cell: IVec3) -> Option<i32> {
        let inside = cell.cmpge(IVec3::ZERO).all() && cell.cmplt(self.size).all();
        inside.then(|| cell.x + self.size.x * (cell.y + self.size.y * cell.z))
    }

    fn center(&self, cell: IVec3) -> Vec3 {
        self.origin + cell.as_vec3() * CELL
    }
}

fn neighbours() -> impl Iterator<Item = IVec3> {
    (0..27).filter(|&i| i != 13).map(|i| IVec3::new(i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room;

    #[test]
    fn paths_connect_and_avoid_furniture() {
        let world = room::build(1).world;
        let mut rng = fastrand::Rng::with_seed(2);
        for nav in [Nav::flying(&world, 0.9), Nav::driving(&world, 1.3, 1.1)] {
            for _ in 0..20 {
                let (from, to) = (nav.random_point(&mut rng), nav.random_point(&mut rng));
                let path = nav.path(from, to);
                assert_eq!(path.first(), Some(&from));
                assert_eq!(path.last(), Some(&to));
                assert!(path.iter().all(|&p| world.distance(p) > 0.85));
                assert!(path.windows(2).all(|w| w[0].distance(w[1]) < CELL * 1.8));
            }
        }
    }
}
