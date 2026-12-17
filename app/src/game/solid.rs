use bevy::prelude::*;
use bevy::sprite::Anchor;

use super::Collider;

#[derive(Component)]
#[require(Sprite::from_color(Color::srgb(0.9, 0.4, 0.6), Vec2::ZERO))]
#[require(Anchor::BOTTOM_LEFT)]
#[require(Collider)]
pub struct Solid;
