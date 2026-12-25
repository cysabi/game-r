use bevy::{
    app::{Plugins, PluginsState},
    prelude::*,
};
use rcade_plugin_input_classic::ClassicController;
use rcade_plugin_input_spinners::{P1, P2, Spinner};

use std::{cell::RefCell, rc::Rc};

use wasm_bindgen::{JsCast, JsValue, prelude::Closure};
use web_sys::{DedicatedWorkerGlobalScope, MessageEvent};

use crate::game::PlayerID;
use crate::hook::{self, RcadePluginExt, get_offscreen_canvas};

#[derive(Default, Clone, Copy)]
pub struct PlayerController {
    pub stick: Vec2,
    pub up: ButtonState,
    pub down: ButtonState,
    pub left: ButtonState,
    pub right: ButtonState,
    pub a: ButtonState,
    pub b: ButtonState,
    pub spinner: SpinnerState,
}

#[derive(Default, Clone, Copy)]
pub struct ButtonState {
    pub pressed: bool,
    pub just_pressed: bool,
}

impl ButtonState {
    fn next(self, pressed: bool) -> Self {
        Self { pressed, just_pressed: pressed && !self.pressed }
    }
}

#[derive(Default, Clone, Copy)]
pub struct SpinnerState {
    /// Radians turned since last tick.
    pub delta: f32,
    /// The knob's raw `global_angle`, in radians; doesn't wrap.
    pub angle: f32,
}

#[derive(Resource, Default, Clone, Copy)]
pub struct Controller {
    pub player_a: PlayerController,
    pub player_b: PlayerController,
}

impl Controller {
    pub fn get(&self, id: PlayerID) -> &PlayerController {
        match id {
            PlayerID::A => &self.player_a,
            PlayerID::B => &self.player_b,
        }
    }
}

pub struct RcadeApp {
    app: App,
}

impl RcadeApp {
    pub async fn new() -> Self {
        let mut app = App::new();

        let canvas = get_offscreen_canvas().unwrap();

        let controller = ClassicController::acquire().await.unwrap();

        app.add_plugins(
            DefaultPlugins
                .with_rcade(canvas.clone())
                .await
                .set(ImagePlugin::default_nearest()),
        )
        .insert_resource(Controller::default())
        .insert_non_send_resource(controller)
        .insert_non_send_resource(DevSpinnerKeys::listen())
        .insert_non_send_resource(canvas)
        .add_systems(PreStartup, hook::setup_added_window)
        .add_systems(FixedPreUpdate, (poll_controller, poll_spinners));

        RcadeApp { app }
    }

    pub fn add_plugins<M>(mut self, plugins: impl Plugins<M>) -> Self {
        self.app.add_plugins(plugins);
        self
    }

    pub fn app(&mut self) -> &mut App {
        &mut self.app
    }

    pub async fn run(mut self) -> ! {
        loop {
            match self.app.plugins_state() {
                PluginsState::Adding => {}
                PluginsState::Ready => {
                    self.app.finish();
                    self.app.cleanup();
                }
                PluginsState::Finished => self.app.cleanup(),
                PluginsState::Cleaned => self.app.update(),
            }
            gloo_timers::future::sleep(std::time::Duration::from_nanos(0)).await;
        }
    }
}

/// Radians per tick a held spinner key turns: one old 64-per-turn step,
/// matching the plugin's own ~60Hz key repeat.
const KEY_RADIANS_PER_TICK: f32 = std::f32::consts::TAU / 64.0;

fn poll_spinners(keys: NonSend<DevSpinnerKeys>, mut controller: ResMut<Controller>) {
    let keys = keys.0.borrow();
    update_spinner(P1, keys.player1(), &mut controller.player_a.spinner);
    update_spinner(P2, keys.player2(), &mut controller.player_b.spinner);
}

fn update_spinner(knob: Spinner, key_dir: f32, spinner: &mut SpinnerState) {
    let last = spinner.angle;
    if knob.connected() {
        // The knob's raw angle, so game angles and knob angles (and so its
        // curves) line up exactly.
        spinner.angle = knob.read().global_angle.to_radians() as f32;
    } else {
        // No knob: the dev keys turn it instead.
        spinner.angle += key_dir * KEY_RADIANS_PER_TICK;
    }
    spinner.delta = spinner.angle - last;
}

/// Spinner keys (C/V, ./slash) forwarded from the host page.
///
/// The plugin's own keyboard emulation only sends 1.0 steps, which the
/// T-Knob API (`P1`/`P2`) ignores, so the dev keys come in this way.
#[derive(Default)]
struct DevKeys {
    c: bool,
    v: bool,
    period: bool,
    slash: bool,
}

impl DevKeys {
    fn player1(&self) -> f32 {
        self.v as i8 as f32 - self.c as i8 as f32
    }
    fn player2(&self) -> f32 {
        self.slash as i8 as f32 - self.period as i8 as f32
    }
}

struct DevSpinnerKeys(Rc<RefCell<DevKeys>>);

impl DevSpinnerKeys {
    fn listen() -> Self {
        let keys = Rc::new(RefCell::new(DevKeys::default()));
        let shared = keys.clone();
        let on_message = Closure::wrap(Box::new(move |event: MessageEvent| {
            let data = event.data();
            let get = |k: &str| js_sys::Reflect::get(&data, &JsValue::from_str(k)).ok();
            if get("type").and_then(|t| t.as_string()).as_deref() != Some("dev-key") {
                return;
            }
            let pressed = get("pressed").and_then(|p| p.as_bool()).unwrap_or(false);
            let mut keys = shared.borrow_mut();
            match get("code").and_then(|c| c.as_string()).as_deref() {
                Some("KeyC") => keys.c = pressed,
                Some("KeyV") => keys.v = pressed,
                Some("Period") => keys.period = pressed,
                Some("Slash") => keys.slash = pressed,
                _ => {}
            }
        }) as Box<dyn FnMut(MessageEvent)>);
        js_sys::global()
            .unchecked_into::<DedicatedWorkerGlobalScope>()
            .add_event_listener_with_callback("message", on_message.as_ref().unchecked_ref())
            .unwrap();
        on_message.forget();
        Self(keys)
    }
}

fn poll_controller(device: NonSend<ClassicController>, mut controller: ResMut<Controller>) {
    let s = device.state();
    controller.player_a.update(
        [s.player1_up, s.player1_down, s.player1_left, s.player1_right],
        s.player1_a,
        s.player1_b,
    );
    controller.player_b.update(
        [s.player2_up, s.player2_down, s.player2_left, s.player2_right],
        s.player2_a,
        s.player2_b,
    );
}

impl PlayerController {
    fn update(&mut self, [up, down, left, right]: [bool; 4], a: bool, b: bool) {
        self.up = self.up.next(up);
        self.down = self.down.next(down);
        self.left = self.left.next(left);
        self.right = self.right.next(right);
        self.a = self.a.next(a);
        self.b = self.b.next(b);

        let axis = |neg: bool, pos: bool| pos as i8 as f32 - neg as i8 as f32;
        self.stick = Vec2::new(axis(left, right), axis(down, up));
    }
}
