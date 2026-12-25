use bevy::prelude::*;
use parry2d::{
    math::Pose,
    query::{self, Ray, ShapeCastOptions},
    shape::SharedShape,
};

use crate::{
    game::PlayerID,
    rcade::{Controller, PlayerController},
};

const GRAVITY: f32 = 900.0;
/// Top walking speed.
const MAX_RUN: f32 = 150.0;
/// How fast walking speed changes toward the stick's target.
const RUN_ACCEL: f32 = 2250.0;
/// How fast speed above `MAX_RUN` bleeds off while still holding that way.
const RUN_REDUCE: f32 = 400.0;
/// Air control as a fraction of ground control.
const AIR_MULT: f32 = 0.65;
/// Below this impact speed, contacts don't bounce (stops resting jitter).
const BOUNCE_THRESHOLD: f32 = 20.0;
/// Gap kept between the body and surfaces. Contacts within it still count.
const SKIN: f32 = 0.01;
/// Max hits handled per tick (e.g. floor, then wall, then done).
const MAX_SLIDES: usize = 4;
/// A hit counts as ground if its normal is within ~45° of gravity.
const GROUND_COS: f32 = 0.7;
/// Normal top speed along gravity.
const MAX_FALL: f32 = 900.0;
/// Up speed held during a jump.
const JUMP_SPEED: f32 = 200.0;
/// Max ticks a jump keeps setting up speed while held.
const JUMP_FRAMES: u8 = 4;

#[derive(Component, Clone)]
pub struct Collider(pub SharedShape);

/// Material of a static surface.
#[derive(Component, Clone, Copy)]
pub struct Surface {
    pub bounce: f32,
}

/// A dynamic body. Its angle is driven by the spinner, and gravity
/// always points toward the body's local "down".
#[derive(Component, Default)]
pub struct Body {
    pub velocity: Vec2,
    pub angle: f32,
    /// Hit the ground (relative to its own gravity) during the last step.
    pub grounded: bool,
    /// The ground's normal under the body's center (along its gravity),
    /// pointing into the surface. Only set while grounded.
    pub ground_normal: Option<Vec2>,
    pub jump: Jump,
}

/// A variable-height jump: while up is held, the up speed is set to
/// `JUMP_SPEED` for up to `JUMP_FRAMES` ticks. Releasing ends it early.
#[derive(Default, Clone, Copy)]
pub struct Jump {
    frames_left: u8,
}

impl Jump {
    /// Still pushing upward.
    pub fn active(&self) -> bool {
        self.frames_left > 0
    }

    /// Ticks of push left.
    pub fn frames_left(&self) -> u8 {
        self.frames_left
    }

    /// End the jump early (e.g. bonked a ceiling).
    pub fn cancel(&mut self) {
        self.frames_left = 0;
    }

    /// Run once per tick, before gravity.
    pub fn update(&mut self, held: bool, grounded: bool, velocity: &mut Vec2, up: Vec2) {
        if !held {
            self.frames_left = 0;
            return;
        }
        if grounded && !self.active() {
            self.frames_left = JUMP_FRAMES;
        }
        if self.active() {
            Self::apply(velocity, up);
            self.frames_left -= 1;
        }
    }

    fn apply(velocity: &mut Vec2, up: Vec2) {
        let v_up = velocity.dot(up);
        *velocity += up * (JUMP_SPEED - v_up);
    }
}

fn pose(t: &Transform) -> Pose {
    Pose::new(t.translation.truncate(), t.rotation.to_euler(EulerRot::ZYX).0)
}

pub fn step(
    time: Res<Time>,
    controller: Res<Controller>,
    mut bodies: Query<(&PlayerID, &mut Body, &mut Transform, &Collider)>,
    surfaces: Query<(&Transform, &Collider, &Surface), Without<Body>>,
) {
    let dt = time.delta_secs();

    for (id, mut body, mut transform, collider) in &mut bodies {
        let shape = collider.0.as_ref();

        // Spinner rotates the body, and with it, gravity.
        body.angle = controller.get(*id).spinner.angle;
        transform.rotation = Quat::from_rotation_z(body.angle);

        // The body's local axes, expressed in world space.
        let right = Vec2::from_angle(body.angle);
        let up = right.perp();
        let down = -up;

        let body = &mut *body;

        // Strafe: change only the velocity component along `right`.
        // `v.dot(right)` reads that component; adding `right * change` writes it.
        let side = body.velocity.dot(right);
        let new_side = run(side, controller.get(*id).stick.x, body.grounded, dt);
        body.velocity += right * (new_side - side);

        body.jump
            .update(controller.get(*id).up.pressed, body.grounded, &mut body.velocity, up);

        body.velocity += down * GRAVITY * dt;

        // Max fall: cap only the component along gravity.
        let fall = body.velocity.dot(down);
        let new_fall = fall.min(max_fall(controller.get(*id)));
        body.velocity += down * (new_fall - fall);

        // Rotating can swing the body into a surface, and a cast can't fix
        // overlap caused by rotation, so push out of any of that first.
        for (surface_transform, surface_collider, _) in &surfaces {
            if let Ok(Some(contact)) = query::contact(
                &pose(&transform),
                shape,
                &pose(surface_transform),
                surface_collider.0.as_ref(),
                0.0,
            ) && contact.dist < 0.0
            {
                // normal1 points from the body into the surface.
                transform.translation += (contact.normal1 * (contact.dist - SKIN)).extend(0.0);
            }
        }

        // Move: cast along the velocity, stop at the first hit, respond, and
        // spend the rest of the tick moving with the new velocity.
        body.grounded = false;
        let mut contact_normal = None;
        let mut remaining = dt;
        for _ in 0..MAX_SLIDES {
            let body_pose = pose(&transform);
            let options = ShapeCastOptions {
                max_time_of_impact: remaining,
                target_distance: SKIN,
                stop_at_penetration: false,
                compute_impact_geometry_on_penetration: true,
            };

            // Earliest hit across all surfaces.
            let mut first: Option<(f32, Vec2, Surface)> = None;
            for (surface_transform, surface_collider, surface) in &surfaces {
                let Ok(Some(hit)) = query::cast_shapes(
                    &body_pose,
                    Vec2::ZERO,
                    shape,
                    &pose(surface_transform),
                    -body.velocity,
                    surface_collider.0.as_ref(),
                    options,
                ) else {
                    continue;
                };
                // normal1 is in the body's local space; rotate it to world.
                let n = body_pose.rotation * hit.normal1;
                // Ignore surfaces we're already sliding along or leaving.
                if body.velocity.dot(n) <= 1e-4 {
                    continue;
                }
                if first.is_none_or(|(t, ..)| hit.time_of_impact < t) {
                    first = Some((hit.time_of_impact, n, *surface));
                }
            }

            let Some((toi, n, surface)) = first else {
                transform.translation += (body.velocity * remaining).extend(0.0);
                break;
            };

            transform.translation += (body.velocity * toi).extend(0.0);
            remaining -= toi;
            if n.dot(down) > GROUND_COS {
                body.grounded = true;
                contact_normal = Some(n);
            } else if n.dot(up) > GROUND_COS {
                // Ceiling: stop pushing up, or the jump pins us to it.
                body.jump.cancel();
            }
            respond(&mut body.velocity, n, surface);
        }

        // The slope under the body: trace its center line along gravity.
        // Hanging over an edge, the line can miss: use the contact instead.
        body.ground_normal = body
            .grounded
            .then(|| ground_under(&transform, shape, down, &surfaces).or(contact_normal))
            .flatten();
    }
}

/// The normal (into the surface) where a ray from the body's center along
/// `down` first hits a surface, within reach of the body's shape.
fn ground_under(
    transform: &Transform,
    shape: &dyn parry2d::shape::Shape,
    down: Vec2,
    surfaces: &Query<(&Transform, &Collider, &Surface), Without<Body>>,
) -> Option<Vec2> {
    let sphere = shape.compute_local_bounding_sphere();
    let reach = sphere.center().length() + sphere.radius() + 2.0;
    let ray = Ray::new(transform.translation.truncate(), down);
    surfaces
        .iter()
        .filter_map(|(surface_transform, surface_collider, _)| {
            surface_collider.0.cast_ray_and_get_normal(&pose(surface_transform), &ray, reach, true)
        })
        .min_by(|a, b| a.time_of_impact.total_cmp(&b.time_of_impact))
        // The ray's normal points out of the surface, back at the body.
        .map(|hit| -hit.normal)
}

/// Celeste-style running: move the sideways speed toward `stick * MAX_RUN`
/// at a fixed rate. Letting go decelerates the same way, so there's no
/// separate friction. Speed above `MAX_RUN` (e.g. from a launch) bleeds off
/// slower if you keep holding that direction.
fn run(side: f32, stick: f32, grounded: bool, dt: f32) -> f32 {
    let mult = if grounded { 1.0 } else { AIR_MULT };
    let target = stick * MAX_RUN;
    let rate = if side.abs() > MAX_RUN && side.signum() == stick {
        RUN_REDUCE
    } else {
        RUN_ACCEL
    };
    approach(side, target, rate * mult * dt)
}

/// Move `value` toward `target` by at most `step`.
fn approach(value: f32, target: f32, step: f32) -> f32 {
    if value < target {
        (value + step).min(target)
    } else {
        (value - step).max(target)
    }
}

/// The top falling speed right now. Ground-pound will raise this.
fn max_fall(control: &PlayerController) -> f32 {
    let _ = control;
    MAX_FALL
}

/// Remove (or bounce) the velocity going into a surface whose normal `n`
/// points from the body into it. Speed along the surface is untouched.
fn respond(velocity: &mut Vec2, n: Vec2, surface: Surface) {
    let vn = velocity.dot(n);
    if vn <= 0.0 {
        return;
    }

    let bounce = if vn > BOUNCE_THRESHOLD { surface.bounce } else { 0.0 };
    *velocity -= n * vn * (1.0 + bounce);
}
