use bevy::prelude::*;

use super::{Collider, Velocity};

#[derive(Component, Default)]
#[require(Collider)]
#[require(Velocity)]
pub struct Actor;
