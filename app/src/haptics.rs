//! Knob haptics: spring the spinner toward lining the player up with the
//! ground under it.
//!
//! A plain spring: the target is the snap angle and tension is 1. The knob's
//! force is tension × (target − angle), capped at what the motor can give.

use bevy::prelude::*;
use rcade_plugin_input_spinners::{AngleSpan, Curve, Curves, P1, P2};

use crate::{game::PlayerID, physics::Body};

/// Only resend when the snap angle moves this many degrees.
const RESEND_DEG: f64 = 0.5;

/// The snap angle last sent to the knob, if any.
#[derive(Component, Default)]
pub struct Haptics {
    sent: Option<f64>,
}

pub fn snap_to_ground(mut players: Query<(&PlayerID, &Body, &mut Haptics)>) {
    for (id, body, mut haptics) in &mut players {
        let knob = match id {
            PlayerID::A => P1,
            PlayerID::B => P2,
        };
        if !knob.connected() {
            haptics.sent = None;
            continue;
        }

        match (body.ground_normal.map(snap_angle), haptics.sent) {
            (Some(snap), Some(sent)) if wrapped(snap - sent).abs() < RESEND_DEG => {}
            (Some(snap), _) => match snap_curves(snap) {
                Ok(curves) => {
                    // The command is sent now; the Ack only reports back.
                    let _ = knob.set_curves(&curves);
                    haptics.sent = Some(snap);
                }
                Err(error) => warn!("snap curves: {error}"),
            },
            // Left the ground: no pull in the air.
            (None, Some(_)) => {
                let _ = knob.reset();
                haptics.sent = None;
            }
            (None, None) => {}
        }
    }
}

/// The body angle, in knob degrees, at which its gravity points straight
/// into a surface with normal `n`. Gravity at angle a is (sin a, −cos a).
fn snap_angle(n: Vec2) -> f64 {
    (n.x as f64).atan2(-n.y as f64).to_degrees()
}

/// `degrees` brought into −180..180.
fn wrapped(degrees: f64) -> f64 {
    (degrees + 180.0).rem_euclid(360.0) - 180.0
}

/// Flat target at `snap`, flat tension 1.
fn snap_curves(snap: f64) -> Result<Curves, rcade_plugin_input_spinners::Error> {
    // The same value across one turn, repeating, so the knob is pulled to
    // the nearest turn's `snap`. A plain number would be one absolute angle.
    let target = Curve::uniform_over(snap, AngleSpan::new(snap - 180.0, snap + 180.0))?;
    Ok(Curves::create().target(target).tension(1.0))
}
