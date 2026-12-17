use bevy::prelude::*;

use super::{load_map, Actor, Collider, Collision, Gun, Player, PlayerID, Solid, Velocity};
use crate::rcade::Controller;

pub struct Game;

pub const SCREEN_WIDTH: u32 = 336;
pub const SCREEN_HEIGHT: u32 = 262;

impl Plugin for Game {
    fn build(&self, app: &mut App) {
        app
            .insert_resource(Time::<Fixed>::from_hz(60.0))
            // .add_observer(|collision: On<Collision>| {
            //     collision.entity
            // })
            .add_systems(Startup, setup)
            .add_systems(
                FixedUpdate,
                (
                    update_players,
                    apply_velocity,
                    set_transforms,
                    set_sprites,
                )
                    .chain(),
            );
    }
}

fn setup(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        Transform::from_xyz(SCREEN_WIDTH as f32 / 2.0, SCREEN_HEIGHT as f32 / 2.0, 0.0),
    ));

    let map = load_map();
    for bounds in &map.solids {
        commands.spawn((Solid, Collider { bounds: *bounds, remain: Vec2::ZERO, grounded: false }));
    }
    commands.spawn(Player::entity(PlayerID::A, &map));
    commands.spawn(Player::entity(PlayerID::B, &map));
}

fn update_players(
    time: Res<Time>,
    mut commands: Commands,
    controller: Res<Controller>,
    mut players: Query<(&PlayerID, &mut Player, &mut Velocity, &Collider, &Children)>,
    mut guns: Query<(&mut Gun, &mut Transform)>,
) {
    for (id, mut player, mut velocity, collider, children) in &mut players {
        let control = controller.get(*id);
        let mut iter = guns.iter_many_mut(children);
        let Some((mut gun, mut transform)) = iter.fetch_next() else { continue };

        gun.update(control, &mut transform);
        player.update(commands, id, control, &mut velocity, collider, &gun, &time);
    }
}

fn apply_velocity(
    time: Res<Time>,
    mut commands: Commands,
    mut actors: Query<(Entity, &Velocity, &mut Collider), (With<Actor>, Without<Solid>)>,
    solids: Query<(Entity, &Collider), With<Solid>>,
) {
    for (entity, velocity, mut collider) in &mut actors {
        collider.remain += **velocity * time.delta_secs();
        let mut movement = collider.remain.round().as_ivec2();
        collider.remain -= movement.as_vec2();
        let sign = movement.signum();
        let others = solids.iter().collect::<Vec<_>>();

        while movement.x != 0 {
            let mut next = *collider;
            next.translate(IVec2::new(sign.x, 0));
            if let Some(target) = next.collides(&others) {
                commands.trigger(Collision { entity, target });
                break;
            }
            collider.bounds = next.bounds;
            movement.x -= sign.x;
        }

        while movement.y != 0 {
            let mut next = *collider;
            next.translate(IVec2::new(0, sign.y));
            if let Some(target) = next.collides(&others) {
                commands.trigger(Collision { entity, target });
                break;
            }
            collider.bounds = next.bounds;
            movement.y -= sign.y;
        }

        collider.update_grounded(&others);
    }
}

fn set_transforms(mut query: Query<(&Collider, &mut Transform)>) {
    for (collider, mut transform) in &mut query {
        let pos = collider.bounds.min;
        transform.translation.x = pos.x as f32;
        transform.translation.y = pos.y as f32;
    }
}

fn set_sprites(mut query: Query<(&Collider, &mut Sprite)>) {
    for (collider, mut sprite) in &mut query {
        sprite.custom_size = Some(collider.bounds.size().as_vec2());
    }
}
