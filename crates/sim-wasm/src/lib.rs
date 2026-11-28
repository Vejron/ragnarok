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
/// aim yaw, aim pitch, boost, hop]`, flags as 0 or 1.
pub const CONTROLS_LEN: usize = 10;

fn controls_to(controls: &CarControls) -> Vec<f32> {
    let flag = |b: bool| if b { 1.0 } else { 0.0 };
    let [yaw, pitch] = controls.aim.unwrap_or_default();
    vec![controls.throttle, controls.steer, flag(controls.handbrake), controls.lift, flag(controls.powered), flag(controls.aim.is_some()), yaw, pitch, flag(controls.boost), flag(controls.hop)]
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
    pub fn step_character(&self, state: &mut [f64], seq: u32, strafe: i8, forward: i8, yaw: i16, buttons: u16, pitch: i16, view: u16, slot: u8, dt: f32, speed_scale: f32, armed: bool) {
        let mut character = read(state);
        let input = InputFrame { seq, strafe, forward, yaw, buttons, pitch, view, slot, collective: 0 };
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
    pub fn controls_for(kind: u8, strafe: i8, forward: i8, yaw: i16, pitch: i16, buttons: u16, collective: u8) -> Vec<f32> {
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
    for window in shared::windows::openings_round(&look, [0, count, 0], kind, [front_x, front_z], &yards_of(yards)) {
        out.extend(window.corners.iter().flatten());
        out.extend(window.normal);
        out.push(if window.door { 1.0 } else { 0.0 });
        out.push(f32::from(window.head));
    }
    out
}

/// A building's yards (`Building::holes`) from the flat numbers they cross in: for each yard how
/// many corners it has, then its corners as `x, z` pairs, centimetres.
fn yards_of(flat: &[i32]) -> Vec<Vec<[i32; 2]>> {
    let mut yards = Vec::new();
    let mut at = 0;
    while at < flat.len() {
        let corners = flat[at].max(0) as usize;
        let Some(ring) = flat.get(at + 1..at + 1 + 2 * corners) else { break };
        yards.push(ring.chunks_exact(2).map(|p| [p[0], p[1]]).collect());
        at += 1 + 2 * corners;
    }
    yards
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
    let (walls, roof) = (tris(walls), tris(roof));
    let mut look = shared::world::Look::default();
    for t in &walls {
        let base = look.vertices.len() as u32;
        look.vertices.extend([[t[0], t[1], t[2]], [t[3], t[4], t[5]], [t[6], t[7], t[8]]]);
        look.triangles.push([base, base + 1, base + 2]);
    }
    let yards = yards_of(yards);
    let windows = shared::windows::openings_round(&look, [0, walls.len() as u32, 0], kind, [front_x, front_z], &yards);
    let ring: Vec<[i32; 2]> = footprint.chunks_exact(2).map(|p| [p[0], p[1]]).collect();
    let mut out = Vec::new();
    for part in shared::interior::rooms(&ring, &yards, &walls, &roof, &windows, kind) {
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
        let controls = CarControls { throttle: -0.5, steer: 1.0, handbrake: true, lift: -1.0, powered: true, aim: Some([0.25, -1.5]), boost: false, hop: true };
        let numbers = controls_to(&controls);
        assert_eq!(numbers.len(), CONTROLS_LEN);
        assert_eq!(controls_from(&numbers), controls);
        assert_eq!(controls_from(&controls_to(&CarControls::IDLE)), CarControls::IDLE);
    }

    #[test]
    fn a_character_survives_the_trip_through_numbers() {
        let character = Character { position: [1.5, -2.25, 1e-3], yaw: -3.0, vy: 6.5, grounded: true, knock: [0.1, -7.0], ride: 4_000_001, prone: false, chute: true, spent: 4321, winded: true, lost: 0b1010, down: 77, skis: true, ski_strain: 9, swimming: true, ghost: true };
        let mut state = [0.0; CHARACTER_LEN];
        write(&character, &mut state);
        assert_eq!(read(&state), character);
    }
}
