use bevy::prelude::*;
use bevy::sprite::Anchor;

use super::{Actor, Collider, Gun, Map, Velocity};
use crate::rcade::PlayerController;

#[derive(Component)]
#[require(Sprite::from_color(Color::srgb(0.4, 0.9, 0.7), Vec2::ZERO))]
#[require(Anchor::BOTTOM_LEFT)]
#[require(Actor)]
pub struct Player {
    pub jump_hold_frames: u8,
    pub hitstop_frames: u8,
}

impl Player {
    pub const WIDTH: i32 = 8;
    pub const HEIGHT: i32 = 11;
    const RUN_MAX: f32 = 90.0;
    const RUN_ACCEL: f32 = 1000.0;
    const AIR_ACCEL: f32 = 650.0;
    const GRAVITY: f32 = -900.0;
    const FALL_MAX: f32 = -160.0;
    const FALL_FAST_MAX: f32 = -240.0;
    const JUMP: f32 = 105.0;
    const JUMP_H_BOOST: f32 = 40.0;
    const JUMP_HOLD_DURATION: u8 = 12;

    pub fn entity(id: PlayerID, map: &Map) -> impl Bundle {
        let spawn = match id {
            PlayerID::A => map.spawn_a,
            PlayerID::B => map.spawn_b,
        };
        let color = match id {
            PlayerID::A => Color::srgb(0.4, 0.9, 0.7),
            PlayerID::B => Color::srgb(0.4, 0.7, 0.9),
        };

        (
            Self { jump_hold_frames: 0, hitstop_frames: 0 },
            id,
            Collider {
                bounds: IRect {
                    min: spawn,
                    max: spawn + IVec2::new(Player::WIDTH, Player::HEIGHT),
                },
                remain: Vec2::ZERO,
                grounded: false,
            },
            Sprite::from_color(color, Vec2::ZERO),
            children![(Gun::default(), id)],
        )
    }

    pub fn update(&mut self, commands: &Commands, id: &PlayerID, control: &PlayerController, velocity: &mut Velocity, collider: &Collider, gun: &Gun, time: &Res<Time>) {
        let stick = control.stick;
        velocity.x = Velocity::approach(velocity.x, stick.x * Player::RUN_MAX, Player::accel(collider.grounded) * time.delta_secs());
        velocity.y = if collider.grounded { 0.0 } else { (velocity.y + (Player::GRAVITY * time.delta_secs())).max(Player::max_fall(stick)) };

        self.update_jump(stick, collider.grounded, velocity);

        if control.a.just_pressed {
            gun.fire(&mut commands, , *id);
        }
    }

    fn update_jump(&mut self, stick: Vec2, grounded: bool, velocity: &mut Velocity) {
        if stick.y > 0.0 {
            if grounded {
                velocity.y = Player::JUMP;
                if stick.x != 0.0 {
                    velocity.x += stick.x.signum() * Player::JUMP_H_BOOST;
                }
                self.jump_hold_frames = Player::JUMP_HOLD_DURATION;
            }
            if self.jump_hold_frames > 0 {
                velocity.y = Player::JUMP;
                self.jump_hold_frames -= 1;
            }
        } else {
            self.jump_hold_frames = 0;
        }
    }

    fn accel(grounded: bool) -> f32 {
        if grounded { Player::RUN_ACCEL } else { Player::AIR_ACCEL }
    }

    fn max_fall(stick: Vec2) -> f32 {
        if stick.y < 0.0 { Player::FALL_FAST_MAX } else { Player::FALL_MAX }
    }
}

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlayerID { A, B }
