use bevy::prelude::*;
use bevy::sprite::Anchor;

use super::{Actor, Collider, PlayerID, Velocity};

#[derive(Component)]
#[require(Sprite::from_color(Color::srgb(0.9, 0.4, 0.6), Vec2::ZERO))]
#[require(Anchor::BOTTOM_LEFT)]
#[require(Actor)]
pub struct Bullet {
    pub lifetime: u8,
}

impl Bullet {
    const SIZE: i32 = 2;
    const SPEED: f32 = 240.0;

    pub fn entity(id: PlayerID, origin: Vec2, angle: f32) -> impl Bundle {
        let min = origin.round().as_ivec2() - IVec2::splat(Bullet::SIZE / 2);

        (
            Self { lifetime: 0 },
            id,
            Collider {
                bounds: IRect {
                    min,
                    max: min + IVec2::splat(Bullet::SIZE),
                },
                remain: Vec2::ZERO,
                grounded: false,
            },
            Velocity(Vec2::from_angle(angle) * Bullet::SPEED),
        )
    }

    pub fn update(&mut self) {
        self.lifetime += 1;


    }
}
