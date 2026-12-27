//! Small maths helpers that `glam` does not provide.

use glam::{Mat3, Mat4, Quat, Vec3};

/// Frame-rate independent blend factor for exponential smoothing.
pub fn damp(rate: f32, dt: f32) -> f32 {
    1.0 - (-rate * dt).exp()
}

pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Orientation whose -Z axis is `forward` and whose +Y axis is as close to `up` as possible.
pub fn look_rotation(forward: Vec3, up: Vec3) -> Quat {
    let back = -forward.normalize_or(Vec3::NEG_Z);
    let right = up.cross(back).try_normalize().unwrap_or_else(|| back.any_orthonormal_vector());
    Quat::from_mat3(&Mat3::from_cols(right, back.cross(right), back)).normalize()
}

/// Rotates the unit vector `from` towards the unit vector `to` by a fraction `t`.
pub fn slerp_dir(from: Vec3, to: Vec3, t: f32) -> Vec3 {
    let arc = Quat::from_rotation_arc(from, to);
    (Quat::IDENTITY.slerp(arc, t) * from).normalize_or(to)
}

/// Transform that maps the unit Y segment (0..1) onto `a..b`, scaling X and Z by `radius`.
pub fn segment_transform(a: Vec3, b: Vec3, radius: f32) -> Mat4 {
    let axis = b - a;
    let length = axis.length().max(1e-4);
    let rotation = Quat::from_rotation_arc(Vec3::Y, axis / length);
    Mat4::from_scale_rotation_translation(Vec3::new(radius, length, radius), rotation, a)
}

pub fn random_unit_vector(rng: &mut fastrand::Rng) -> Vec3 {
    let z = rng.f32() * 2.0 - 1.0;
    let angle = rng.f32() * std::f32::consts::TAU;
    let r = (1.0 - z * z).sqrt();
    Vec3::new(r * angle.cos(), r * angle.sin(), z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look_rotation_points_minus_z_forward() {
        for forward in [Vec3::X, Vec3::new(1.0, 2.0, -3.0).normalize(), Vec3::Y] {
            let q = look_rotation(forward, Vec3::Y);
            assert!((q * Vec3::NEG_Z).distance(forward) < 1e-4);
        }
    }

    #[test]
    fn segment_transform_hits_both_ends() {
        let (a, b) = (Vec3::new(1.0, 2.0, 3.0), Vec3::new(-2.0, 0.5, 4.0));
        let m = segment_transform(a, b, 0.3);
        assert!(m.transform_point3(Vec3::ZERO).distance(a) < 1e-4);
        assert!(m.transform_point3(Vec3::Y).distance(b) < 1e-4);
    }
}
