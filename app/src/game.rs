use bevy::prelude::*;
use parry2d::shape::{Ball, Cuboid, SharedShape};

use crate::{
    haptics::{self, Haptics},
    physics::{self, Body, Collider, Surface},
};

pub const SCREEN_WIDTH: f32 = 336.0;
pub const SCREEN_HEIGHT: f32 = 262.0;

pub struct Game;

impl Plugin for Game {
    fn build(&self, app: &mut App) {
        app.insert_resource(Time::<Fixed>::from_hz(60.0))
            .add_systems(Startup, setup)
            .add_systems(FixedUpdate, (physics::step, haptics::snap_to_ground).chain());
    }
}

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlayerID {
    A,
    B,
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    // Camera at the origin: world (0, 0) is the middle of the screen.
    commands.spawn(Camera2d);

    let ground = materials.add(Color::srgb(0.35, 0.35, 0.45));

    // Circle in the middle.
    let radius = 40.0;
    commands.spawn((
        Mesh2d(meshes.add(Circle::new(radius))),
        MeshMaterial2d(ground.clone()),
        Transform::default(),
        Collider(SharedShape::new(Ball::new(radius))),
        Surface { bounce: 0.0 },
    ));

    // Walls around the edges.
    let t = 8.0;
    let (hw, hh) = (SCREEN_WIDTH / 2.0, SCREEN_HEIGHT / 2.0);
    let walls = [
        (Vec2::new(0.0, hh - t / 2.0), Vec2::new(SCREEN_WIDTH, t)),
        (Vec2::new(0.0, -hh + t / 2.0), Vec2::new(SCREEN_WIDTH, t)),
        (Vec2::new(-hw + t / 2.0, 0.0), Vec2::new(t, SCREEN_HEIGHT)),
        (Vec2::new(hw - t / 2.0, 0.0), Vec2::new(t, SCREEN_HEIGHT)),
    ];
    for (pos, size) in walls {
        commands.spawn((
            Mesh2d(meshes.add(Rectangle::from_size(size))),
            MeshMaterial2d(ground.clone()),
            Transform::from_translation(pos.extend(0.0)),
            Collider(SharedShape::new(Cuboid::new(size / 2.0))),
            Surface { bounce: 0.0 },
        ));
    }

    // Player: a half capsule. Round top, then straight sides down to a flat
    // floor as wide as the circle, so it stands flat on the ground.
    let outline = player_outline(PLAYER_RADIUS);
    commands.spawn((
        PlayerID::A,
        Body::default(),
        Haptics::default(),
        Mesh2d(meshes.add(ConvexPolygon::new(outline.clone()).expect("convex"))),
        MeshMaterial2d(materials.add(Color::srgb(0.4, 0.9, 0.7))),
        Transform::from_xyz(0.0, 80.0, 1.0),
        Collider(SharedShape::convex_polyline(outline).expect("convex")),
    ));
}

const PLAYER_RADIUS: f32 = 6.0;
/// Segments in the round top.
const ARC_SEGMENTS: usize = 12;

/// Counter-clockwise: bottom-right corner, the top semicircle from right to
/// left, bottom-left corner. Centered on the circle's center.
fn player_outline(r: f32) -> Vec<Vec2> {
    let arc = (0..=ARC_SEGMENTS)
        .map(|i| Vec2::from_angle(std::f32::consts::PI * i as f32 / ARC_SEGMENTS as f32) * r);
    std::iter::once(Vec2::new(r, -r))
        .chain(arc)
        .chain(std::iter::once(Vec2::new(-r, -r)))
        .collect()
}
