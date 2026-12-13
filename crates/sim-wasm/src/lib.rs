//! The client's handle on `sim`: the server's physics, built a tile at a time from the same files the
//! client streams, with snapshot vehicles as solids and the cubes players placed (`setConstructChunk`),
//! stepping the local soldier exactly as the server steps it; and how a building is cut into cells,
//! which the client draws (`carve_*`). Everything crosses the boundary as numbers and byte slices;
//! `client/src/sim/motor.ts` and `client/src/sim/carve.ts` wrap it in the client's own types.

use shared::protocol::InputFrame;
use shared::world::{Manifest, ObjId, Tile};
use sim::{CarCondition, CarControls, CarMotion, Character, Obj, Physics, RAGDOLL_PARTS, RAGDOLL_POSE_FLOATS, Ragdolls};
use wasm_bindgen::prelude::*;

/// How a character travels in a `Float64Array`: every `f32` and every id fits exactly.
pub const CHARACTER_LEN: usize = 19;
const X: usize = 0;
const Y: usize = 1;
const Z: usize = 2;
const YAW: usize = 3;
const VY: usize = 4;
const GROUNDED: usize = 5;
const KNOCK_X: usize = 6;
const KNOCK_Z: usize = 7;
const RIDE: usize = 8;
const PRONE: usize = 9;
const CHUTE: usize = 10;
const SPENT: usize = 11;
const WINDED: usize = 12;
const LOST: usize = 13;
const DOWN: usize = 14;
const SKIS: usize = 15;
const SKI_STRAIN: usize = 16;
const SWIMMING: usize = 17;
const GHOST: usize = 18;

fn read(state: &[f64]) -> Character {
    Character {
        position: [state[X] as f32, state[Y] as f32, state[Z] as f32],
        yaw: state[YAW] as f32,
        vy: state[VY] as f32,
        grounded: state[GROUNDED] != 0.0,
        knock: [state[KNOCK_X] as f32, state[KNOCK_Z] as f32],
        ride: state[RIDE] as u32,
        prone: state[PRONE] != 0.0,
        chute: state[CHUTE] != 0.0,
        spent: state[SPENT] as u16,
        winded: state[WINDED] != 0.0,
        lost: state[LOST] as u8,
        down: state[DOWN] as u8,
        skis: state[SKIS] != 0.0,
        ski_strain: state[SKI_STRAIN] as u8,
        swimming: state[SWIMMING] != 0.0,
        ghost: state[GHOST] != 0.0,
        // Only a player in a headset is ever an ape (APE.md), and the browser predicts none.
        ape: None,
    }
}

fn write(character: &Character, state: &mut [f64]) {
    let flag = |b: bool| if b { 1.0 } else { 0.0 };
    state[X] = character.position[0].into();
    state[Y] = character.position[1].into();
    state[Z] = character.position[2].into();
    state[YAW] = character.yaw.into();
    state[VY] = character.vy.into();
    state[GROUNDED] = flag(character.grounded);
    state[KNOCK_X] = character.knock[0].into();
    state[KNOCK_Z] = character.knock[1].into();
    state[RIDE] = character.ride.into();
    state[PRONE] = flag(character.prone);
    state[CHUTE] = flag(character.chute);
    state[SPENT] = character.spent.into();
    state[WINDED] = flag(character.winded);
    state[LOST] = character.lost.into();
    state[DOWN] = character.down.into();
    state[SKIS] = flag(character.skis);
    state[SKI_STRAIN] = character.ski_strain.into();
    state[SWIMMING] = flag(character.swimming);
    state[GHOST] = flag(character.ghost);
}

/// How car controls travel in a `Float32Array`: `[throttle, steer, handbrake, lift, powered, aimed,
/// aim yaw, aim pitch, boost, hop, bombsight]`, flags as 0 or 1.
pub const CONTROLS_LEN: usize = 11;

fn controls_to(controls: &CarControls) -> Vec<f32> {
    let flag = |b: bool| if b { 1.0 } else { 0.0 };
    let [yaw, pitch] = controls.aim.unwrap_or_default();
    vec![controls.throttle, controls.steer, flag(controls.handbrake), controls.lift, flag(controls.powered), flag(controls.aim.is_some()), yaw, pitch, flag(controls.boost), flag(controls.hop), flag(controls.bombsight)]
}

fn controls_from(c: &[f32]) -> CarControls {
    let at = |i: usize| c.get(i).copied().unwrap_or(0.0);
    CarControls {
        throttle: at(0),
        steer: at(1),
        handbrake: at(2) != 0.0,
        lift: at(3),
        powered: at(4) != 0.0,
        aim: (at(5) != 0.0).then(|| [at(6), at(7)]),
        boost: at(8) != 0.0,
        hop: at(9) != 0.0,
        bombsight: at(10) != 0.0,
        // Only the server flies a helicopter let go of: the client predicts one only from its pilot's seat.
        hover: false,
    }
}

/// How a car's state travels: `[x, y, z, qx, qy, qz, qw, vx, vy, vz, wx, wy, wz, steer, spin, tank,
/// firing, steer fraction]`; `tank` is NaN for a kind without one.
pub const CAR_STATE_LEN: usize = 18;

/// What a vehicle of `kind` can do as a snapshot shows it: its health and `wear`, and its fuel out (`dry`).
fn condition(kind: u8, hp: u8, wear: [u8; shared::protocol::DAMAGE_SLOTS], dry: bool) -> CarCondition {
    let condition = CarCondition::of(kind, hp, wear);
    if dry { condition.dry() } else { condition }
}

fn error(context: &str, cause: impl std::fmt::Display) -> JsError {
    JsError::new(&format!("{context}: {cause}"))
}

#[wasm_bindgen]
pub struct ClientSim {
    physics: Physics,
    manifest: Manifest,
    /// The kind of each vehicle simulated here (the player's own, predicted), by id.
    cars: std::collections::BTreeMap<u32, u8>,
    /// Soldiers knocked down, tumbling as ragdolls among this world's scenery (KNOCKDOWN.md).
    ragdolls: Ragdolls,
    /// The chains of the disc golf baskets near the player, swinging for show (DISC-GOLF.md).
    chains: sim::chains::Chains,
}

#[wasm_bindgen]
impl ClientSim {
    /// A world from its `world.msgpack`, with no tile in it yet.
    #[wasm_bindgen(constructor)]
    pub fn new(manifest: &[u8]) -> Result<ClientSim, JsError> {
        let manifest = Manifest::decode(manifest).map_err(|e| error("decoding the manifest", e))?;
        Ok(ClientSim { physics: Physics::streamed(&manifest), manifest, cars: Default::default(), ragdolls: Ragdolls::new(), chains: sim::chains::Chains::new() })
    }

    /// Adds tile `(col, row)` from its file's bytes, replacing it if it is already there. Its buildings
    /// wait to be made solid (`buildPending`).
    #[wasm_bindgen(js_name = addTile)]
    pub fn add_tile(&mut self, col: u16, row: u16, bytes: &[u8]) -> Result<(), JsError> {
        let tile = Tile::decode(bytes).map_err(|e| error("decoding a tile", e))?;
        self.physics.add_tile(&self.manifest, col, row, tile).map_err(|e| error("building a tile's colliders", e))
    }

    /// Makes solid the streamed buildings waiting for it within `near` metres of `(x, z)`, and up to
    /// `most` more, nearest first (`Physics::build_pending`). Returns how many; they collide from the
    /// next `refresh`.
    #[wasm_bindgen(js_name = buildPending)]
    pub fn build_pending(&mut self, x: f32, z: f32, near: f32, most: u32) -> u32 {
        self.physics.build_pending(x, z, near, most as usize) as u32
    }

    /// How many streamed buildings are waiting to be made solid.
    #[wasm_bindgen(js_name = buildingsPending)]
    pub fn buildings_pending(&self) -> u32 {
        self.physics.buildings_pending() as u32
    }

    /// Gives tile `(col, row)` the ground `heights` (whole centimetres, row-major): a crater dented it.
    #[wasm_bindgen(js_name = setTileGround)]
    pub fn set_tile_ground(&mut self, col: u16, row: u16, heights: &[i32]) {
        self.physics.set_tile_ground(&self.manifest, col, row, heights);
    }

    #[wasm_bindgen(js_name = removeTile)]
    pub fn remove_tile(&mut self, col: u16, row: u16) {
        self.physics.remove_tile(col, row);
    }

    /// Fells tree `index` of tile `(col, row)`; takes effect at the next `refresh`.
    #[wasm_bindgen(js_name = fellTree)]
    pub fn fell_tree(&mut self, col: u16, row: u16, index: u32) -> bool {
        self.physics.destroy(Obj::Tree(ObjId { col, row, index }))
    }

    /// Tree `index` of tile `(col, row)` has grown back (REGROWTH.md): solid again at `scale` of its
    /// size (1 whole), or not solid at all for 0 (a sapling). Takes effect at the next `refresh`.
    #[wasm_bindgen(js_name = growTree)]
    pub fn grow_tree(&mut self, col: u16, row: u16, index: u32, scale: f32) -> bool {
        let tree = Obj::Tree(ObjId { col, row, index });
        if scale <= 0.0 { self.physics.destroy(tree) } else { self.physics.regrow(tree, scale) }
    }

    /// Mends piece `index` of the fences and walls of tile `(col, row)`; takes effect at the next `refresh`.
    #[wasm_bindgen(js_name = mendLine)]
    pub fn mend_line(&mut self, col: u16, row: u16, index: u32) -> bool {
        self.physics.regrow(Obj::Line(ObjId { col, row, index }), 1.0)
    }

    /// Breaks piece `index` of the fences and walls of tile `(col, row)` (`shared::world::line_pieces`);
    /// takes effect at the next `refresh`.
    #[wasm_bindgen(js_name = breakLine)]
    pub fn break_line(&mut self, col: u16, row: u16, index: u32) -> bool {
        self.physics.destroy(Obj::Line(ObjId { col, row, index }))
    }

    /// Brings building `index` of tile `(col, row)` down; takes effect at the next `refresh`.
    /// Gives building `index` of tile `(col, row)` its shape without the cells `removed`; takes effect
    /// at the next `refresh`.
    #[wasm_bindgen(js_name = carveBuilding)]
    pub fn carve_building(&mut self, col: u16, row: u16, index: u32, removed: &[u32]) {
        self.physics.carve_building(col, row, index, removed);
    }

    /// Shuts the gates `shut` of building `index` of tile `(col, row)` (their numbers among its
    /// openings) and opens its others; takes effect at the next `refresh`.
    #[wasm_bindgen(js_name = setGates)]
    pub fn set_gates(&mut self, col: u16, row: u16, index: u32, shut: &[u32]) {
        self.physics.set_gates(col, row, index, shut);
    }

    /// Gives chunk `(cx, cy, cz)` of placed cubes the shape of `cells` (one byte a cube in cell order,
    /// 0 for none: `shared::construct::Construct::chunk_cells`), or takes it out when it holds none;
    /// takes effect at the next `refresh`.
    #[wasm_bindgen(js_name = setConstructChunk)]
    pub fn set_construct_chunk(&mut self, cx: i32, cy: i32, cz: i32, cells: &[u8]) {
        let boxes = shared::construct::chunk_boxes([cx, cy, cz], cells);
        self.physics.set_construct([cx, cy, cz], sim::solid_of(&boxes, &[]));
    }

    /// Whether a cube of half side `half` centred at `(x, y, z)` would overlap a building, a tree, a
    /// vehicle or placed cubes (`Physics::cube_blocked`): where bricks cannot put one.
    #[wasm_bindgen(js_name = cubeBlocked)]
    pub fn cube_blocked(&self, x: f32, y: f32, z: f32, half: f32) -> bool {
        self.physics.cube_blocked([x, y, z], half)
    }

    /// Whether a building's standing cells reach within `radius` of `(x, y, z)` (`Physics::building_near`).
    #[wasm_bindgen(js_name = buildingNear)]
    pub fn building_near(&self, x: f32, y: f32, z: f32, radius: f32) -> bool {
        self.physics.building_near([x, y, z], radius)
    }

    /// Carries out what was queued and brings the scene queries up to date.
    pub fn refresh(&mut self) {
        self.physics.refresh();
    }

    /// Vehicle `id` of `kind` where a snapshot shows it, moving at `(vx, vy, vz)` m/s.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = setObstacle)]
    pub fn set_obstacle(&mut self, id: u32, kind: u8, x: f32, y: f32, z: f32, qx: f32, qy: f32, qz: f32, qw: f32, vx: f32, vy: f32, vz: f32, turret: bool) {
        self.physics.set_obstacle(id, kind, [x, y, z], [qx, qy, qz, qw], [vx, vy, vz], turret);
    }

    #[wasm_bindgen(js_name = removeObstacle)]
    pub fn remove_obstacle(&mut self, id: u32) {
        self.physics.remove_obstacle(id);
    }

    #[wasm_bindgen(js_name = obstacleIds)]
    pub fn obstacle_ids(&self) -> Vec<u32> {
        self.physics.obstacle_ids()
    }

    /// One tick of the soldier in `state` (`CHARACTER_LEN` numbers, rewritten in place) under the
    /// input frame's fields, as the server steps it (`Physics::step_character`). A soldier standing on
    /// vehicle `ride` takes that vehicle's velocity as last placed. Its `ride` stays while it stays on
    /// the ground: which vehicle is under it is the next snapshot's to say.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = stepCharacter)]
    pub fn step_character(&self, state: &mut [f64], seq: u32, strafe: i8, forward: i8, yaw: i16, buttons: u32, pitch: i16, view: u16, slot: u8, dt: f32, speed_scale: f32, armed: bool) {
        let mut character = read(state);
        let input = InputFrame { seq, strafe, forward, yaw, buttons, pitch, view, slot, collective: 0, hands: None };
        let velocity = if character.ride == 0 { None } else { self.physics.obstacle_velocity(character.ride) };
        self.physics.step_character(&mut character, &input, dt, speed_scale, armed, velocity);
        if !character.grounded {
            character.ride = 0;
        }
        write(&character, state);
    }

    /// Starts simulating vehicle `id` of `kind` here, as a body of its own in place of its stand-in:
    /// the player drives it, and predicts it.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = startCar)]
    pub fn start_car(&mut self, id: u32, kind: u8, x: f32, y: f32, z: f32, yaw: f32) {
        self.stop_car(id);
        self.physics.remove_obstacle(id);
        self.physics.add_car(id, kind, [x, y, z], yaw);
        self.cars.insert(id, kind);
    }

    /// Stops simulating vehicle `id`. With no vehicle predicted here any more, its neighbours go too:
    /// nothing would step them, and the next snapshot makes them solids again.
    #[wasm_bindgen(js_name = stopCar)]
    pub fn stop_car(&mut self, id: u32) {
        if self.cars.remove(&id).is_some() {
            self.physics.remove_car(id);
        }
        if self.cars.is_empty() {
            for neighbour in self.physics.neighbour_ids() {
                self.physics.remove_neighbour(neighbour);
            }
        }
    }

    /// Simulates vehicle `id` of `kind` beside the player's own, from where a snapshot shows it, in
    /// place of its stand-in (`Physics::set_neighbour`): the predicted vehicle then shoves it as the
    /// server's does. It moves at `(vx, vz)` m/s over the ground with its front wheels at `steer` of
    /// their lock (+ is right). With someone `driven` it is held to that steering and to `throttle`
    /// (-1..=1, as its `steer` component says), and with nobody it holds its handbrake, as on the
    /// server. `hp`, `damage` and `turret` are the wear the snapshot shows, and `dry` that its `fuel` is
    /// out. Whether it was done:
    /// not for a kind that cannot be (an aircraft, a boat, a towed gun), which stays a stand-in.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = setNeighbour)]
    pub fn set_neighbour(&mut self, id: u32, kind: u8, x: f32, y: f32, z: f32, qx: f32, qy: f32, qz: f32, qw: f32, vx: f32, vz: f32, steer: f32, throttle: f32, driven: bool, hp: u8, damage: &[u8], dry: bool, turret: bool) -> bool {
        if self.cars.contains_key(&id) {
            return false;
        }
        let controls = if driven { CarControls { throttle, steer, powered: true, ..CarControls::IDLE } } else { CarControls { handbrake: true, ..CarControls::IDLE } };
        let mut wear = [0; shared::protocol::DAMAGE_SLOTS];
        for (slot, &value) in wear.iter_mut().zip(damage) {
            *slot = value;
        }
        self.physics.set_neighbour(id, kind, [x, y, z], [qx, qy, qz, qw], [vx, 0.0, vz], steer, controls, condition(kind, hp, wear, dry), turret)
    }

    /// Stops simulating vehicle `id` beside the player's own.
    #[wasm_bindgen(js_name = removeNeighbour)]
    pub fn remove_neighbour(&mut self, id: u32) {
        self.physics.remove_neighbour(id);
    }

    /// The vehicles simulated beside the player's own, in id order.
    #[wasm_bindgen(js_name = neighbourIds)]
    pub fn neighbour_ids(&self) -> Vec<u32> {
        self.physics.neighbour_ids()
    }

    /// Puts vehicle `id` in the state a snapshot reports: pose, motion (its `drive` component), its tank
    /// (NaN to leave it), the wear its health and damage mean, turret included, and whether its fuel is
    /// out (`dry`).
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = setCarState)]
    pub fn set_car_state(&mut self, id: u32, x: f32, y: f32, z: f32, qx: f32, qy: f32, qz: f32, qw: f32, vx: f32, vy: f32, vz: f32, wx: f32, wy: f32, wz: f32, steer: f32, spin: f32, tank: f32, hp: u8, damage: &[u8], dry: bool, turret: bool) {
        let Some(&kind) = self.cars.get(&id) else { return };
        let motion = CarMotion { linvel: [vx, vy, vz], angvel: [wx, wy, wz], steer, spin };
        self.physics.set_car_state(id, [x, y, z], [qx, qy, qz, qw], motion, (!tank.is_nan()).then_some(tank));
        let mut wear = [0; shared::protocol::DAMAGE_SLOTS];
        for (slot, &value) in wear.iter_mut().zip(damage) {
            *slot = value;
        }
        self.physics.set_car_condition(id, condition(kind, hp, wear, dry));
        self.physics.set_turret(id, turret);
    }

    /// Puts vehicle `id`'s feet where a snapshot's `titan` component has them: `feet` is the left foot's
    /// and the right's place in the world (six numbers), `step` and `weight` as the component carries
    /// them. A kind without feet takes no notice.
    #[wasm_bindgen(js_name = setCarFeet)]
    pub fn set_car_feet(&mut self, id: u32, feet: &[f32], step: u8, weight: f32) {
        let &[lx, ly, lz, rx, ry, rz] = feet else { return };
        self.physics.set_feet(id, [[lx, ly, lz], [rx, ry, rz]], shared::vehicles::Step::from_byte(step), weight);
    }

    /// The controls (`CONTROLS_LEN` numbers) a driver's input asks of a vehicle of `kind`, as the
    /// server reads them (`CarControls::driven`).
    #[wasm_bindgen(js_name = controlsFor)]
    pub fn controls_for(kind: u8, strafe: i8, forward: i8, yaw: i16, pitch: i16, buttons: u32, collective: u8) -> Vec<f32> {
        let input = InputFrame { strafe, forward, yaw, pitch, buttons, collective, ..Default::default() };
        controls_to(&CarControls::driven(kind, &input))
    }

    /// One tick of vehicle `id` under `controls` (`CONTROLS_LEN` numbers), and of its neighbours under
    /// theirs: the server's `drive_car` then `step_cars`, and the walls it rammed breaking as they
    /// will there (`Physics::ram_buildings`). Returns whether it broke through one.
    #[wasm_bindgen(js_name = driveCar)]
    pub fn drive_car(&mut self, id: u32, controls: &[f32], dt: f32) -> bool {
        let Some(&kind) = self.cars.get(&id) else { return false };
        self.physics.drive_car(id, controls_from(controls), dt);
        self.physics.drive_neighbours(dt);
        let before = self.physics.car_pose(id).map_or([0.0; 3], |pose| pose.velocity);
        self.physics.step_cars(dt);
        self.physics.ram_buildings(id, kind, before)
    }

    /// Sets vehicle `id`'s velocity, m/s, leaving its spin alone: what a replay gives it at the tick
    /// it was first predicted to break through a wall, whose hole it now meets already made.
    #[wasm_bindgen(js_name = setCarVelocity)]
    pub fn set_car_velocity(&mut self, id: u32, vx: f32, vy: f32, vz: f32) {
        if self.cars.contains_key(&id) {
            self.physics.set_car_velocity(id, [vx, vy, vz]);
        }
    }

    /// The holes the predicted vehicle has broken in buildings since this was last asked, for drawing
    /// at once (`Physics::take_rams`): for each, `[col, row, index, x, y, z, blasted, fell]` (where it
    /// hit, metres, and how many cells of each sort follow), then those cells' numbers.
    #[wasm_bindgen(js_name = takeRams)]
    pub fn take_rams(&mut self) -> Vec<f64> {
        let mut out = Vec::new();
        for ram in self.physics.take_rams() {
            let [x, y, z] = ram.point;
            out.extend([ram.building.col.into(), ram.building.row.into(), ram.building.index.into(), x.into(), y.into(), z.into(), ram.blasted.len() as f64, ram.fell.len() as f64]);
            out.extend(ram.blasted.iter().chain(&ram.fell).map(|&cell| f64::from(cell)));
        }
        out
    }

    /// Closes the holes the predicted vehicle broke that the server never confirmed
    /// (`Physics::forget_rams`); takes effect at the next `refresh`.
    #[wasm_bindgen(js_name = forgetRams)]
    pub fn forget_rams(&mut self) {
        self.physics.forget_rams();
    }

    /// Sets the server tick the next `driveCar` steps, which the waves on open water run on; each step
    /// moves it on by one.
    #[wasm_bindgen(js_name = setTick)]
    pub fn set_tick(&mut self, tick: u32) {
        self.physics.set_tick(tick);
    }

    /// The waves at `(x, z)`, `time` seconds into their loop, on open water `reach` metres across, at
    /// `share` of their full height (`shared::waves::shore`): height, slope x, slope z, rise, and the
    /// water's swing x and z (`shared::waves::wave`), for checking the client's copy against.
    #[wasm_bindgen(js_name = waveAt)]
    pub fn wave_at(x: f32, z: f32, time: f32, reach: f32, share: f32) -> Vec<f32> {
        let wave = shared::waves::wave(x, z, time, reach, share);
        vec![wave.height, wave.slope[0], wave.slope[1], wave.rise, wave.orbit[0], wave.orbit[1]]
    }

    /// Where the water at rest at `(x0, z0)` has gone, `time` seconds into the loop, on open water
    /// `reach` metres across with `share` of the waves: shift x, shift z, height and squeeze
    /// (`shared::waves::particle`), for checking the client's copy, and the shader's, against.
    #[wasm_bindgen(js_name = particleAt)]
    pub fn particle_at(x0: f32, z0: f32, time: f32, reach: f32, share: f32) -> Vec<f32> {
        let particle = shared::waves::particle(x0, z0, time, reach, share);
        vec![particle.shift[0], particle.shift[1], particle.height, particle.squeeze]
    }

    /// The surge of a rapid's standing waves at `(x, z)`, `time` seconds into their loop, on water running
    /// at `(flow_x, flow_z)` m/s: height, slope x, slope z and rise (`shared::waves::churn`), for checking
    /// the client's copy against.
    #[wasm_bindgen(js_name = churnAt)]
    pub fn churn_at(x: f32, z: f32, time: f32, flow_x: f32, flow_z: f32) -> Vec<f32> {
        let wave = shared::waves::churn(x, z, time, [flow_x, flow_z]);
        vec![wave.height, wave.slope[0], wave.slope[1], wave.rise]
    }

    /// The solid parts of a lift's pylons and stations (`shared::lifts::structure`), nine numbers a
    /// part: shape (0 a box, 1 an upright post), its middle x, y, z (metres), its turn about the
    /// vertical (radians), then a box's half extents or a post's radius, half height and 0, and its
    /// `LOOK_*`. `points` is the lift's `[x, z]` pairs, `base` and `cable` its heights, centimetres. The
    /// client draws these, so what is drawn is what the physics stands.
    #[wasm_bindgen(js_name = liftParts)]
    pub fn lift_parts(points: &[i32], base: &[i32], cable: &[i32]) -> Vec<f32> {
        use shared::lifts::Shape;
        let lift = shared::world::Lift { kind: 0, seats: 1, points: points.chunks_exact(2).map(|p| [p[0], p[1]]).collect(), base: base.to_vec(), cable: cable.to_vec() };
        shared::lifts::structure(&lift)
            .into_iter()
            .flat_map(|part| {
                let (shape, size) = match part.shape {
                    Shape::Box(half) => (0.0, half),
                    Shape::Post { radius, half } => (1.0, [radius, half, 0.0]),
                };
                [shape, part.centre[0], part.centre[1], part.centre[2], part.turn, size[0], size[1], size[2], f32::from(part.look)]
            })
            .collect()
    }

    /// The solid parts of a fuel station (`shared::station::structure`) at `(x, z)` centimetres, turned
    /// `yaw` milliradians, its lot at `base` centimetres: nine numbers a part as `liftParts` gives them,
    /// the look being a `PAINT_*`. The client draws one at the origin, unturned, and places it.
    #[wasm_bindgen(js_name = stationParts)]
    pub fn station_parts(x: i32, z: i32, yaw: i16, base: i32) -> Vec<f32> {
        use shared::lifts::Shape;
        shared::station::structure(&shared::world::FuelStation { at: [x, z], yaw, base })
            .into_iter()
            .flat_map(|part| {
                let (shape, size) = match part.shape {
                    Shape::Box(half) => (0.0, half),
                    Shape::Post { radius, half } => (1.0, [radius, half, 0.0]),
                };
                [shape, part.centre[0], part.centre[1], part.centre[2], part.turn, size[0], size[1], size[2], f32::from(part.look)]
            })
            .collect()
    }

    /// The solid parts of a dealer's carport (`shared::dealer::structure`) at `(x, z)` centimetres,
    /// turned `yaw` milliradians, its floor at `base` centimetres: nine numbers a part as `stationParts`
    /// gives them. The client draws one at the origin, unturned, and places it.
    #[wasm_bindgen(js_name = dealerParts)]
    pub fn dealer_parts(x: i32, z: i32, yaw: i16, base: i32) -> Vec<f32> {
        use shared::lifts::Shape;
        shared::dealer::structure(&shared::world::Dealer { at: [x, z], yaw, base })
            .into_iter()
            .flat_map(|part| {
                let (shape, size) = match part.shape {
                    Shape::Box(half) => (0.0, half),
                    Shape::Post { radius, half } => (1.0, [radius, half, 0.0]),
                };
                [shape, part.centre[0], part.centre[1], part.centre[2], part.turn, size[0], size[1], size[2], f32::from(part.look)]
            })
            .collect()
    }

    /// Chair `index` of a lift at `tick` (`shared::lifts`): its seat's middle, yaw, distance round the
    /// loop and stretch (0 up, 1 round the top, 2 down, 3 round the bottom), then where rider `seat`
    /// sits. `points` is the lift's `[x, z]` pairs and `cable` its cable heights, centimetres. For
    /// checking the client's copy against.
    #[wasm_bindgen(js_name = liftChair)]
    pub fn lift_chair(points: &[i32], cable: &[i32], seats: u8, index: u32, tick: u32, seat: u8) -> Vec<f32> {
        use shared::lifts::{Path, Stretch};
        let lift = shared::world::Lift { kind: 0, seats, points: points.chunks_exact(2).map(|p| [p[0], p[1]]).collect(), base: vec![0; cable.len()], cable: cable.to_vec() };
        let path = Path::new(&lift);
        let chair = path.chair(index, tick);
        let stretch = match chair.stretch {
            Stretch::Up => 0.0,
            Stretch::Top => 1.0,
            Stretch::Down => 2.0,
            Stretch::Bottom => 3.0,
        };
        let place = path.place(&chair, seat);
        vec![chair.seat[0], chair.seat[1], chair.seat[2], chair.yaw, chair.along, stretch, place[0], place[1], place[2], path.chairs as f32]
    }

    /// Which way the wind blows at `tick` (`[x, z]`), and the share of a full sail a ship heading along
    /// `(fx, fz)` gets from it and how far its boom swings out (`shared::wind`), for checking the
    /// client's copy against.
    #[wasm_bindgen(js_name = windAt)]
    pub fn wind_at(tick: u32, fx: f32, fz: f32) -> Vec<f32> {
        let wind = shared::wind::wind(tick);
        vec![wind[0], wind[1], shared::wind::point_of_sail([fx, fz], wind), shared::wind::boom([fx, fz], wind)]
    }

    /// Makes ragdoll `key` (replacing any it had) from `segments`, the world points each of its parts
    /// runs between as the soldier stood when thrown (`RAGDOLL_SEGMENT_FLOATS` each), with `side` their
    /// right, setting off at `velocity` and turning at `spin`; the limbs in `lost` (`LIMB_*`) are left
    /// out. Whether it was made.
    #[wasm_bindgen(js_name = spawnRagdoll)]
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_ragdoll(&mut self, key: u32, segments: &[f32], side_x: f32, side_y: f32, side_z: f32, vx: f32, vy: f32, vz: f32, wx: f32, wy: f32, wz: f32, lost: u8) -> bool {
        self.ragdolls.spawn(&self.physics, key, segments, [side_x, side_y, side_z], [vx, vy, vz], [wx, wy, wz], lost)
    }

    /// Where the server has ragdoll `key`'s soldier now: its pelvis is pulled there.
    #[wasm_bindgen(js_name = setRagdollTarget)]
    pub fn set_ragdoll_target(&mut self, key: u32, x: f32, y: f32, z: f32) {
        self.ragdolls.set_target(key, [x, y, z]);
    }

    /// Runs every ragdoll on by `dt` seconds.
    #[wasm_bindgen(js_name = stepRagdolls)]
    pub fn step_ragdolls(&mut self, dt: f32) {
        self.ragdolls.step(&self.physics, dt);
    }

    /// Ragdoll `key`'s parts, `RAGDOLL_POSE_FLOATS` each (position, then rotation x, y, z, w), or
    /// nothing when there is no such ragdoll.
    #[wasm_bindgen(js_name = ragdollPose)]
    pub fn ragdoll_pose(&self, key: u32) -> Vec<f32> {
        let mut pose = vec![0.0; RAGDOLL_PARTS * RAGDOLL_POSE_FLOATS];
        if self.ragdolls.pose(key, &mut pose) { pose } else { Vec::new() }
    }

    #[wasm_bindgen(js_name = removeRagdoll)]
    pub fn remove_ragdoll(&mut self, key: u32) {
        self.ragdolls.remove(key);
    }

    /// Lets ragdoll `key`'s pelvis go: a dead body flies free.
    #[wasm_bindgen(js_name = clearRagdollTarget)]
    pub fn clear_ragdoll_target(&mut self, key: u32) {
        self.ragdolls.clear_target(key);
    }

    /// Adds `(vx, vy, vz)` m/s to every part of ragdoll `key`, or to part `part` alone when it is one
    /// (`0..RAGDOLL_PARTS`; any other number means all).
    #[wasm_bindgen(js_name = pushRagdoll)]
    pub fn push_ragdoll(&mut self, key: u32, vx: f32, vy: f32, vz: f32, part: u32) {
        let part = Some(part as usize).filter(|&part| part < RAGDOLL_PARTS);
        self.ragdolls.push(key, [vx, vy, vz], part);
    }

    /// Takes the limbs in `limbs` (`LIMB_*`) off ragdoll `key`.
    #[wasm_bindgen(js_name = severRagdoll)]
    pub fn sever_ragdoll(&mut self, key: u32, limbs: u8) {
        self.ragdolls.sever(key, limbs);
    }

    /// Whether every part of ragdoll `key` lies still.
    #[wasm_bindgen(js_name = ragdollAsleep)]
    pub fn ragdoll_asleep(&self, key: u32) -> bool {
        self.ragdolls.asleep(key)
    }

    /// Vehicle `id`'s state (`CAR_STATE_LEN` numbers), or nothing when it is not simulated here.
    #[wasm_bindgen(js_name = carState)]
    pub fn car_state(&self, id: u32) -> Vec<f32> {
        let (Some(pose), Some(motion)) = (self.physics.car_pose(id), self.physics.car_motion(id)) else { return Vec::new() };
        let (tank, firing) = self.physics.car_thrust(id).map_or((f32::NAN, 0), |(tank, firing)| (tank, firing));
        let [x, y, z] = pose.position;
        let [qx, qy, qz, qw] = pose.rotation;
        let [vx, vy, vz] = motion.linvel;
        let [wx, wy, wz] = motion.angvel;
        vec![x, y, z, qx, qy, qz, qw, vx, vy, vz, wx, wy, wz, motion.steer, motion.spin, tank, f32::from(firing), pose.steer]
    }

    /// Writes into `out` where each wheel's centre is held by its spring on a vehicle of `kind` at
    /// `(x, y, z)`, turned by the quaternion `(qx, qy, qz, qw)`: its height in the vehicle's frame,
    /// metres (`Physics::wheel_heights`). One for each wheel whose hub is at `(x, z)` in `hubs`, taken
    /// in pairs in the vehicle's frame.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = wheelHeights)]
    pub fn wheel_heights(&self, kind: u8, x: f32, y: f32, z: f32, qx: f32, qy: f32, qz: f32, qw: f32, hubs: &[f32], out: &mut [f32]) {
        self.physics.wheel_heights(kind, [x, y, z], [qx, qy, qz, qw], hubs.chunks_exact(2).map(|hub| [hub[0], hub[1]]), out);
    }

    /// The flight of a full, pure throw of the disc `item` (`ITEM_DISC_*`) by someone whose eye is at
    /// `(ex, ey, ez)`, looking along `yaw` and `pitch`, thrown high with `high`: the aiming arc. As
    /// `[flying, x0, y0, z0, x1, …]`: where the disc is every `every` ticks and where it ends (lying
    /// still, or in open water), and how many of those points come before it first lands or meets
    /// something. Empty for an item that is no disc.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = discPath)]
    pub fn disc_path(&self, item: u8, ex: f32, ey: f32, ez: f32, yaw: f32, pitch: f32, high: bool, every: u32) -> Vec<f32> {
        let Some(disc) = shared::items::disc(item) else { return Vec::new() };
        let cast = |from: [f32; 3], dir: [f32; 3], max: f32| self.physics.cast_ray_normal(from, dir, max);
        let strike = shared::golf::Strike { power: 1.0, curve: 0.0, mishit: false };
        let flight = shared::disc_golf::release(&disc, [ex, ey, ez], yaw, pitch, strike, high, 0.0, &cast);
        let (points, flying) = shared::disc_golf::path(&disc, flight, &cast, &|x, z| self.physics.water_level(x, z), every);
        std::iter::once(flying as f32).chain(points.into_iter().flatten()).collect()
    }

    /// Hangs the chains of the basket `key`, standing on `(x, y, z)`, at rest.
    #[wasm_bindgen(js_name = spawnChains)]
    pub fn spawn_chains(&mut self, key: u32, x: f32, y: f32, z: f32) {
        self.chains.spawn(key, [x, y, z]);
    }

    /// Takes down the chains of basket `key`.
    #[wasm_bindgen(js_name = removeChains)]
    pub fn remove_chains(&mut self, key: u32) {
        self.chains.remove(key);
    }

    /// Where the disc among the chains is now; `on` false once none is.
    #[wasm_bindgen(js_name = strikeChains)]
    pub fn strike_chains(&mut self, x: f32, y: f32, z: f32, on: bool) {
        self.chains.strike(on.then_some([x, y, z]));
    }

    /// A disc flying at `(vx, vy, vz)` m/s met the chains of basket `key` at `(x, y, z)`: they swing.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = kickChains)]
    pub fn kick_chains(&mut self, key: u32, x: f32, y: f32, z: f32, vx: f32, vy: f32, vz: f32) {
        self.chains.kick(key, [x, y, z], [vx, vy, vz]);
    }

    /// Runs every basket's chains on by `dt` seconds. Says whether any are moving.
    #[wasm_bindgen(js_name = stepChains)]
    pub fn step_chains(&mut self, dt: f32) -> bool {
        self.chains.step(dt)
    }

    /// Writes where the points of basket `key`'s chains are into `out` (`chainFloats` of them, x, y, z
    /// of each, chain by chain from the band down). False when its chains hang still, or are not hung:
    /// there is nothing new to draw.
    #[wasm_bindgen(js_name = chainPoints)]
    pub fn chain_points(&self, key: u32, out: &mut [f32]) -> bool {
        !self.chains.asleep(key) && self.chains.points(key, out)
    }

    /// Whether the standing body fits with its centre at `(x, y, z)`.
    pub fn fits(&self, x: f32, y: f32, z: f32) -> bool {
        self.physics.character_fits([x, y, z])
    }

    /// How far a ray goes before it meets the world or a vehicle within `max`, and the surface normal
    /// there, as `[t, nx, ny, nz]`; empty when it meets nothing.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = castRay)]
    pub fn cast_ray(&self, ox: f32, oy: f32, oz: f32, dx: f32, dy: f32, dz: f32, max: f32) -> Vec<f32> {
        self.physics.cast_ray_normal([ox, oy, oz], [dx, dy, dz], max).map_or_else(Vec::new, |(t, [nx, ny, nz])| vec![t, nx, ny, nz])
    }
}

/// Where the points of the chains of a disc golf basket standing on `(x, y, z)` hang at rest, as
/// `ClientSim::chainPoints` gives them: `chain_ropes()` chains of `chain_points()` points each.
#[wasm_bindgen(js_name = chainLayout)]
pub fn chain_layout(x: f32, y: f32, z: f32) -> Vec<f32> {
    sim::chains::layout([x, y, z])
}

/// The chains of a basket, and the points of each.
#[wasm_bindgen(js_name = chainRopes)]
pub fn chain_ropes() -> u32 {
    sim::chains::CHAIN_ROPES as u32
}

#[wasm_bindgen(js_name = chainPointsEach)]
pub fn chain_points_each() -> u32 {
    sim::chains::CHAIN_POINTS as u32
}

/// A building cut into cells from its triangles (`carve_cut`): the corner of its grid, its size in
/// cells, and for each cell, in cell number order, 1 when it is solid and 1 when the roof passes
/// through it.
#[wasm_bindgen]
pub struct CarvedCells {
    origin: [i32; 3],
    dims: [u32; 3],
    solid: Vec<u8>,
    roof: Vec<u8>,
}

#[wasm_bindgen]
impl CarvedCells {
    #[wasm_bindgen(getter)]
    pub fn origin(&self) -> Vec<i32> {
        self.origin.to_vec()
    }

    #[wasm_bindgen(getter)]
    pub fn dims(&self) -> Vec<u32> {
        self.dims.to_vec()
    }

    #[wasm_bindgen(getter)]
    pub fn solid(&self) -> Vec<u8> {
        self.solid.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn roof(&self) -> Vec<u8> {
        self.roof.clone()
    }
}

fn bytes(flags: &[bool]) -> Vec<u8> {
    flags.iter().map(|&flag| u8::from(flag)).collect()
}

fn grid(dims: &[u32]) -> [usize; 3] {
    [0, 1, 2].map(|a| dims.get(a).copied().unwrap_or(0) as usize)
}

fn corner(origin: &[i32]) -> [i32; 3] {
    [0, 1, 2].map(|a| origin.get(a).copied().unwrap_or(0))
}

/// Cuts a building into cells from its wall and roof triangles (nine centimetre numbers each), as the
/// importer does (`shared::carve::Shell::new`). `None` when it has none, or is too big to cut.
#[wasm_bindgen]
pub fn carve_cut(walls: &[i32], roof: &[i32]) -> Option<CarvedCells> {
    let tris = |flat: &[i32]| flat.chunks_exact(9).map(|t| std::array::from_fn(|k| t[k])).collect::<Vec<shared::carve::Tri>>();
    let shell = shared::carve::Shell::new(&tris(walls), &tris(roof))?;
    Some(CarvedCells { origin: shell.origin, dims: shell.dims.map(|d| d as u32), solid: bytes(shell.solid_flags()), roof: bytes(shell.roof_flags()) })
}

/// The windows and door on the walls `walls` (nine centimetre numbers a triangle), as the server places
/// them on a building of `kind` whose road lies `[front_x, front_z]` of it (`shared::windows::openings_of`): seventeen numbers an opening, its
/// four corners (metres), the wall's normal, 1 for a door and its head (`HEAD_*`). For the client to
/// check it places the same (`windows.ts`). `yards` are the yards inside it (`yards_of`).
#[wasm_bindgen]
pub fn windows_of(walls: &[i32], kind: u8, front_x: i8, front_z: i8, yards: &[i32]) -> Vec<f32> {
    let mut look = shared::world::Look::default();
    for t in walls.chunks_exact(9) {
        let base = look.vertices.len() as u32;
        look.vertices.extend([[t[0], t[1], t[2]], [t[3], t[4], t[5]], [t[6], t[7], t[8]]]);
        look.triangles.push([base, base + 1, base + 2]);
    }
    let count = look.triangles.len() as u32;
    look.buildings.push([0, count, 0]);
    let mut out = Vec::new();
    for window in shared::windows::openings_round(&look, [0, count, 0], kind, [front_x, front_z], &shared::interior::yards_of(yards)) {
        out.extend(window.corners.iter().flatten());
        out.extend(window.normal);
        out.push(if window.door { 1.0 } else { 0.0 });
        out.push(f32::from(window.head));
    }
    out
}

/// What stands inside the house on `footprint` (`x, z` pairs, centimetres) round the yards `yards`
/// (`yards_of`), whose look is `walls` and
/// `roof` (nine centimetre numbers a triangle), which is a `kind` (`BUILDING_*`) and whose road lies
/// `[front_x, front_z]` of it (`Building::front`), as the server
/// works it out (`shared::interior::rooms`):
/// ten numbers a triangle, its corners in centimetres and what it is (`PART_*`). Empty for a house
/// without rooms.
#[wasm_bindgen]
pub fn interior_of(footprint: &[i32], yards: &[i32], walls: &[i32], roof: &[i32], kind: u8, front_x: i8, front_z: i8) -> Vec<i32> {
    let tris = |flat: &[i32]| flat.chunks_exact(9).map(|t| std::array::from_fn(|k| t[k])).collect::<Vec<shared::carve::Tri>>();
    let mut out = Vec::new();
    for part in shared::interior::rooms_of(footprint, &shared::interior::yards_of(yards), &tris(walls), &tris(roof), kind, [front_x, front_z]) {
        out.extend(part.tri);
        out.push(part.kind as i32);
    }
    out
}

/// The cells of the grid at `origin` with `dims` cells a side that the triangles `inside` (nine
/// centimetre numbers each) pass through: what a house's rooms add to its cells (`Shell::furnish`).
#[wasm_bindgen]
pub fn carve_furnish(origin: &[i32], dims: &[u32], inside: &[i32]) -> Vec<u32> {
    let tris: Vec<shared::carve::Tri> = inside.chunks_exact(9).map(|t| std::array::from_fn(|k| t[k])).collect();
    shared::carve::furnished(corner(origin), grid(dims), &tris)
}

/// `count` flags, one a cell (1 or 0), from the bytes the importer packed them into, a layer being
/// `layer` cells (`shared::carve::unpack`).
#[wasm_bindgen]
pub fn carve_unpack(packed: &[u8], count: u32, layer: u32) -> Vec<u8> {
    bytes(&shared::carve::unpack(packed, count as usize, layer as usize))
}

/// What a grid of keyed cells (one key a cell, -1 for none) is drawn as (`shared::carve::faces_of`):
/// ten numbers a triangle, its corners in centimetres and then its key.
#[wasm_bindgen]
pub fn carve_faces(origin: &[i32], dims: &[u32], keys: &[i32]) -> Vec<i32> {
    let dims = grid(dims);
    if keys.len() != dims[0] * dims[1] * dims[2] {
        return Vec::new();
    }
    let mut out = Vec::new();
    shared::carve::faces_of(corner(origin), dims, keys, |tri, key| {
        out.extend_from_slice(&tri);
        out.push(key);
    });
    out
}

/// The cell a round that landed at `(x, y, z)` (centimetres) struck, as the server's `chip` finds it:
/// the standing cell nearest it, one solid in `solid` and not in `removed`, or -1 for none in reach.
#[wasm_bindgen]
pub fn carve_nearest(origin: &[i32], dims: &[u32], solid: &[u8], removed: &[u32], x: i32, y: i32, z: i32) -> i32 {
    let dims = grid(dims);
    let mut removed = removed.to_vec();
    removed.sort_unstable();
    let standing = |id: u32| solid.get(id as usize).is_some_and(|&flag| flag != 0) && removed.binary_search(&id).is_err();
    shared::carve::nearest_standing(corner(origin), dims, [x, y, z], standing).map_or(-1, |id| id as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_survive_the_trip_through_numbers() {
        let controls = CarControls { throttle: -0.5, steer: 1.0, handbrake: true, lift: -1.0, powered: true, aim: Some([0.25, -1.5]), bombsight: true, boost: false, hop: true, hover: false };
        let numbers = controls_to(&controls);
        assert_eq!(numbers.len(), CONTROLS_LEN);
        assert_eq!(controls_from(&numbers), controls);
        assert_eq!(controls_from(&controls_to(&CarControls::IDLE)), CarControls::IDLE);
    }

    #[test]
    fn a_character_survives_the_trip_through_numbers() {
        let character = Character { position: [1.5, -2.25, 1e-3], yaw: -3.0, vy: 6.5, grounded: true, knock: [0.1, -7.0], ride: 4_000_001, prone: false, chute: true, spent: 4321, winded: true, lost: 0b1010, down: 77, skis: true, ski_strain: 9, swimming: true, ghost: true, ape: None };
        let mut state = [0.0; CHARACTER_LEN];
        write(&character, &mut state);
        assert_eq!(read(&state), character);
    }
}

/// A tile's terrain mesh (`worldmesh::terrain`), its arrays each taken once, without a copy kept here.
#[wasm_bindgen]
pub struct TerrainMesh(worldmesh::terrain::TerrainMesh);

#[wasm_bindgen]
impl TerrainMesh {
    /// Three numbers a vertex, metres in the world.
    #[wasm_bindgen(js_name = takePositions)]
    pub fn take_positions(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.0.positions)
    }

    #[wasm_bindgen(js_name = takeNormals)]
    pub fn take_normals(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.0.normals)
    }

    #[wasm_bindgen(js_name = takeUvs)]
    pub fn take_uvs(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.0.uvs)
    }

    #[wasm_bindgen(js_name = takeIndices)]
    pub fn take_indices(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.0.indices)
    }
}

/// A tile's ground (`side` × `side` heights, metres, `cell` metres apart from `(x0, z0)`) as a mesh
/// simplified to within `max_error` metres, with skirts (`worldmesh::terrain::terrain_mesh`).
#[wasm_bindgen]
pub fn terrain_mesh(heights: &[f32], side: u32, x0: f64, z0: f64, cell: f64, max_error: f64) -> TerrainMesh {
    let ground = worldmesh::terrain::Ground { x0, z0, cell, side: side as usize, heights };
    let errors = worldmesh::terrain::terrain_errors(&ground);
    TerrainMesh(worldmesh::terrain::terrain_mesh(&ground, max_error, &errors))
}

/// A tile's relief map, RGBA8 (`worldmesh::relief::relief_pixels`), from its ground (`side` × `side`
/// heights, `cell` metres apart from `(x0, z0)`) and its `detail` slope map (empty for none). The
/// grounds round it are those the client holds there, by `(col, row)` in `around_keys`, their corners in
/// `around_origins` and their heights one after another in `around_heights`, on a grid of tiles
/// `tile_size` metres across `half_extent` from the middle; `with_around` false for none at all.
/// `previous` (empty for none) is the map before a neighbour arrived: only the texels near the edge
/// are worked out again.
#[allow(clippy::too_many_arguments)]
#[wasm_bindgen]
pub fn relief_pixels(heights: &[f32], side: u32, x0: f64, z0: f64, cell: f64, detail: &[i8], previous: &[u8], with_around: bool, half_extent: f64, tile_size: f64, around_keys: &[i32], around_origins: &[f64], around_heights: &[f32]) -> Vec<u8> {
    let side = side as usize;
    let ground = worldmesh::relief::Ground { x0, z0, cell, side, heights };
    let around = with_around.then(|| around_of(cell, side, half_extent, tile_size, around_keys, around_origins, around_heights));
    worldmesh::relief::relief_pixels(&ground, around.as_ref(), detail, (!previous.is_empty()).then_some(previous))
}

/// The grounds the client holds round a tile, as the meshing bindings take them: by `(col, row)` in `keys`,
/// their corners in `origins` and their heights one after another, `side` × `side` each.
fn around_of<'a>(cell: f64, side: usize, half_extent: f64, tile_size: f64, keys: &[i32], origins: &[f64], heights: &'a [f32]) -> worldmesh::relief::Around<'a> {
    let grounds = keys
        .chunks_exact(2)
        .zip(origins.chunks_exact(2))
        .zip(heights.chunks_exact(side * side))
        .map(|((key, origin), heights)| ((i64::from(key[0]), i64::from(key[1])), worldmesh::relief::Ground { x0: origin[0], z0: origin[1], cell, side, heights }))
        .collect();
    worldmesh::relief::Around { half_extent, tile_size, grounds }
}

/// A tile's draped ribbons (`worldmesh::ribbons`), each array taken once.
#[wasm_bindgen]
pub struct Ribbons(Vec<worldmesh::ribbons::Ribbon>);

#[wasm_bindgen]
impl Ribbons {
    pub fn count(&self) -> u32 {
        self.0.len() as u32
    }

    #[wasm_bindgen(js_name = takePositions)]
    pub fn take_positions(&mut self, i: u32) -> Vec<f32> {
        std::mem::take(&mut self.0[i as usize].positions)
    }

    #[wasm_bindgen(js_name = takeNormals)]
    pub fn take_normals(&mut self, i: u32) -> Vec<f32> {
        std::mem::take(&mut self.0[i as usize].normals)
    }

    #[wasm_bindgen(js_name = takeColors)]
    pub fn take_colors(&mut self, i: u32) -> Vec<f32> {
        std::mem::take(&mut self.0[i as usize].colors)
    }

    /// Four numbers a vertex for a worn or asphalt ribbon, `undefined` for a plain one.
    #[wasm_bindgen(js_name = takeCustom)]
    pub fn take_custom(&mut self, i: u32) -> Option<Vec<f32>> {
        self.0[i as usize].custom.take()
    }

    #[wasm_bindgen(js_name = takeUvs)]
    pub fn take_uvs(&mut self, i: u32) -> Option<Vec<f32>> {
        self.0[i as usize].uvs.take()
    }

    #[wasm_bindgen(js_name = takeIndices)]
    pub fn take_indices(&mut self, i: u32) -> Vec<u32> {
        std::mem::take(&mut self.0[i as usize].indices)
    }

    pub fn color(&self, i: u32) -> u32 {
        self.0[i as usize].color
    }

    /// 0 plain, 1 worn, 2 asphalt.
    pub fn look(&self, i: u32) -> u8 {
        self.0[i as usize].look
    }

    pub fn offset(&self, i: u32) -> f64 {
        self.0[i as usize].offset
    }
}

/// Reads `n` points `[x, z]` from `data` at `at`, moving past them.
fn points_at(data: &[f64], at: &mut usize, n: usize) -> Vec<[f64; 2]> {
    let points = data[*at..*at + n * 2].chunks_exact(2).map(|p| [p[0], p[1]]).collect();
    *at += n * 2;
    points
}

/// A tile's roads, car parks, rails and ski tracks as ribbons on its ground (`worldmesh::ribbons::ribbons_of`).
/// The ground and the grounds round it are passed as to `relief_pixels`. The rest is flat lists of numbers:
/// `roads` `[width, kind, lanes, forward, marks, along, n, x, z…]` a road (those on the ground only); `rails`
/// `[gauge, kind, n, x, z…]` a track (those on the ground only); `ski` `[width, n, x, z…]` a trail; `lots`
/// `[rings, n, x, z…, n, x, z…]` a car park. `step` is the largest gap between a ribbon's vertices, metres (`Draped::step`).
#[allow(clippy::too_many_arguments)]
#[wasm_bindgen]
pub fn draped_ribbons(heights: &[f32], side: u32, x0: f64, z0: f64, cell: f64, with_around: bool, half_extent: f64, tile_size: f64, around_keys: &[i32], around_origins: &[f64], around_heights: &[f32], roads: &[f64], rails: &[f64], ski: &[f64], lots: &[f64], winter: bool, step: f64) -> Ribbons {
    use worldmesh::ribbons::{Draped, rails::Rail, roads::Road, ski::SkiTrail};
    let side = side as usize;
    let ground = worldmesh::relief::Ground { x0, z0, cell, side, heights };
    let around = with_around.then(|| around_of(cell, side, half_extent, tile_size, around_keys, around_origins, around_heights));
    let (mut at, mut road_list) = (0, Vec::new());
    while at < roads.len() {
        let [width, kind, lanes, forward, marks, along, n] = std::array::from_fn(|k| roads[at + k]);
        at += 7;
        road_list.push(Road { width, kind: kind as u8, lanes: lanes as u32, forward: forward as u32, marks: marks as u32, along, points: points_at(roads, &mut at, n as usize) });
    }
    let (mut at, mut rail_list) = (0, Vec::new());
    while at < rails.len() {
        let [gauge, kind, n] = std::array::from_fn(|k| rails[at + k]);
        at += 3;
        rail_list.push(Rail { gauge, kind: kind as u8, points: points_at(rails, &mut at, n as usize) });
    }
    let (mut at, mut ski_list) = (0, Vec::new());
    while at < ski.len() {
        let [width, n] = std::array::from_fn(|k| ski[at + k]);
        at += 2;
        ski_list.push(SkiTrail { width, points: points_at(ski, &mut at, n as usize) });
    }
    let (mut at, mut lot_list) = (0, Vec::new());
    while at < lots.len() {
        let rings = lots[at] as usize;
        at += 1;
        let lot = (0..rings)
            .map(|_| {
                let n = lots[at] as usize;
                at += 1;
                points_at(lots, &mut at, n)
            })
            .collect();
        lot_list.push(lot);
    }
    let draped = Draped { roads: &road_list, rails: &rail_list, ski: &ski_list, lots: &lot_list, step };
    Ribbons(worldmesh::ribbons::ribbons_of(&draped, &ground, around.as_ref(), winter))
}

/// A tile's water meshes (`worldmesh::water`): its lake and river surface, then its streams, each array taken once.
#[wasm_bindgen]
pub struct Waters(Vec<worldmesh::water::WaterMesh>);

#[wasm_bindgen]
impl Waters {
    pub fn count(&self) -> u32 {
        self.0.len() as u32
    }

    #[wasm_bindgen(js_name = takePositions)]
    pub fn take_positions(&mut self, i: u32) -> Vec<f32> {
        std::mem::take(&mut self.0[i as usize].positions)
    }

    #[wasm_bindgen(js_name = takeCustom)]
    pub fn take_custom(&mut self, i: u32) -> Vec<f32> {
        std::mem::take(&mut self.0[i as usize].custom)
    }

    /// The foam, on a surface with foam on it; `undefined` otherwise.
    #[wasm_bindgen(js_name = takeUvs)]
    pub fn take_uvs(&mut self, i: u32) -> Option<Vec<f32>> {
        self.0[i as usize].uvs.take()
    }

    /// Which way a lake's or river's surface faces; `undefined` on a stream.
    #[wasm_bindgen(js_name = takeNormals)]
    pub fn take_normals(&mut self, i: u32) -> Option<Vec<f32>> {
        self.0[i as usize].normals.take()
    }

    /// A river's stir and streaks; `undefined` elsewhere.
    #[wasm_bindgen(js_name = takeColors)]
    pub fn take_colors(&mut self, i: u32) -> Option<Vec<f32>> {
        self.0[i as usize].colors.take()
    }

    #[wasm_bindgen(js_name = takeIndices)]
    pub fn take_indices(&mut self, i: u32) -> Vec<u32> {
        std::mem::take(&mut self.0[i as usize].indices)
    }

    /// Whether mesh `i` is a lake's or river's surface rather than a stream.
    pub fn surface(&self, i: u32) -> bool {
        self.0[i as usize].surface
    }
}

/// A tile's water (`worldmesh::water`). The ground and the grounds round it are passed as to `relief_pixels`;
/// `water`, `reach`, `flow`, `foam`, `stir` and `lane` are the tile's own arrays, empty where it has none, and
/// `streams` is `[width, n, x, z…]` a stream.
#[allow(clippy::too_many_arguments)]
#[wasm_bindgen]
pub fn water_meshes(heights: &[f32], side: u32, x0: f64, z0: f64, cell: f64, with_around: bool, half_extent: f64, tile_size: f64, around_keys: &[i32], around_origins: &[f64], around_heights: &[f32], water: &[f32], reach: &[u8], flow: &[i8], foam: &[u8], stir: &[i8], lane: &[i16], streams: &[f64]) -> Waters {
    use worldmesh::water::{Stream, Surface, stream_mesh, surface_mesh};
    let side = side as usize;
    let ground = worldmesh::relief::Ground { x0, z0, cell, side, heights };
    let mut out = Vec::new();
    if !water.is_empty() {
        out.extend(surface_mesh(&Surface { water, reach, flow, foam, stir, lane }, &ground));
    }
    let (mut at, mut list) = (0, Vec::new());
    while at < streams.len() {
        let [width, n] = [streams[at], streams[at + 1]];
        at += 2;
        list.push(Stream { width, points: points_at(streams, &mut at, n as usize) });
    }
    if !list.is_empty() {
        let around = with_around.then(|| around_of(cell, side, half_extent, tile_size, around_keys, around_origins, around_heights));
        out.extend(stream_mesh(&list, &ground, around.as_ref()));
    }
    Waters(out)
}

/// A tile's fences, walls and power lines (`worldmesh::lines`): mesh 0 its posts, poles and walls, 1 its
/// wires and 2 its netting, each array taken once.
#[wasm_bindgen]
pub struct Lines(worldmesh::lines::LineMeshes);

impl Lines {
    fn mesh(&mut self, i: u32) -> Option<&mut worldmesh::lines::LineMesh> {
        match i {
            0 => self.0.solid.as_mut(),
            1 => self.0.wire.as_mut(),
            _ => self.0.net.as_mut(),
        }
    }
}

#[wasm_bindgen]
impl Lines {
    /// Whether mesh `i` has anything in it.
    pub fn has(&mut self, i: u32) -> bool {
        self.mesh(i).is_some()
    }

    #[wasm_bindgen(js_name = takePositions)]
    pub fn take_positions(&mut self, i: u32) -> Vec<f32> {
        self.mesh(i).map(|m| std::mem::take(&mut m.positions)).unwrap_or_default()
    }

    #[wasm_bindgen(js_name = takeNormals)]
    pub fn take_normals(&mut self, i: u32) -> Vec<f32> {
        self.mesh(i).map(|m| std::mem::take(&mut m.normals)).unwrap_or_default()
    }

    /// The colours, three a vertex on the solid parts and four (colour and radius) on the wires; `undefined` on the netting.
    #[wasm_bindgen(js_name = takeColors)]
    pub fn take_colors(&mut self, i: u32) -> Option<Vec<f32>> {
        self.mesh(i).and_then(|m| m.colors.take())
    }

    /// Each wire's slope and side; `undefined` but on the wires.
    #[wasm_bindgen(js_name = takeCustom)]
    pub fn take_custom(&mut self, i: u32) -> Option<Vec<f32>> {
        self.mesh(i).and_then(|m| m.custom.take())
    }

    /// The netting's metres along and up; `undefined` but on the netting.
    #[wasm_bindgen(js_name = takeUvs)]
    pub fn take_uvs(&mut self, i: u32) -> Option<Vec<f32>> {
        self.mesh(i).and_then(|m| m.uvs.take())
    }

    #[wasm_bindgen(js_name = takeIndices)]
    pub fn take_indices(&mut self, i: u32) -> Vec<u32> {
        self.mesh(i).map(|m| std::mem::take(&mut m.indices)).unwrap_or_default()
    }

    /// Mesh `i`'s bounding sphere, `[x, y, z, radius]`.
    pub fn bounds(&mut self, i: u32) -> Vec<f64> {
        self.mesh(i).map(|m| m.bounds.to_vec()).unwrap_or_default()
    }
}

/// A tile's fences, walls and power lines (`worldmesh::lines::line_meshes`), standing on its ground
/// (`side` × `side` heights, `cell` metres apart from `(x0, z0)`), or on their own feet where `heights`
/// is empty (a flat world). `lines` is `[kind, end, n, x, z…, base…]` a line, metres, and `gone` the
/// pieces broken. `undefined` with no lines.
#[wasm_bindgen]
pub fn line_meshes(heights: &[f32], side: u32, x0: f64, z0: f64, cell: f64, lines: &[f64], gone: &[u32]) -> Option<Lines> {
    use worldmesh::lines::Line;
    let ground = (!heights.is_empty()).then_some(worldmesh::relief::Ground { x0, z0, cell, side: side as usize, heights });
    let (mut at, mut list) = (0, Vec::new());
    while at < lines.len() {
        let [kind, end, n] = std::array::from_fn(|k| lines[at + k]);
        at += 3;
        let n = n as usize;
        let points = points_at(lines, &mut at, n);
        let base = lines[at..at + n].to_vec();
        at += n;
        list.push(Line { kind: kind as u8, points, base, end: end != 0.0 });
    }
    worldmesh::lines::line_meshes(&list, ground.as_ref(), &gone.iter().copied().collect()).map(Lines)
}

/// A tile's buildings drawn (`worldmesh::buildings`), each array taken once. Empty when there was nothing to draw.
#[wasm_bindgen]
pub struct Buildings(Option<worldmesh::buildings::BuildingMesh>);

#[wasm_bindgen]
impl Buildings {
    /// Whether there is anything to draw.
    pub fn some(&self) -> bool {
        self.0.is_some()
    }

    fn mesh(&mut self) -> &mut worldmesh::buildings::BuildingMesh {
        self.0.as_mut().expect("a tile with buildings")
    }

    #[wasm_bindgen(js_name = takePositions)]
    pub fn take_positions(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.mesh().positions)
    }

    #[wasm_bindgen(js_name = takeNormals)]
    pub fn take_normals(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.mesh().normals)
    }

    #[wasm_bindgen(js_name = takeColors)]
    pub fn take_colors(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.mesh().colors)
    }

    #[wasm_bindgen(js_name = takeCustom)]
    pub fn take_custom(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.mesh().custom)
    }

    #[wasm_bindgen(js_name = takeUvs)]
    pub fn take_uvs(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.mesh().uvs)
    }

    #[wasm_bindgen(js_name = takeIndices)]
    pub fn take_indices(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.mesh().indices)
    }

    #[wasm_bindgen(js_name = takeRanges)]
    pub fn take_ranges(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.mesh().ranges)
    }

    /// The sphere round it: middle and radius.
    pub fn bounds(&mut self) -> Vec<f64> {
        self.mesh().bounds.to_vec()
    }

    /// Whether its windows have glass.
    #[wasm_bindgen(js_name = hasGlass)]
    pub fn has_glass(&mut self) -> bool {
        self.mesh().glass.is_some()
    }

    fn glass(&mut self) -> &mut worldmesh::buildings::glass::GlassMesh {
        self.mesh().glass.as_mut().expect("glass")
    }

    #[wasm_bindgen(js_name = takeGlassPositions)]
    pub fn take_glass_positions(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.glass().positions)
    }

    #[wasm_bindgen(js_name = takeGlassNormals)]
    pub fn take_glass_normals(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.glass().normals)
    }

    #[wasm_bindgen(js_name = takeGlassColors)]
    pub fn take_glass_colors(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.glass().colors)
    }

    #[wasm_bindgen(js_name = takeGlassCustom)]
    pub fn take_glass_custom(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.glass().custom)
    }

    #[wasm_bindgen(js_name = takeGlassPanes)]
    pub fn take_glass_panes(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.glass().panes)
    }

    #[wasm_bindgen(js_name = glassBounds)]
    pub fn glass_bounds(&mut self) -> Vec<f64> {
        self.glass().bounds.to_vec()
    }
}

/// A tile's buildings and bridges drawn, with the glass of their windows (`worldmesh::buildings`).
/// `collision_*` and `look_*` are the tile's meshes (the look empty where it has none). `buildings` is
/// flat numbers a building: `[first, walls, roof, roof_kind, kind, wall_paint, roof_paint, wall_clad,
/// roof_clad, n, x, z…]` (a paint -1 where the importer knows none, the footprint in metres), then 0, or
/// 1 and its look: `[first, walls, roof, kind, front_x, front_z, n, x, z…, m, yards…]` (the footprint in
/// centimetres, the yards as `yardsOf` packs them, `m` numbers). `bridges` is `[first, steel]` a bridge,
/// and `destroyed` a flag a building for those to leave out. With `shell`, each building is only its
/// own walls and roof, as it is drawn from afar, with no glass (`worldmesh::buildings::shell_mesh`).
#[allow(clippy::too_many_arguments)]
#[wasm_bindgen]
pub fn building_meshes(collision_vertices: &[f32], collision_triangles: &[u32], look_vertices: &[f32], look_triangles: &[u32], with_look: bool, buildings: &[f64], bridges: &[u32], destroyed: &[u8], salt: i32, winter: bool, shell: bool) -> Buildings {
    use worldmesh::buildings::{Bridge, BuildingTile, Mesh, building_mesh, shell_mesh};
    let list = buildings_of(buildings);
    let bridges: Vec<Bridge> = bridges.chunks_exact(2).map(|b| Bridge { first: b[0], steel: b[1] }).collect();
    let flags: Vec<bool> = destroyed.iter().map(|&d| d != 0).collect();
    let tile = BuildingTile {
        buildings: &list,
        bridges: &bridges,
        collision: Mesh { vertices: collision_vertices, triangles: collision_triangles },
        look: with_look.then_some(Mesh { vertices: look_vertices, triangles: look_triangles }),
    };
    Buildings(if shell { shell_mesh(&tile, salt, &flags, winter) } else { building_mesh(&tile, salt, &flags, winter) })
}

/// A tile's buildings from the flat numbers `building_meshes` takes them in.
fn buildings_of(buildings: &[f64]) -> Vec<worldmesh::buildings::Building> {
    use worldmesh::buildings::{Building, LookRange};
    let mut list = Vec::new();
    let mut at = 0;
    while at < buildings.len() {
        let mut next = || {
            at += 1;
            buildings.get(at - 1).copied().unwrap_or(0.0)
        };
        let [first, walls, roof, roof_kind, kind, wall_paint, roof_paint, wall_clad, roof_clad] = std::array::from_fn(|_| next());
        let n = next() as usize;
        let footprint = (0..n).map(|_| [next(), next()]).collect();
        let paint = |p: f64| (p >= 0.0).then_some(p as u32);
        let look = (next() != 0.0).then(|| {
            let [first, walls, roof, kind, front_x, front_z] = std::array::from_fn(|_| next());
            let n = next() as usize;
            let footprint = (0..2 * n).map(|_| next() as i32).collect();
            let m = next() as usize;
            let yards: Vec<i32> = (0..m).map(|_| next() as i32).collect();
            LookRange { first: first as u32, walls: walls as u32, roof: roof as u32, kind: kind as u8, front: [front_x as i8, front_z as i8], footprint, yards: shared::interior::yards_of(&yards) }
        });
        list.push(Building { first: first as u32, walls: walls as u32, roof: roof as u32, roof_kind: roof_kind as u8, kind: kind as u8, paint: [paint(wall_paint), paint(roof_paint)], clad: [wall_clad as u8, roof_clad as u8], footprint, look });
    }
    list
}

/// Every building's colours and style, as `building_meshes` paints them (`worldmesh::buildings::building_styles`):
/// fourteen numbers a building, its wall and roof as `0xRRGGBB`, the patterns on its walls and roof, its
/// seed (a share of `SEED_MOST`), the foot of its walls and its plinth, its corner boards, and its frames'
/// and door's linear colours. The tile is passed as to `building_meshes`.
#[allow(clippy::too_many_arguments)]
#[wasm_bindgen]
pub fn building_styles(look_vertices: &[f32], look_triangles: &[u32], with_look: bool, buildings: &[f64], salt: i32, winter: bool) -> Vec<f64> {
    use worldmesh::buildings::{BuildingTile, Mesh};
    let list = buildings_of(buildings);
    let tile = BuildingTile { buildings: &list, bridges: &[], collision: Mesh { vertices: &[], triangles: &[] }, look: with_look.then_some(Mesh { vertices: look_vertices, triangles: look_triangles }) };
    let mut out = Vec::with_capacity(list.len() * 14);
    for (wall, roof, style) in worldmesh::buildings::building_styles(&tile, salt, winter) {
        out.extend([f64::from(wall), f64::from(roof), f64::from(style.wall), f64::from(style.roof), style.seed, style.foot, style.plinth, f64::from(style.corners)]);
        out.extend(style.frame);
        out.extend(style.door);
    }
    out
}

/// The windows and doors of one building, as the client draws them (`shared::windows::openings_exact`):
/// seventeen numbers each, its four corners, its wall's outward normal, 1 for a door, and its head
/// (`HEAD_*`). `vertices` and `triangles` are the tile's look, `[first, walls, roof]` the building's
/// range in it, `yards` as `yardsOf` packs them.
#[allow(clippy::too_many_arguments)]
#[wasm_bindgen]
pub fn look_openings(vertices: &[f32], triangles: &[u32], first: u32, walls: u32, roof: u32, kind: u8, front_x: i8, front_z: i8, yards: &[i32]) -> Vec<f64> {
    let look = shared::world::Look {
        vertices: vertices.chunks_exact(3).map(|v| [0, 1, 2].map(|k| worldmesh::js_round(f64::from(v[k]) * 100.0) as i32)).collect(),
        triangles: triangles.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect(),
        buildings: Vec::new(),
    };
    let mut out = Vec::new();
    for o in shared::windows::openings_exact(&look, [first, walls, roof], kind, [front_x, front_z], &shared::interior::yards_of(yards)) {
        out.extend(o.corners.iter().flatten());
        out.extend(o.normal);
        out.push(if o.door { 1.0 } else { 0.0 });
        out.push(f64::from(o.head));
    }
    out
}

/// A soup of a hurt building (`worldmesh::buildings::fracture`), each array taken once.
#[wasm_bindgen]
pub struct LookSoup(worldmesh::buildings::fracture::LookSoup);

#[wasm_bindgen]
impl LookSoup {
    #[wasm_bindgen(js_name = takePositions)]
    pub fn take_positions(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.0.positions)
    }

    #[wasm_bindgen(js_name = takeColors)]
    pub fn take_colors(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.0.colors)
    }

    #[wasm_bindgen(js_name = takeCustom)]
    pub fn take_custom(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.0.custom)
    }

    #[wasm_bindgen(js_name = takeUvs)]
    pub fn take_uvs(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.0.uvs)
    }
}

/// A hurt building's redraw packed in the renderer's vertex layout with flat normals
/// (`worldmesh::packed`), and the sphere round it: its vertices taken once.
#[wasm_bindgen]
pub struct PackedLook(worldmesh::packed::Packed);

#[wasm_bindgen]
impl PackedLook {
    #[wasm_bindgen(js_name = takeVertices)]
    pub fn take_vertices(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.0.vertices)
    }

    /// The sphere round the vertices, `x, y, z, radius` (metres).
    pub fn bounds(&self) -> Vec<f64> {
        self.0.bounds.to_vec()
    }
}

/// A building's style from the twelve numbers after its colours in `building_styles`.
fn style_of(style: &[f64]) -> worldmesh::buildings::Style {
    let at = |k: usize| style.get(k).copied().unwrap_or(0.0);
    worldmesh::buildings::Style { wall: at(0) as u8, roof: at(1) as u8, seed: at(2), foot: at(3), plinth: at(4), corners: at(5) as u8, frame: [at(6), at(7), at(8)], door: [at(9), at(10), at(11)] }
}

fn rgb(c: &[f64]) -> [f64; 3] {
    [c[0], c[1], c[2]]
}

/// A hurt building with a look, kept while it is redrawn (`worldmesh::buildings::fracture::Hurt`): its
/// facade, windows, overhang and details are worked out once, from its own triangles of the look.
#[wasm_bindgen]
pub struct HurtBuilding(worldmesh::buildings::fracture::Hurt);

#[wasm_bindgen]
impl HurtBuilding {
    /// The building whose own look is `vertices` and `triangles` (its walls, then its roof), a `kind`
    /// whose road lies `front` of it, on `footprint` (`x, z` pairs, centimetres) round `yards` (as
    /// `yardsOf` packs them), with `inside` (ten numbers a triangle, `interior_of`) standing in it, cut
    /// into the cells `origin` (centimetres) and `dims` with their `solid` and `roofed` flags.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(constructor)]
    pub fn new(vertices: &[f32], triangles: &[u32], walls: u32, roof: u32, kind: u8, front_x: i8, front_z: i8, footprint: &[i32], yards: &[i32], inside: &[i32], origin: &[i32], dims: &[u32], solid: &[u8], roofed: &[u8]) -> HurtBuilding {
        use worldmesh::buildings::{LookRange, Mesh, facade::InsidePiece, fracture::Cells};
        let range = LookRange { first: 0, walls, roof, kind, front: [front_x, front_z], footprint: footprint.to_vec(), yards: shared::interior::yards_of(yards) };
        let pieces = inside
            .chunks_exact(10)
            .map(|t| InsidePiece { poly: [0, 1, 2].map(|k| [0, 1, 2].map(|a| f64::from(t[k * 3 + a]) / 100.0)), kind: t[9] as u8 })
            .collect();
        let cells = Cells { origin: [origin[0], origin[1], origin[2]], dims: [dims[0] as usize, dims[1] as usize, dims[2] as usize], solid: solid.to_vec(), roof: roofed.to_vec() };
        HurtBuilding(worldmesh::buildings::fracture::hurt(&Mesh { vertices, triangles }, &range, pieces, cells))
    }

    /// The building with the cells `removed` gone and `dents` worn (cell and damage, in pairs), in
    /// `wall` and `roof` (linear colours) and `style` (as `building_styles` gives it, from its patterns on).
    pub fn fracture(&self, removed: &[u32], dents: &[f64], wall: &[f64], roof: &[f64], style: &[f64]) -> LookSoup {
        let removed: Vec<usize> = removed.iter().map(|&id| id as usize).collect();
        let dents: Vec<(usize, f64)> = dents.chunks_exact(2).map(|d| (d[0] as usize, d[1])).collect();
        LookSoup(self.0.fracture(&removed, &dents, rgb(wall), rgb(roof), &style_of(style)))
    }

    /// `fracture`, written straight into the renderer's vertex layout: what the look worker hands over.
    #[wasm_bindgen(js_name = fracturePacked)]
    pub fn fracture_packed(&self, removed: &[u32], dents: &[f64], wall: &[f64], roof: &[f64], style: &[f64]) -> PackedLook {
        let removed: Vec<usize> = removed.iter().map(|&id| id as usize).collect();
        let dents: Vec<(usize, f64)> = dents.chunks_exact(2).map(|d| (d[0] as usize, d[1])).collect();
        PackedLook(self.0.fracture_packed(&removed, &dents, rgb(wall), rgb(roof), &style_of(style)))
    }

    /// Whether opening `index` still stands with the cells `removed` gone (`openingStands` mirrors it).
    #[wasm_bindgen(js_name = openingStands)]
    pub fn opening_stands(&self, removed: &[u32], index: u32) -> bool {
        let removed: Vec<usize> = removed.iter().map(|&id| id as usize).collect();
        self.0.opening_stands(&removed, index as usize)
    }

    /// The part of the building in `cells`, cut out to fall whole about `pivot`, metres.
    pub fn chunk(&self, cells: &[u32], pivot: &[f64], wall: &[f64], roof: &[f64], style: &[f64]) -> LookSoup {
        let cells: Vec<usize> = cells.iter().map(|&id| id as usize).collect();
        LookSoup(self.0.chunk(&cells, rgb(pivot), rgb(wall), rgb(roof), &style_of(style)))
    }
}

/// The rasters of a tile's ground (`worldmesh::ground`), as `ground_maps` made them; each taken once.
#[wasm_bindgen]
#[derive(Default)]
pub struct GroundMaps {
    surface: Option<worldmesh::ground::surface::TileSurface>,
    gardens: Option<worldmesh::ground::gardens::GardenPlan>,
    grass: Option<worldmesh::ground::grass::GrassMask>,
    wet: Option<Vec<u8>>,
    shore: Option<worldmesh::ground::surface::Shore>,
    stones: Option<(Vec<u8>, usize)>,
}

#[wasm_bindgen]
impl GroundMaps {
    /// The surface grid's cells, `surfaceSide` a side; `undefined` when not asked for.
    #[wasm_bindgen(js_name = takeSurface)]
    pub fn take_surface(&mut self) -> Option<Vec<u8>> {
        self.surface.as_mut().map(|s| std::mem::take(&mut s.cells))
    }

    #[wasm_bindgen(js_name = surfaceSide)]
    pub fn surface_side(&self) -> u32 {
        self.surface.as_ref().map_or(0, |s| s.side as u32)
    }

    /// The gardens' items, six numbers each (`GardenPlan.items`).
    #[wasm_bindgen(js_name = takeGardenItems)]
    pub fn take_garden_items(&mut self) -> Option<Vec<f32>> {
        self.gardens.as_mut().map(|g| std::mem::take(&mut g.items))
    }

    /// The gardens' flower beds, eight numbers each (`GardenPlan.beds`).
    #[wasm_bindgen(js_name = takeGardenBeds)]
    pub fn take_garden_beds(&mut self) -> Option<Vec<f32>> {
        self.gardens.as_mut().map(|g| std::mem::take(&mut g.beds))
    }

    #[wasm_bindgen(js_name = grassSide)]
    pub fn grass_side(&self) -> u32 {
        self.grass.as_ref().map_or(0, |g| g.side as u32)
    }

    /// The grass mask's rows (`PackedGrassMask.rows`); `undefined` when not asked for.
    #[wasm_bindgen(js_name = takeGrassRows)]
    pub fn take_grass_rows(&mut self) -> Option<Vec<u32>> {
        self.grass.as_mut().map(|g| std::mem::take(&mut g.rows))
    }

    #[wasm_bindgen(js_name = takeGrassStarts)]
    pub fn take_grass_starts(&mut self) -> Option<Vec<u16>> {
        self.grass.as_mut().map(|g| std::mem::take(&mut g.starts))
    }

    #[wasm_bindgen(js_name = takeGrassShades)]
    pub fn take_grass_shades(&mut self) -> Option<Vec<u8>> {
        self.grass.as_mut().map(|g| std::mem::take(&mut g.shades))
    }

    /// How wet each texel is; `undefined` with no marsh or when not asked for.
    #[wasm_bindgen(js_name = takeWet)]
    pub fn take_wet(&mut self) -> Option<Vec<u8>> {
        self.wet.take()
    }

    /// The water's level near each cell of the shore, `shoreSide` a side; `undefined` with no water.
    #[wasm_bindgen(js_name = takeShore)]
    pub fn take_shore(&mut self) -> Option<Vec<f32>> {
        self.shore.as_mut().map(|s| std::mem::take(&mut s.levels))
    }

    #[wasm_bindgen(js_name = shoreSide)]
    pub fn shore_side(&self) -> u32 {
        self.shore.as_ref().map_or(0, |s| s.n as u32)
    }

    /// The stones texture's RGBA8 texels, `stonesSide` a side; `undefined` where it has none.
    #[wasm_bindgen(js_name = takeStones)]
    pub fn take_stones(&mut self) -> Option<Vec<u8>> {
        self.stones.as_mut().map(|s| std::mem::take(&mut s.0))
    }

    #[wasm_bindgen(js_name = stonesSide)]
    pub fn stones_side(&self) -> u32 {
        self.stones.as_ref().map_or(0, |s| s.1 as u32)
    }
}

/// Which rasters `ground_maps` makes: bits of its `want`.
const WANT_SURFACE: u32 = 1;
const WANT_GARDENS: u32 = 2;
const WANT_GRASS: u32 = 4;
const WANT_WET: u32 = 8;
const WANT_SHORE: u32 = 16;
const WANT_STONES: u32 = 32;
/// The grass without the forest's stands, as a tile with no trees is grown: the beds are those given.
const WANT_PLAIN_GRASS: u32 = 64;

/// Rings as flattened: `[count, (n, x, z…)…]`.
fn rings_at(data: &[f64], at: &mut usize) -> Vec<Vec<[f64; 2]>> {
    let count = data[*at] as usize;
    *at += 1;
    (0..count)
        .map(|_| {
            let n = data[*at] as usize;
            *at += 1;
            points_at(data, at, n)
        })
        .collect()
}

/// A tile's covers as flattened: `[kind, count, (n, x, z…)…]` each.
fn covers_of(data: &[f64]) -> Vec<worldmesh::ground::Cover> {
    let (mut at, mut out) = (0, Vec::new());
    while at < data.len() {
        let kind = data[at] as u8;
        at += 1;
        out.push(worldmesh::ground::Cover { kind, rings: rings_at(data, &mut at) });
    }
    out
}

/// A tile's ground rasters (`worldmesh::ground`), the ones `want` asks for. `covers` is `[kind, count,
/// (n, x, z…)…]` each; `roads` `[width, kind, n, x, z…]`; `rails` `[gauge, kind, decked, n, x, z…,
/// tops…]` (the deck's tops only where `decked`); `streams` `[width, n, x, z…]`; `buildings` `[kind,
/// front x, front z, n, x, z…, holes…]` with the holes as rings; `woods` four numbers a tree
/// (`woodsOf`), `graves` x and z each. The ground is as `relief_pixels` takes it, `heights` empty on a
/// flat world, and `water` the level over each sample, empty for none; `stones` empty for none.
/// `(x0, z0, size)` is the tile's square for the surface, gardens and grass, `wet_texels` the side of
/// the wetness map, `surface_cell` the side of a surface cell, metres, and `beds` the flower beds the
/// grass keeps out of when the gardens are not asked for (`gardenPlan`'s, eight numbers each).
#[allow(clippy::too_many_arguments)]
#[wasm_bindgen]
pub fn ground_maps(
    want: u32,
    covers: &[f64],
    roads: &[f64],
    rails: &[f64],
    streams: &[f64],
    buildings: &[f64],
    woods: &[f32],
    graves: &[f32],
    heights: &[f32],
    side: u32,
    gx0: f64,
    gz0: f64,
    cell: f64,
    water: &[f32],
    stones: &[u8],
    x0: f64,
    z0: f64,
    size: f64,
    wet_texels: u32,
    surface_cell: f64,
    beds: &[f32],
) -> GroundMaps {
    use worldmesh::ground::{forest, gardens, grass, surface};
    let ground = (!heights.is_empty()).then_some(worldmesh::relief::Ground { x0: gx0, z0: gz0, cell, side: side as usize, heights });
    let cover = covers_of(covers);
    let (mut at, mut road_list) = (0, Vec::new());
    while at < roads.len() {
        let (width, kind, n) = (roads[at], roads[at + 1] as u8, roads[at + 2] as usize);
        at += 3;
        road_list.push(surface::Road { width, kind, points: points_at(roads, &mut at, n) });
    }
    let (mut at, mut rail_list) = (0, Vec::new());
    while at < rails.len() {
        let (gauge, kind, decked, n) = (rails[at], rails[at + 1] as u8, rails[at + 2] != 0.0, rails[at + 3] as usize);
        at += 4;
        let points = points_at(rails, &mut at, n);
        let tops = decked.then(|| {
            let tops = rails[at..at + n].to_vec();
            at += n;
            tops
        });
        rail_list.push(surface::Rail { gauge, kind, points, tops });
    }
    let (mut at, mut stream_list) = (0, Vec::new());
    while at < streams.len() {
        let (width, n) = (streams[at], streams[at + 1] as usize);
        at += 2;
        stream_list.push(grass::Stream { width, points: points_at(streams, &mut at, n) });
    }
    let (mut at, mut plots) = (0, Vec::new());
    while at < buildings.len() {
        let (kind, front, n) = (buildings[at] as u8, [buildings[at + 1], buildings[at + 2]], buildings[at + 3] as usize);
        at += 4;
        let footprint = points_at(buildings, &mut at, n);
        plots.push(gardens::Plot { footprint, holes: rings_at(buildings, &mut at), kind, front });
    }
    let tile = surface::SurfaceTile { cover: &cover, roads: &road_list, rails: &rail_list, water };
    let mut out = GroundMaps::default();
    let tile_surface = (want & (WANT_SURFACE | WANT_GARDENS) != 0).then(|| surface::raster_surface(&tile, x0, z0, size, ground.as_ref(), surface_cell));
    if want & WANT_GARDENS != 0 {
        // The gardens stand on the physics' surface grid, whatever `surface_cell` the surface was asked at.
        let grid = if surface_cell == surface::SURFACE_CELL { None } else { Some(surface::raster_surface(&tile, x0, z0, size, ground.as_ref(), surface::SURFACE_CELL)) };
        out.gardens = Some(gardens::garden_plan(&cover, &plots, grid.as_ref().or(tile_surface.as_ref()).unwrap(), woods, graves));
    }
    if want & WANT_GRASS != 0 {
        let stands = forest::forest_of(woods, x0, z0, size);
        let beds = out.gardens.as_ref().map_or(beds, |g| &g.beds[..]);
        out.grass = Some(grass::grass_mask(&tile, &plots, &stream_list, x0, z0, size, ground.as_ref(), Some(&stands), beds, grass::GRASS_CELL));
    } else if want & WANT_PLAIN_GRASS != 0 {
        out.grass = Some(grass::grass_mask(&tile, &plots, &stream_list, x0, z0, size, ground.as_ref(), None, beds, grass::GRASS_CELL));
    }
    if want & WANT_SURFACE != 0 {
        out.surface = tile_surface;
    }
    if want & WANT_WET != 0 {
        // Over the ground's square, or `(x0, z0, size)` where there is none.
        let (wx, wz, ws) = ground.as_ref().map_or((x0, z0, size), |g| (g.x0, g.z0, g.cell * (g.side as f64 - 1.0)));
        out.wet = worldmesh::ground::wetness_pixels(&cover, wx, wz, ws, wet_texels as usize);
    }
    if let Some(ground) = &ground
        && want & (WANT_SHORE | WANT_STONES) != 0
    {
        let shore = surface::shore_of(ground, water, surface::SHORE_CELLS);
        if want & WANT_STONES != 0 {
            out.stones = surface::stones_pixels((!stones.is_empty()).then_some(stones), &cover, shore.as_ref(), ground);
        }
        if want & WANT_SHORE != 0 {
            out.shore = shore;
        }
    }
    out
}

/// The texels of an `n`-texel square over a tile that take another's cover (`worldmesh::ground::fray_moves`):
/// `[to, from]` pairs. `covers` as `ground_maps` takes them.
#[wasm_bindgen]
pub fn fray_moves(covers: &[f64], x0: f64, z0: f64, size: f64, n: u32) -> Vec<i32> {
    worldmesh::ground::fray_moves(&covers_of(covers), x0, z0, size, n as usize)
}

/// The stands of a tile (`worldmesh::ground::forest::forest_of`): three shares a cell of its forest grid.
#[wasm_bindgen]
pub fn forest_of(woods: &[f32], x0: f64, z0: f64, size: f64) -> Vec<f32> {
    worldmesh::ground::forest::forest_of(woods, x0, z0, size).shares
}
