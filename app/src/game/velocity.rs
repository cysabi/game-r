use bevy::prelude::*;

#[derive(Component, Default, Deref, DerefMut)]
pub struct Velocity(pub Vec2);

impl Velocity {
    pub fn approach(from: f32, to: f32, delta: f32) -> f32 {
        from + (to - from).clamp(-delta, delta)
    }
}
