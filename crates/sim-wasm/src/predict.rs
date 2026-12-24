//! The browser's prediction of its own player: the soldier (`client_core::predict::Predictor`) and the
//! vehicle they drive (`client_core::drive::Driver`), both written once in Rust for the browser and
//! the Quest (PARITY.md), run here in `ClientSim`'s own world. `client/src/sim/predict.ts` and
//! `client/src/sim/driver.ts` are thin wrappers over these bindings.
//!
//! An input crosses as its fields; the soldier crosses as a `Soldier` the caller keeps and has
//! filled; the driven vehicle's snapshot as plain numbers, with the vehicles round it, its feet and
//! its fists offered one call each beforehand.

use crate::ClientSim;
use client_core::drive::{Bent, Driven, Feet, Neighbour};
use client_core::predict::{Loadout, Stepper};
use shared::items::HOTBAR_SLOTS;
use shared::protocol::{ClientHands, DAMAGE_SLOTS, DAMAGE_TURRET, InputFrame, TURRET_GONE};
use shared::quat::NO_TURN;
use shared::vehicles::Step;
use sim::{CarMotion, Character, Hand, Ram};
use wasm_bindgen::prelude::*;

/// What `driverApply`, `driverAcknowledge`, `driverReconcile` and `driverLeave` say happened: the
/// holes the server never confirmed were closed again (to be mended where they are drawn) ...
const NEWS_FORGOTTEN: u32 = 1;
/// ... and the driven vehicle broke new holes in buildings, to be taken (`driverTakeRams`) and drawn
/// at once. Both can come of one call: the closing came first.
const NEWS_BREACHED: u32 = 2;

/// The soldier's state as the browser reads and writes it (`sim::Character`): the capsule's centre,
/// metres, and the rest as `client/src/sim/motor.ts`'s `CharacterState` names it. The browser predicts
/// no ape, so it has no hands.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Soldier {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// Which way it faces, radians.
    pub yaw: f32,
    /// How fast it rises, m/s.
    pub vy: f32,
    pub grounded: bool,
    /// Leftover knockback velocity along x and z, m/s.
    #[wasm_bindgen(js_name = knockX)]
    pub knock_x: f32,
    #[wasm_bindgen(js_name = knockZ)]
    pub knock_z: f32,
    /// The vehicle stood on, or 0.
    pub ride: u32,
    pub prone: bool,
    pub chute: bool,
    /// Stamina used up, whole points.
    pub spent: u16,
    pub winded: bool,
    /// The limbs lost (`LIMB_*`).
    pub lost: u8,
    /// Ticks of knockdown left.
    pub down: u8,
    pub skis: bool,
    /// Ticks the skis have been too far across the way they are going.
    #[wasm_bindgen(js_name = skiStrain)]
    pub ski_strain: u8,
    pub swimming: bool,
    pub ghost: bool,
}

#[wasm_bindgen]
impl Soldier {
    /// A soldier at the origin, standing on nothing, with every flag off: for the caller to fill.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Soldier {
        Soldier::default()
    }
}

impl From<&Soldier> for Character {
    fn from(s: &Soldier) -> Character {
        Character {
            position: [s.x, s.y, s.z],
            yaw: s.yaw,
            vy: s.vy,
            grounded: s.grounded,
            knock: [s.knock_x, s.knock_z],
            ride: s.ride,
            prone: s.prone,
            chute: s.chute,
            spent: s.spent,
            winded: s.winded,
            lost: s.lost,
            down: s.down,
            skis: s.skis,
            ski_strain: s.ski_strain,
            swimming: s.swimming,
            ghost: s.ghost,
            // Only a player in a headset is ever an ape (APE.md), and the browser predicts none.
            ape: None,
        }
    }
}

impl From<&Character> for Soldier {
    fn from(c: &Character) -> Soldier {
        let [x, y, z] = c.position;
        let [knock_x, knock_z] = c.knock;
        Soldier {
            x,
            y,
            z,
            yaw: c.yaw,
            vy: c.vy,
            grounded: c.grounded,
            knock_x,
            knock_z,
            ride: c.ride,
            prone: c.prone,
            chute: c.chute,
            spent: c.spent,
            winded: c.winded,
            lost: c.lost,
            down: c.down,
            skis: c.skis,
            ski_strain: c.ski_strain,
            swimming: c.swimming,
            ghost: c.ghost,
        }
    }
}

/// An input frame from its fields as the browser's `InputFrame` carries them, with no ape's hands.
#[allow(clippy::too_many_arguments)]
fn frame(seq: u32, strafe: i8, forward: i8, yaw: i16, buttons: u32, pitch: i16, view: u16, slot: u8, collective: u8) -> InputFrame {
    InputFrame { seq, strafe, forward, yaw, buttons, pitch, view, slot, collective, hands: None }
}

/// A snapshot's damage slots from as many as the browser passes, the rest unhurt.
fn wear(damage: &[u8]) -> [u8; DAMAGE_SLOTS] {
    let mut wear = [0; DAMAGE_SLOTS];
    for (slot, &value) in wear.iter_mut().zip(damage) {
        *slot = value;
    }
    wear
}

/// Holes the driven vehicle broke in buildings (`Driver::breaches`) as the browser reads them: for each, `[col, row,
/// index, x, y, z, blasted, fell]` (where it hit, metres, and how many cells of each sort follow), then
/// those cells' numbers.
fn rams_to_numbers(rams: impl IntoIterator<Item = Ram>) -> Vec<f64> {
    let mut out = Vec::new();
    for ram in rams {
        let [x, y, z] = ram.point;
        out.extend([ram.building.col.into(), ram.building.row.into(), ram.building.index.into(), x.into(), y.into(), z.into(), ram.blasted.len() as f64, ram.fell.len() as f64]);
        out.extend(ram.blasted.iter().chain(&ram.fell).map(|&cell| f64::from(cell)));
    }
    out
}

#[wasm_bindgen]
impl ClientSim {
    /// One tick of the soldier in `soldier`, rewritten in place, under the input frame's fields, at
    /// `speed_scale` of walking speed and with or without a gun in hand (`armed`), as the server steps
    /// it and the prediction does (`client_core::predict::Stepper`). For the physics' own tests: the
    /// game steps the soldier through `predictApply`.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = stepSoldier)]
    pub fn step_soldier(&mut self, soldier: &mut Soldier, seq: u32, strafe: i8, forward: i8, yaw: i16, buttons: u32, pitch: i16, view: u16, slot: u8, collective: u8, speed_scale: f32, armed: bool) {
        let mut character = Character::from(&*soldier);
        self.physics.step(&mut character, &frame(seq, strafe, forward, yaw, buttons, pitch, view, slot, collective), speed_scale, armed);
        *soldier = Soldier::from(&character);
    }

    /// Starts predicting the soldier afresh from `initial`, with nothing pending, no clock and an
    /// empty hotbar.
    #[wasm_bindgen(js_name = predictStart)]
    pub fn predict_start(&mut self, initial: &Soldier) {
        self.predictor = client_core::predict::Predictor::new(initial.into());
    }

    /// Writes the soldier after the newest input into `out`.
    #[wasm_bindgen(js_name = predictState)]
    pub fn predict_state(&self, out: &mut Soldier) {
        *out = Soldier::from(&self.predictor.state);
    }

    /// Writes the soldier a tick before the newest input into `out`.
    #[wasm_bindgen(js_name = predictPrevious)]
    pub fn predict_previous(&self, out: &mut Soldier) {
        *out = Soldier::from(&self.predictor.previous);
    }

    /// Puts the soldier at `(x, y, z)`, metres, at once (`Predictor::place`).
    #[wasm_bindgen(js_name = predictPlace)]
    pub fn predict_place(&mut self, x: f32, y: f32, z: f32) {
        self.predictor.place([x, y, z]);
    }

    /// What the soldier has about them from now on: the item in each hotbar slot (`ITEM_*`, as many as
    /// given, the rest empty) and whether they carry the backpack. Read each time an input is stepped.
    #[wasm_bindgen(js_name = predictLoadout)]
    pub fn predict_loadout(&mut self, items: &[u8], carrying: bool) {
        let mut slots = [shared::items::ITEM_NONE; HOTBAR_SLOTS];
        for (slot, &item) in slots.iter_mut().zip(items) {
            *slot = item;
        }
        self.predictor.loadout = Loadout { items: slots, carrying };
    }

    /// Steps one new input now, at server tick `tick` if known (`Predictor::apply`).
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = predictApply)]
    pub fn predict_apply(&mut self, seq: u32, strafe: i8, forward: i8, yaw: i16, buttons: u32, pitch: i16, view: u16, slot: u8, collective: u8, tick: Option<u32>) {
        self.predictor.apply(&mut self.physics, frame(seq, strafe, forward, yaw, buttons, pitch, view, slot, collective), tick);
    }

    /// Remembers an input without stepping it (`Predictor::record`).
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = predictRecord)]
    pub fn predict_record(&mut self, seq: u32, strafe: i8, forward: i8, yaw: i16, buttons: u32, pitch: i16, view: u16, slot: u8, collective: u8, tick: Option<u32>) {
        self.predictor.record(frame(seq, strafe, forward, yaw, buttons, pitch, view, slot, collective), tick);
    }

    /// Drops the inputs the server has applied, up to `ack`.
    #[wasm_bindgen(js_name = predictAcknowledge)]
    pub fn predict_acknowledge(&mut self, ack: u32) {
        self.predictor.acknowledge(ack);
    }

    /// Forgets the inputs not yet acknowledged.
    #[wasm_bindgen(js_name = predictClearPending)]
    pub fn predict_clear_pending(&mut self) {
        self.predictor.clear_pending();
    }

    /// How many inputs wait for the server's acknowledgement.
    #[wasm_bindgen(js_name = predictPending)]
    pub fn predict_pending(&self) -> u32 {
        self.predictor.pending() as u32
    }

    /// Rewinds to the server's soldier, `authoritative`, as of input `ack` at server tick `tick` if
    /// known, and steps everything newer again (`Predictor::reconcile`).
    #[wasm_bindgen(js_name = predictReconcile)]
    pub fn predict_reconcile(&mut self, ack: u32, authoritative: &Soldier, tick: Option<u32>) {
        self.predictor.reconcile(&mut self.physics, ack, authoritative.into(), tick);
    }

    /// Size of the last correction, metres.
    #[wasm_bindgen(js_name = predictLastCorrection)]
    pub fn predict_last_correction(&self) -> f32 {
        self.predictor.last_correction
    }

    /// The server tick of the position `predictRenderPosition(alpha, ..)` draws, blended as it is;
    /// `undefined` before the clock is known (`Predictor::render_tick`).
    #[wasm_bindgen(js_name = predictRenderTick)]
    pub fn predict_render_tick(&self, alpha: f64) -> Option<f64> {
        self.predictor.render_tick(alpha)
    }

    /// Writes where to draw the soldier into `out` (x, y, z, metres), `alpha` of the way from the
    /// previous tick to the newest, with the correction offset decaying over the `dt` seconds since
    /// the last frame (`Predictor::render_position`).
    #[wasm_bindgen(js_name = predictRenderPosition)]
    pub fn predict_render_position(&mut self, alpha: f32, dt: f32, out: &mut [f32]) {
        for (out, at) in out.iter_mut().zip(self.predictor.render_position(alpha, dt)) {
            *out = at;
        }
    }

    /// Stops predicting any vehicle, and starts the driver afresh, with nothing pending: what a new
    /// `VehicleDriver` is. Says what came of it, as `driverApply` does.
    #[wasm_bindgen(js_name = driverStart)]
    pub fn driver_start(&mut self) -> u32 {
        let news = self.driver_leave();
        self.driver = client_core::drive::Driver::default();
        self.forgotten = 0;
        self.candidates.clear();
        self.feet = None;
        self.fists = None;
        self.bent = None;
        news
    }

    /// The vehicle being predicted, if one is.
    #[wasm_bindgen(js_name = driverDriving)]
    pub fn driver_driving(&self) -> Option<u32> {
        self.driver.driving()
    }

    /// How fast the predicted vehicle goes, m/s; 0 when none is.
    #[wasm_bindgen(js_name = driverSpeed)]
    pub fn driver_speed(&self) -> f32 {
        self.driver.speed()
    }

    /// The predicted vehicle's air tank or stamina, a share of full; `undefined` for a kind without
    /// a tank, or when none is predicted.
    #[wasm_bindgen(js_name = driverAir)]
    pub fn driver_air(&self) -> Option<f32> {
        self.driver.thrust().map(|(air, _)| air)
    }

    /// The predicted vehicle's `THRUST_*` flags of the newest tick; 0 without a tank.
    #[wasm_bindgen(js_name = driverFiring)]
    pub fn driver_firing(&self) -> u8 {
        self.driver.thrust().map_or(0, |(_, firing)| firing)
    }

    /// How hard the driver works the predicted vehicle's engine, -1..=1 (`Driver::throttle`).
    #[wasm_bindgen(js_name = driverThrottle)]
    pub fn driver_throttle(&self) -> f32 {
        self.driver.throttle()
    }

    /// The lift axis of the newest input, -1..=1 (`Driver::lift`).
    #[wasm_bindgen(js_name = driverLift)]
    pub fn driver_lift(&self) -> f32 {
        self.driver.lift()
    }

    /// Size of the last correction of the predicted vehicle, metres.
    #[wasm_bindgen(js_name = driverLastCorrection)]
    pub fn driver_last_correction(&self) -> f32 {
        self.driver.last_correction
    }

    /// Forgets the vehicle's inputs that were never sent, or that a new session never had.
    #[wasm_bindgen(js_name = driverClearPending)]
    pub fn driver_clear_pending(&mut self) {
        self.driver.clear_pending();
    }

    /// Drops the inputs the server has applied, up to `ack`, giving up on the holes it never
    /// confirmed once it is well past them. Says what came of it, as `driverApply` does.
    #[wasm_bindgen(js_name = driverAcknowledge)]
    pub fn driver_acknowledge(&mut self, ack: u32) -> u32 {
        self.driver.acknowledge(&mut self.physics, ack);
        self.news()
    }

    /// What a Titan's pilot asks of its fists from now on, as their `hands` message to the server
    /// carries it (`ClientHands`: each fist's place in centimetres in the hull's frame, and its
    /// `HANDS_*` flags; all 0 asks nothing). Given before the tick's `driverApply`, it moves the
    /// predicted fists at once.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = driverHands)]
    pub fn driver_hands(&mut self, lx: i16, ly: i16, lz: i16, rx: i16, ry: i16, rz: i16, flags: u8) {
        let hands = ClientHands { lx, ly, lz, rx, ry, rz, flags, ..ClientHands::default() };
        self.driver.hands(&mut self.physics, Hand::asked(&hands));
    }

    /// Drives the predicted vehicle, if there is one, by one new input, and remembers the input either
    /// way (`Driver::apply`). Says what came of it: `NEWS_FORGOTTEN` and `NEWS_BREACHED` bits.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = driverApply)]
    pub fn driver_apply(&mut self, seq: u32, strafe: i8, forward: i8, yaw: i16, buttons: u32, pitch: i16, view: u16, slot: u8, collective: u8) -> u32 {
        self.driver.apply(&mut self.physics, frame(seq, strafe, forward, yaw, buttons, pitch, view, slot, collective));
        self.news()
    }

    /// Offers vehicle `id` of `kind` of the newest snapshot to be simulated beside the driven one at
    /// the next `driverReconcile`, which picks those near it (`client_core::drive::Neighbour`): where
    /// it is and how it is turned, its speed over the ground along x and z, m/s, its `steer`
    /// component's steering and throttle, whether anyone is in its driver's seat, its health and
    /// damage, and whether its fuel is out.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = driverOffer)]
    pub fn driver_offer(&mut self, id: u32, kind: u8, x: f32, y: f32, z: f32, qx: f32, qy: f32, qz: f32, qw: f32, vx: f32, vz: f32, steer: f32, throttle: f32, driven: bool, hp: u8, damage: &[u8], dry: bool) {
        let damage = wear(damage);
        let turret = damage[DAMAGE_TURRET] != TURRET_GONE;
        self.candidates.push(Neighbour { id, kind, position: [x, y, z], rotation: [qx, qy, qz, qw], velocity: [vx, vz], steer, throttle, driven, hp, damage, dry, turret, bend: None });
    }

    /// How the vehicle offered last is bent at its joint, for one built of two: its rear car's turn
    /// against its front one, a unit quaternion.
    #[wasm_bindgen(js_name = driverOfferBend)]
    pub fn driver_offer_bend(&mut self, qx: f32, qy: f32, qz: f32, qw: f32) {
        if let Some(offered) = self.candidates.last_mut() {
            offered.bend = Some([qx, qy, qz, qw]);
        }
    }

    /// How the driven vehicle is bent at its joint as the newest snapshot has it, for the next
    /// `driverReconcile` of one built of two: its rear car's turn against its front one, a unit
    /// quaternion, and how fast that car turns about the world's axes, rad/s.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = driverBent)]
    pub fn driver_bent(&mut self, qx: f32, qy: f32, qz: f32, qw: f32, wx: f32, wy: f32, wz: f32) {
        self.bent = Some(Bent { turn: [qx, qy, qz, qw], swing: [wx, wy, wz] });
    }

    /// Where the driven Titan's feet are as the newest snapshot has them, for the next
    /// `driverReconcile`: each foot's place in the world (left, right), metres, where it is in its
    /// walk (`Step` as a byte) and the share of it the left foot carries.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = driverFeet)]
    pub fn driver_feet(&mut self, lx: f32, ly: f32, lz: f32, rx: f32, ry: f32, rz: f32, step: u8, weight: f32) {
        self.feet = Some(Feet { at: [[lx, ly, lz], [rx, ry, rz]], step: Step::from_byte(step), weight });
    }

    /// Where the driven Titan's fists are as the newest snapshot has them, for the next
    /// `driverReconcile`: metres in its hull's frame (left, right).
    #[wasm_bindgen(js_name = driverFists)]
    pub fn driver_fists(&mut self, lx: f32, ly: f32, lz: f32, rx: f32, ry: f32, rz: f32) {
        self.fists = Some([[lx, ly, lz], [rx, ry, rz]]);
    }

    /// Rewinds the driven vehicle `id` of `kind` to the newest snapshot as of input `ack`, at server
    /// tick `tick` if known, and drives everything newer again, with the vehicles offered since the
    /// last reconcile near it rewound and driven with it (`Driver::reconcile`). The snapshot gives
    /// its pose, its `drive` component's motion, its tank (NaN for none), its health and damage, and
    /// whether its fuel is out; a Titan's feet and fists, and the bend of a vehicle built of two, are
    /// those given since the last reconcile.
    /// Says what came of it, as `driverApply` does.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = driverReconcile)]
    pub fn driver_reconcile(
        &mut self,
        ack: u32,
        id: u32,
        kind: u8,
        x: f32,
        y: f32,
        z: f32,
        qx: f32,
        qy: f32,
        qz: f32,
        qw: f32,
        vx: f32,
        vy: f32,
        vz: f32,
        wx: f32,
        wy: f32,
        wz: f32,
        steer: f32,
        spin: f32,
        tank: f32,
        hp: u8,
        damage: &[u8],
        dry: bool,
        tick: Option<u32>,
    ) -> u32 {
        let damage = wear(damage);
        let vehicle = Driven {
            id,
            kind,
            position: [x, y, z],
            rotation: [qx, qy, qz, qw],
            motion: CarMotion { linvel: [vx, vy, vz], angvel: [wx, wy, wz], steer, spin },
            tank: (!tank.is_nan()).then_some(tank),
            hp,
            damage,
            dry,
            turret: damage[DAMAGE_TURRET] != TURRET_GONE,
            feet: self.feet.take(),
            fists: self.fists.take(),
            bent: self.bent.take(),
        };
        let others = std::mem::take(&mut self.candidates);
        self.driver.reconcile(&mut self.physics, ack, &vehicle, tick, &others);
        // The list is kept for its room: the next snapshot offers about as many.
        self.candidates = others;
        self.candidates.clear();
        self.news()
    }

    /// Stops predicting: the player left the driver's seat (`Driver::leave`). Says what came of it,
    /// as `driverApply` does.
    #[wasm_bindgen(js_name = driverLeave)]
    pub fn driver_leave(&mut self) -> u32 {
        self.driver.leave(&mut self.physics);
        self.news()
    }

    /// The holes the predicted vehicle has broken in buildings since this was last asked: for each,
    /// `[col, row, index, x, y, z, blasted, fell]` (where it hit, metres, and how many cells of each
    /// sort follow), then those cells' numbers.
    #[wasm_bindgen(js_name = driverTakeRams)]
    pub fn driver_take_rams(&mut self) -> Vec<f64> {
        rams_to_numbers(std::mem::take(&mut self.driver.breaches))
    }

    /// Writes where to draw the predicted vehicle into `out`, `alpha` of the way from the previous
    /// tick to the newest with what is left of the corrections, which decays over the `dt` seconds
    /// since the last frame (`Driver::pose`): its centre, metres, how it is turned (x, y, z, w), its
    /// front wheels' share of their lock, and how the rear car of one built of two is turned against its
    /// front one (x, y, z, w; no turn for any other). False, writing nothing, when none is predicted.
    #[wasm_bindgen(js_name = driverPose)]
    pub fn driver_pose(&mut self, alpha: f32, dt: f32, out: &mut [f32]) -> bool {
        let Some(pose) = self.driver.pose(alpha, dt) else { return false };
        let [x, y, z] = pose.position;
        let [qx, qy, qz, qw] = pose.rotation;
        let [bx, by, bz, bw] = pose.bend.unwrap_or(NO_TURN);
        for (out, value) in out.iter_mut().zip([x, y, z, qx, qy, qz, qw, pose.steer, bx, by, bz, bw]) {
            *out = value;
        }
        true
    }

    /// What the driver's last call came to: whether holes were given up on since the last call, and
    /// whether new ones wait to be taken.
    fn news(&mut self) -> u32 {
        let mut news = 0;
        if self.driver.forgotten != self.forgotten {
            self.forgotten = self.driver.forgotten;
            news |= NEWS_FORGOTTEN;
        }
        if !self.driver.breaches.is_empty() {
            news |= NEWS_BREACHED;
        }
        news
    }
}

/// The bits of what a driver's call came to, for the browser: `[forgotten, breached]`.
#[wasm_bindgen(js_name = driverNews)]
pub fn driver_news() -> Vec<u32> {
    vec![NEWS_FORGOTTEN, NEWS_BREACHED]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_soldier_survives_the_trip_to_the_browser_and_back() {
        let character = Character { position: [1.5, -2.25, 1e-3], yaw: -3.0, vy: 6.5, grounded: true, knock: [0.1, -7.0], ride: 4_000_001, prone: false, chute: true, spent: 4321, winded: true, lost: 0b1010, down: 77, skis: true, ski_strain: 9, swimming: true, ghost: true, ape: None };
        assert_eq!(Character::from(&Soldier::from(&character)), character);
    }
}
