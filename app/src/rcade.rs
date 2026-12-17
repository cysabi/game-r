use bevy::{
    app::{Plugins, PluginsState},
    prelude::*,
};
use rcade_plugin_input_classic::ClassicController;
use rcade_plugin_input_spinners::SpinnerController;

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
    pub delta: f32,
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
        let spinners = SpinnerController::acquire().await.unwrap();

        app.add_plugins(
            DefaultPlugins
                .with_rcade(canvas.clone())
                .await
                .set(ImagePlugin::default_nearest()),
        )
        .insert_resource(Controller::default())
        .insert_non_send_resource(controller)
        .insert_non_send_resource(spinners)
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

fn poll_spinners(device: NonSend<SpinnerController>, mut controller: ResMut<Controller>) {
    let resolution = device.step_resolution();
    if resolution == 0 {
        return;
    }
    let radians_per_step = std::f32::consts::TAU / resolution as f32;
    update_spinner(&device, 1, radians_per_step, &mut controller.player_a.spinner);
    update_spinner(&device, 2, radians_per_step, &mut controller.player_b.spinner);
}

fn update_spinner(device: &SpinnerController, id: u8, radians_per_step: f32, spinner: &mut SpinnerState) {
    spinner.delta = device.consume_step_delta(id) as f32 * radians_per_step;
    spinner.angle = device.angle(id);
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
