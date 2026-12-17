use bevy::prelude::*;
use bevy::sprite::Anchor;

use super::{Bullet, Player, PlayerID};
use crate::rcade::PlayerController;

#[derive(Component, Default)]
#[require(Sprite::from_color(Color::WHITE, Gun::SIZE))]
#[require(Anchor::CENTER)]
pub struct Gun {
    pub rotation: f32,
}

impl Gun {
    pub const SIZE: Vec2 = Vec2::new(5.0, 2.0);
    pub const ORBIT_RADIUS: f32 = 8.0;

    pub fn update(&mut self, control: &PlayerController, transform: &mut Transform) {
        self.rotation += control.spinner.delta;

        transform.translation = self.local_position().extend(1.0);
        transform.rotation = Quat::from_rotation_z(self.rotation);
    }

    pub fn local_position(&self) -> Vec2 {
        let player_center = Vec2::new(Player::WIDTH as f32, Player::HEIGHT as f32) / 2.0;
        player_center + Vec2::from_angle(self.rotation) * Gun::ORBIT_RADIUS
    }

    pub fn fire(&self, commands: &mut Commands, id: PlayerID, transform: &mut Transform) {
        commands.spawn(Bullet::entity(id, Vec2::new(transform), self.rotation));
    }
}
