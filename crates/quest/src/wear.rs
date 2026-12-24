//! How a car shows the crash damage the server reports (the browser's `carwear.ts`): lamps that
//! break, a windscreen that cracks, bumpers that come off, doors that swing open as the server says
//! and come off, wheels that lean and roll away, and dents where it was hit. Everything follows the
//! vehicle's `damage` (`DAMAGE_*`) and `doors`, so a car first seen battered is drawn so, with
//! nothing thrown; what comes off later is thrown into the debris. A car put back as new is whole.

use crate::turret::Moved;
use anyhow::Result;
use shared::protocol::{DAMAGE_FRONT, DAMAGE_LEFT, DAMAGE_REAR, DAMAGE_RIGHT, DAMAGE_WHEELS, WHEEL_GONE};
use shared::quat::{NO_TURN, rotate};
use shared::vehicles::{Hang, MAX_DOORS, vehicle_def};
use std::collections::HashMap;
use std::sync::Arc;
use vkengine::debris::{Debris, Reach};
use vkengine::engine::{Body, Engine, Finish, MeshData, ShapeId};
use vkengine::models::{GLASS, Model};

pub use looks::wear::LIGHTS_BREAK;
use looks::wear::{BUMPER_FALLS, DENT_REACH, DOOR_FALLS, DOOR_FOLLOW, FLING, FLUNG_KEEPS, GLASS_CRACKS, MAX_CAMBER, MAX_DENT, TORN_KEEPS, WRECK_OUT, WRECK_UP};
/// The materials of the lamps at the front and the back.
pub const LAMP: &str = "lamp";
const RED: &str = "red";
/// The colours of a broken lamp and of cracked glass, sRGB bytes.
const BROKEN: [u8; 3] = bytes(looks::wear::BROKEN);
const CRACKED: [u8; 3] = bytes(looks::wear::CRACKED);

/// An sRGB colour (0xrrggbb) as its three bytes.
const fn bytes(colour: u32) -> [u8; 3] {
    [(colour >> 16) as u8, (colour >> 8) as u8, colour as u8]
}
/// The nodes a model's doors hang in, by their index in `VehicleDef::doors`: the driver's on the left,
/// the passenger's, and the back one.
const DOORS: [&str; MAX_DOORS] = ["door_FL", "door_FR", "door_B"];

/// Which of a vehicle's doors, its index in `VehicleDef::doors`, the node at `path` is part of.
pub fn door_at(path: &[&str]) -> Option<usize> {
    DOORS.iter().position(|door| path.contains(door))
}

/// A piece of a car that can come off: its shape about `at` (its middle, or a door's hinge, metres
/// in the model's frame) and how far it reaches about that.
#[derive(Clone)]
pub struct Piece {
    pub shape: ShapeId,
    pub at: [f32; 3],
    pub reach: Arc<Reach>,
}

/// A piece of the body that comes off at `threshold` damage to `side`, thrown towards `away` (the
/// car's frame). On the car it is drawn by `on`, in the model's frame, so that the marks on the
/// body are on it too; thrown, by its piece about its own middle.
#[derive(Clone)]
struct Panel {
    on: ShapeId,
    piece: Piece,
    side: usize,
    threshold: u8,
    away: [f32; 3],
}

/// A door hung on its hinge: its shape and its glass about the hinge, how far it swings, radians, what
/// it turns on, the side it opens to, -1 to the left, and whether it is the rear car's of a vehicle
/// built of two.
#[derive(Clone)]
struct Door {
    piece: Piece,
    panes: Option<ShapeId>,
    swing: f32,
    hang: Hang,
    side: f32,
    behind: bool,
}

/// What of a car kind's model is drawn apart, to show its wear; of any other kind with doors, those alone.
#[derive(Clone, Default)]
pub struct Kit {
    /// The front and the rear lamps, whole and broken.
    lamps: [Option<(ShapeId, ShapeId)>; 2],
    /// The panes as cracked glass.
    cracked: Option<ShapeId>,
    panels: Vec<Panel>,
    doors: [Option<Door>; MAX_DOORS],
}

/// A car kind's model taken apart: its body without what comes off, its panes, and the rest.
pub struct Apart {
    pub body: MeshData,
    pub panes: Option<MeshData>,
    pub kit: Kit,
}

/// `mesh` with every vertex in `colour` (sRGB), unpainted: a broken lamp, cracked glass.
fn recoloured(mesh: &MeshData, colour: [u8; 3]) -> MeshData {
    let mut mesh = mesh.clone();
    for vertex in &mut mesh.vertices {
        vertex.colour = [colour[0], colour[1], colour[2], 255];
        vertex.normal[3] = 0;
    }
    mesh
}

/// `mesh` moved by `by`, metres.
fn shifted(mut mesh: MeshData, by: [f32; 3]) -> MeshData {
    for vertex in &mut mesh.vertices {
        vertex.position = std::array::from_fn(|k| vertex.position[k] + by[k]);
    }
    mesh.centre = std::array::from_fn(|k| mesh.centre[k] + by[k]);
    mesh
}

/// The triangles of `mesh` whose middles `inside` says yes to, and the rest.
pub fn split(mesh: &MeshData, inside: impl Fn([f32; 3]) -> bool) -> (MeshData, MeshData) {
    let (mut kept, mut cut) = (MeshData::default(), MeshData::default());
    for triangle in mesh.indices.chunks_exact(3) {
        let corners = [0, 1, 2].map(|k| mesh.vertices[triangle[k] as usize]);
        let middle = std::array::from_fn(|k| corners.iter().map(|corner| corner.position[k]).sum::<f32>() / 3.0);
        let into = if inside(middle) { &mut cut } else { &mut kept };
        let first = into.vertices.len() as u32;
        into.vertices.extend(corners);
        into.indices.extend([first, first + 1, first + 2]);
    }
    for part in [&mut kept, &mut cut] {
        bound(part);
    }
    (kept, cut)
}

/// Sets `mesh`'s middle and reach from its vertices.
fn bound(mesh: &mut MeshData) {
    let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
    for vertex in &mesh.vertices {
        for k in 0..3 {
            low[k] = low[k].min(vertex.position[k]);
            high[k] = high[k].max(vertex.position[k]);
        }
    }
    if mesh.vertices.is_empty() {
        return;
    }
    mesh.centre = std::array::from_fn(|k| (low[k] + high[k]) * 0.5);
    mesh.radius = mesh.vertices.iter().map(|vertex| (0..3).map(|k| (vertex.position[k] - mesh.centre[k]).powi(2)).sum::<f32>().sqrt()).fold(0.0, f32::max);
}

/// `mesh` made a piece about its own middle, in the engine.
fn piece(engine: &mut Engine, mesh: MeshData) -> Result<Piece> {
    let at = mesh.centre;
    let mesh = shifted(mesh, at.map(|k| -k));
    piece_about(engine, mesh, at)
}

/// `mesh`, already about `at`, made a piece in the engine.
fn piece_about(engine: &mut Engine, mesh: MeshData, at: [f32; 3]) -> Result<Piece> {
    let reach = Arc::new(Reach::of(&mesh.vertices.iter().map(|vertex| vertex.position).collect::<Vec<_>>()));
    Ok(Piece { shape: engine.add_shape(&mesh)?, at, reach })
}

/// A car kind's model cut up, before it goes to the engine: its body without what comes off, its
/// panes, its front and rear lamps, its bumpers (and its doors, when they are not hung on hinges)
/// each with its side, the damage it comes off at and the way it is thrown, and its hung doors,
/// each about its hinge with its glass and the hinge, metres in the model's frame.
pub struct Cut {
    pub body: MeshData,
    pub panes: Option<MeshData>,
    pub lamps: [Option<MeshData>; 2],
    pub panels: Vec<(MeshData, usize, u8, [f32; 3])>,
    pub doors: [Option<HungDoor>; MAX_DOORS],
}

/// A hung door cut out: its shape and its glass about its hinge, and the hinge, metres in the
/// model's frame.
pub type HungDoor = (MeshData, Option<MeshData>, [f32; 3]);

/// The doors of `model`, of kind `kind`, that hang on hinges, each cut out about its hinge.
pub fn hung(model: &Model, kind: u8) -> Result<[Option<HungDoor>; MAX_DOORS]> {
    let mut doors = [const { None }; MAX_DOORS];
    for (n, door) in doors.iter_mut().enumerate().take(vehicle_def(kind).doors.len()) {
        let Some(hinge) = model.origin(DOORS[n]) else { continue };
        let about = hinge.map(|k| -k);
        let mesh = shifted(model.part(|path| path.contains(&DOORS[n]), |material| material != GLASS)?, about);
        let glass = model.part(|path| path.contains(&DOORS[n]), |material| material == GLASS).ok().map(|glass| shifted(glass, about));
        *door = Some((mesh, glass, hinge));
    }
    Ok(doors)
}

/// Where a panel is cut out of a body: the side it is on, the damage it comes off at, the way it is
/// thrown, and which triangles' middles (in the entity's frame) are in it.
type Cutting<'a> = (usize, u8, [f32; 3], &'a dyn Fn([f32; 3]) -> bool);

/// Cuts the model of car kind `kind` up: `still` says which of its nodes do not move on it (by
/// their names, outermost first), and its origin is `centre` metres under the entity's place.
pub fn cut(model: &Model, kind: u8, centre: f32, still: &dyn Fn(&[&str]) -> bool) -> Result<Cut> {
    let def = vehicle_def(kind);
    let doors = hung(model, kind)?;
    let on_body = |path: &[&str]| still(path) && door_at(path).is_none_or(|n| doors[n].is_none());
    let mut body = model.part(on_body, |material| material != GLASS && material != LAMP && material != RED)?;
    let panes = model.part(on_body, |material| material == GLASS).ok();
    let lamps = [LAMP, RED].map(|material| model.part(on_body, |made| made == material).ok());
    // The boxes the panels are cut by are in the entity's frame, whose middle is `centre` over the model's origin.
    let [hx, hy, hz] = def.half_extents();
    let boxes: [Cutting; 4] = [
        (DAMAGE_FRONT, BUMPER_FALLS, [0.0, 0.4, -1.0], &|p| p[2] < -hz + 0.3 && p[1] < hy * 0.2),
        (DAMAGE_REAR, BUMPER_FALLS, [0.0, 0.4, 1.0], &|p| p[2] > hz - 0.3 && p[1] < hy * 0.2),
        (DAMAGE_LEFT, DOOR_FALLS, [-1.0, 0.4, 0.0], &|p| p[0] < -hx + 0.18 && p[2].abs() < hz * 0.4 && p[1] > -hy),
        (DAMAGE_RIGHT, DOOR_FALLS, [1.0, 0.4, 0.0], &|p| p[0] > hx - 0.18 && p[2].abs() < hz * 0.4 && p[1] > -hy),
    ];
    let mut panels = Vec::new();
    for (side, threshold, away, inside) in boxes {
        // A car whose doors hang on hinges loses them as the server says, not cut out of its body.
        if threshold == DOOR_FALLS && doors.iter().any(Option::is_some) {
            continue;
        }
        let (kept, cut) = split(&body, |p| inside([p[0], p[1] - centre, p[2]]));
        if cut.indices.is_empty() {
            continue;
        }
        body = kept;
        panels.push((cut, side, threshold, away));
    }
    Ok(Cut { body, panes, lamps, panels, doors })
}

/// Takes the model of car kind `kind` apart (`cut`) into the engine: its lamps whole and broken,
/// its panes cracked, its bumpers and its hung doors are shapes of their own; what is left is its
/// body.
pub fn apart(engine: &mut Engine, model: &Model, kind: u8, centre: f32, still: &dyn Fn(&[&str]) -> bool) -> Result<Apart> {
    let Cut { body, panes, lamps: lamp_meshes, panels: panel_meshes, doors: door_meshes } = cut(model, kind, centre, still)?;
    let mut lamps = [None, None];
    for (slot, lamp) in lamp_meshes.iter().enumerate() {
        if let Some(lamp) = lamp {
            lamps[slot] = Some((engine.add_shape(lamp)?, engine.add_shape(&recoloured(lamp, BROKEN))?));
        }
    }
    let cracked = panes.as_ref().map(|panes| engine.add_shape(&recoloured(panes, CRACKED))).transpose()?;
    let mut panels = Vec::new();
    for (mesh, side, threshold, away) in panel_meshes {
        panels.push(Panel { on: engine.add_shape(&mesh)?, piece: piece(engine, mesh)?, side, threshold, away });
    }
    let doors = hang(engine, kind, door_meshes)?;
    Ok(Apart { body, panes, kit: Kit { lamps, cracked, panels, doors } })
}

/// The cut-out doors `meshes` of a vehicle of `kind`, hung in the engine.
fn hang(engine: &mut Engine, kind: u8, meshes: [Option<HungDoor>; MAX_DOORS]) -> Result<[Option<Door>; MAX_DOORS]> {
    let def = vehicle_def(kind);
    let mut doors = [const { None }; MAX_DOORS];
    for ((mesh, hung), out) in meshes.into_iter().zip(def.doors).zip(&mut doors) {
        let Some((mesh, glass, hinge)) = mesh else { continue };
        *out = Some(Door {
            piece: piece_about(engine, mesh, hinge)?,
            panes: glass.map(|glass| engine.add_shape(&glass)).transpose()?,
            swing: hung.swing,
            hang: hung.hang,
            side: hung.side(),
            behind: def.spec.rear.is_some_and(|rear| hung.hinge[2] > rear.joint[2]),
        });
    }
    Ok(doors)
}

impl Kit {
    /// The doors alone of `model`, of a kind that is no car and shows no other wear.
    pub fn doors(engine: &mut Engine, model: &Model, kind: u8) -> Result<Kit> {
        Ok(Kit { doors: hang(engine, kind, hung(model, kind)?)?, ..Kit::default() })
    }

    /// The hinge of hung door `n`, metres in the model's frame, and whether it is the rear car's of a
    /// vehicle built of two, if it has one.
    pub fn hinge(&self, n: usize) -> Option<([f32; 3], bool)> {
        self.doors.get(n)?.as_ref().map(|door| (door.piece.at, door.behind))
    }
}

/// How far wheel `slot` (front left, front right, rear left, rear right) leans out, radians, by
/// `damage`: left wheels to the left, right ones to the right.
pub fn camber(damage: Option<&[u8]>, slot: usize) -> f32 {
    let value = damage.and_then(|damage| damage.get(DAMAGE_WHEELS + slot)).copied().unwrap_or(0);
    (if slot.is_multiple_of(2) { 1.0 } else { -1.0 }) * MAX_CAMBER * f32::from(value) / f32::from(WHEEL_GONE)
}

/// What has become of one car in sight.
#[derive(Clone, Copy, Debug, Default)]
struct Worn {
    /// The side damage already dented in.
    applied: [u8; 4],
    /// The panels gone, a bit each; the doors and the wheels gone.
    panels: u32,
    doors: u8,
    wheels: u8,
    /// How far each door is open, radians.
    door_angle: [f32; MAX_DOORS],
    /// Whether this is the first frame it is seen: what it has lost by then is not thrown.
    fresh: bool,
    seen: bool,
}

/// A car this frame: how it is placed, moving and hurt, and its doors (`Doors`: the left's, the right's
/// and the back one's share of their swing open, and the bits of those gone).
pub struct Car<'a> {
    pub id: u32,
    pub kind: u8,
    pub position: [f64; 3],
    pub orientation: [f32; 4],
    pub velocity: [f32; 3],
    /// The ground under it, metres, for what comes off.
    pub ground: f64,
    pub damage: Option<&'a [u8]>,
    pub doors: ([f32; MAX_DOORS], u8),
    /// How the rear car of one built of two is bent (`Lay::rear`); not moved for any other.
    pub rear: Moved,
    /// Whether the player sits in it, who sees out through its panes.
    pub ridden: bool,
    /// How far on its lamps are, 0 to 1 (`lamps::Headlights`): whole lamps glow with it.
    pub lit: f32,
    /// How much is seen through its panes (`models::seen_through`).
    pub clear: f32,
    /// Whether it has gone up (`FLAG_WRECKED`): its doors are blown off.
    pub wrecked: bool,
}

/// A dent to press into a car: where on its model and which way in, its reach and its depth, metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dent {
    pub at: [f32; 3],
    pub way: [f32; 3],
    pub reach: f32,
    pub depth: f32,
}

/// The wear of every car in sight.
#[derive(Default)]
pub struct Wears {
    cars: HashMap<u32, Worn>,
    /// The dice the dents are scattered by: the same every run.
    dice: u32,
}

impl Wears {
    fn roll(&mut self, low: f32, high: f32) -> f32 {
        self.dice = self.dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        low + (self.dice >> 8) as f32 / 16_777_216.0 * (high - low)
    }

    /// One frame of `seconds` of `car`, of the kind `kit` takes apart, its model's origin `centre`
    /// metres under its place: what of it is drawn apart is added to `bodies`, its bumpers in
    /// `finish.0` (the body's, marks and all), each door in its own of `finish.1` (the body's marks
    /// about its hinge) and its panes, which the player sitting in it does not see; what came off
    /// since the last frame is thrown into `debris`, clean; and the dents its sides took since are
    /// returned.
    #[allow(clippy::too_many_arguments)]
    pub fn car(&mut self, car: &Car, kit: &Kit, centre: f32, finish: (Finish, [Finish; MAX_DOORS]), panes: Option<ShapeId>, seconds: f32, debris: &mut Debris, bodies: &mut Vec<Body>) -> Vec<Dent> {
        let (finish, door_finish) = finish;
        let clean = Finish { scars: vkengine::engine::Scars { first: 0, count: 0, grime: finish.scars.grime }, ..finish };
        let known = self.cars.contains_key(&car.id);
        let mut worn = self.cars.remove(&car.id).unwrap_or_default();
        worn.seen = true;
        worn.fresh = !known;
        let damage = car.damage.unwrap_or(&[]);
        let at = |slot: usize| damage.get(slot).copied().unwrap_or(0);
        let total: u32 = (0..4).chain(DAMAGE_WHEELS..DAMAGE_WHEELS + 4).map(|slot| u32::from(at(slot))).sum();
        if total == 0 && car.doors.1 == 0 && !car.wrecked {
            // Put back as new, or never hurt.
            worn = Worn { door_angle: worn.door_angle, fresh: worn.fresh, seen: true, ..Worn::default() };
        }
        let place = |point: [f32; 3]| -> [f64; 3] {
            let turned = rotate(car.orientation, point);
            std::array::from_fn(|k| car.position[k] + f64::from(turned[k]))
        };
        let flung = |wears: &mut Self, away: [f32; 3], keeps: f32| -> [f32; 3] {
            let way = rotate(car.orientation, away);
            let speed = wears.roll(FLING[0], FLING[1]);
            std::array::from_fn(|k| car.velocity[k] * keeps + way[k] * speed)
        };
        let blown = |wears: &mut Self, away: [f32; 3]| -> [f32; 3] {
            let way = rotate(car.orientation, away);
            let (speed, up) = (wears.roll(WRECK_OUT[0], WRECK_OUT[1]), wears.roll(WRECK_UP[0], WRECK_UP[1]));
            std::array::from_fn(|k| car.velocity[k] + way[k] * speed + if k == 1 { up } else { 0.0 })
        };
        // Dents where a side's damage grew, about the middle of that side, scattered along it.
        let [hx, hy, hz] = vehicle_def(car.kind).half_extents();
        let mut dents = Vec::new();
        for side in 0..4 {
            let value = at(side);
            if value > worn.applied[side] {
                let amount = f32::from(value - worn.applied[side]) / 255.0;
                let (along, up) = (self.roll(-0.6, 0.6), self.roll(-0.3, 0.3) * hy);
                let (point, way) = match side {
                    DAMAGE_FRONT => ([along * hx, up, -hz], [0.0, 0.0, 1.0]),
                    DAMAGE_REAR => ([along * hx, up, hz], [0.0, 0.0, -1.0]),
                    DAMAGE_LEFT => ([-hx, up, along * hz], [1.0, 0.0, 0.0]),
                    _ => ([hx, up, along * hz], [-1.0, 0.0, 0.0]),
                };
                dents.push(Dent { at: [point[0], point[1] + centre, point[2]], way, reach: DENT_REACH, depth: MAX_DENT * amount.min(1.0) });
                worn.applied[side] = value;
            }
        }
        // Panels that come off, thrown from where they hang now.
        for (n, panel) in kit.panels.iter().enumerate() {
            let bit = 1 << n;
            if worn.panels & bit == 0 && at(panel.side) >= panel.threshold {
                worn.panels |= bit;
                if known {
                    let velocity = flung(self, panel.away, FLUNG_KEEPS);
                    debris.toss(panel.piece.shape, panel.piece.reach.clone(), place(panel.piece.at), car.orientation, velocity, car.ground, clean);
                }
            }
            if worn.panels & bit == 0 {
                bodies.push(Body { shape: panel.on, position: car.position, orientation: car.orientation, scale: 1.0, glow: 0.0, finish });
            }
        }
        // Doors swing towards how far open the server says, and one gone is thrown off.
        let follow = 1.0 - (-DOOR_FOLLOW * seconds).exp();
        for (n, door) in kit.doors.iter().enumerate() {
            let Some(door) = door else { continue };
            let bit = 1 << n;
            if car.doors.1 & bit == 0 && !car.wrecked {
                worn.doors &= !bit;
            } else if worn.doors & bit == 0 {
                worn.doors |= bit;
                if known {
                    // One that was standing open was torn off by what it snagged on, and stays there;
                    // a shut one is thrown off with the car; a wreck's are blown off, out and up.
                    let torn = worn.door_angle[n] > 0.2 * door.swing;
                    let away = if door.hang == Hang::Back { rotate(car.rear.turn, [0.0, 0.4, 1.0]) } else { [door.side, 0.4, 0.0] };
                    let velocity = if car.wrecked { blown(self, away) } else { flung(self, away, if torn { TORN_KEEPS } else { FLUNG_KEEPS }) };
                    let (position, turn) = swung(door, worn.door_angle[n], &car.rear).on(car.position, car.orientation);
                    debris.toss(door.piece.shape, door.piece.reach.clone(), position, turn, velocity, car.ground, clean);
                }
            }
            if worn.doors & bit != 0 {
                continue;
            }
            let want = car.doors.0[n] * door.swing;
            let angle = worn.door_angle[n] + (want - worn.door_angle[n]) * follow;
            worn.door_angle[n] = if (want - angle).abs() < 1e-3 { want } else { angle };
            let (position, orientation) = swung(door, worn.door_angle[n], &car.rear).on(car.position, car.orientation);
            bodies.push(Body { shape: door.piece.shape, position, orientation, scale: 1.0, glow: 0.0, finish: door_finish[n] });
            if let Some(glass) = door.panes.filter(|_| !car.ridden) {
                bodies.push(Body { shape: glass, position, orientation, scale: 1.0, glow: 0.0, finish: Finish::PLAIN.seen_through(car.clear) });
            }
        }
        // Lamps whole or broken, and the panes whole or cracked.
        for (slot, lamp) in kit.lamps.iter().enumerate() {
            let Some((whole, broken)) = lamp else { continue };
            let side = if slot == 0 { DAMAGE_FRONT } else { DAMAGE_REAR };
            let (shape, glow) = match at(side) >= LIGHTS_BREAK {
                true => (*broken, 0.0),
                false => (*whole, car.lit * if slot == 0 { crate::lamps::LAMP_GLOW } else { crate::lamps::RED_GLOW }),
            };
            bodies.push(Body { shape, position: car.position, orientation: car.orientation, scale: 1.0, glow, finish: Finish::PLAIN });
        }
        if let Some(panes) = panes.filter(|_| !car.ridden) {
            let shape = kit.cracked.filter(|_| at(DAMAGE_FRONT) >= GLASS_CRACKS).unwrap_or(panes);
            bodies.push(Body { shape, position: car.position, orientation: car.orientation, scale: 1.0, glow: 0.0, finish: Finish::PLAIN.seen_through(car.clear) });
        }
        self.cars.insert(car.id, worn);
        dents
    }

    /// Wheel `slot` of car `id` is gone: true the first frame it is, for it to be thrown, unless the
    /// car was first seen without it. Asked after `car` in the frame.
    pub fn wheel_gone(&mut self, id: u32, slot: usize) -> bool {
        let Some(worn) = self.cars.get_mut(&id) else { return false };
        let bit = 1 << slot;
        let first = worn.wheels & bit == 0;
        worn.wheels |= bit;
        first && !worn.fresh
    }

    /// Wheel `slot` of car `id` is on.
    pub fn wheel_on(&mut self, id: u32, slot: usize) {
        if let Some(worn) = self.cars.get_mut(&id) {
            worn.wheels &= !(1 << slot);
        }
    }

    /// Forgets those not seen since the last sweep.
    pub fn sweep(&mut self) {
        self.cars.retain(|_, worn| std::mem::take(&mut worn.seen));
    }

    /// Lets everything go, for a new session.
    pub fn forget(&mut self) {
        self.cars.clear();
    }
}

/// How `door` hangs open by `angle` radians on its hinge: one hung on the left swings out to the left,
/// about +y on an upright hinge and about the car's length for a gull wing, which lifts up and out. The
/// rear car of a vehicle built of two, bent by `rear`, carries its own.
fn swung(door: &Door, angle: f32, rear: &Moved) -> Moved {
    let (sin, cos) = (door.side * angle * 0.5).sin_cos();
    let mut quat = NO_TURN;
    quat[if matches!(door.hang, Hang::Roof { .. }) { 2 } else { 1 }] = sin;
    quat[3] = cos;
    let hung = Moved { turn: quat, offset: door.piece.at };
    if door.behind { hung.on_top_of(rear) } else { hung }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::consts::{KIND_BV206, KIND_JEEP, KIND_VOLVO_240};

    fn model(file: &str) -> Vec<u8> {
        std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../client/public/models/{file}.glb"))).unwrap()
    }

    fn wheelless(path: &[&str]) -> bool {
        !path.iter().any(|name| name.starts_with("wheel"))
    }

    #[test]
    fn a_saloon_comes_apart_into_its_body_lamps_both_bumpers_and_its_two_doors_on_their_hinges() {
        let bytes = model("volvo_240");
        let model = Model::read(&bytes).unwrap();
        let cut = cut(&model, KIND_VOLVO_240, 0.0, &wheelless).unwrap();
        assert!(cut.lamps.iter().all(Option::is_some), "lamps at both ends");
        let sides: Vec<usize> = cut.panels.iter().map(|panel| panel.1).collect();
        assert_eq!(sides, [DAMAGE_FRONT, DAMAGE_REAR], "its bumpers, and no door cut out of the body");
        let [hx, _, hz] = vehicle_def(KIND_VOLVO_240).half_extents();
        let front = &cut.panels[0].0;
        assert!(front.centre[2] < -hz * 0.8, "the front bumper at the front: {:?}", front.centre);
        assert!(cut.doors[2].is_none(), "no door at the back");
        for (n, door) in cut.doors[..2].iter().enumerate() {
            let (mesh, glass, hinge) = door.as_ref().unwrap();
            assert!(hinge[0] * if n == 0 { -1.0 } else { 1.0 } > hx * 0.7, "door {n}'s hinge on its side: {hinge:?}");
            assert!(glass.is_some(), "door {n} has its window");
            // About its hinge, it reaches back along the car from it.
            assert!(mesh.centre[2] > 0.2, "door {n} reaches back: {:?}", mesh.centre);
        }
        // Every triangle of the whole is somewhere.
        let whole = model.part(wheelless, |material| material != GLASS).unwrap();
        let parts = cut.body.indices.len() + cut.lamps.iter().flatten().map(|lamp| lamp.indices.len()).sum::<usize>() + cut.panels.iter().map(|panel| panel.0.indices.len()).sum::<usize>() + cut.doors.iter().flatten().map(|door| door.0.indices.len()).sum::<usize>();
        assert_eq!(parts, whole.indices.len());
    }

    #[test]
    fn a_car_without_hung_doors_loses_them_cut_out_of_its_sides() {
        let bytes = model("jeep");
        let model = Model::read(&bytes).unwrap();
        let cut = cut(&model, KIND_JEEP, 0.0, &wheelless).unwrap();
        assert!(cut.doors.iter().all(Option::is_none));
        let sides: Vec<usize> = cut.panels.iter().map(|panel| panel.1).collect();
        assert!(sides.contains(&DAMAGE_LEFT) && sides.contains(&DAMAGE_RIGHT), "{sides:?}");
    }

    const SHUT: ([f32; MAX_DOORS], u8) = ([0.0; MAX_DOORS], 0);
    const STRAIGHT: Moved = Moved { turn: NO_TURN, offset: [0.0; 3] };

    #[test]
    fn a_bv206s_back_door_swings_out_behind_its_rear_car_however_that_is_bent() {
        let bytes = model("bv206");
        let model = Model::read(&bytes).unwrap();
        let hung = hung(&model, KIND_BV206).unwrap();
        for (n, (cut, def)) in hung.iter().zip(vehicle_def(KIND_BV206).doors).enumerate() {
            let (_, glass, hinge) = cut.as_ref().unwrap_or_else(|| panic!("door {n} is in the model"));
            assert!(glass.is_some() && (0..3).all(|k| (hinge[k] - def.pivot()[k]).abs() < 0.01), "door {n} hangs where the server has it: {hinge:?}");
        }
        let def = &vehicle_def(KIND_BV206).doors[2];
        let door = Door { piece: Piece { shape: ShapeId::default(), at: def.hinge, reach: Arc::new(Reach::of(&[[0.0; 3], [0.1, 0.1, 0.1]])) }, panes: None, swing: def.swing, hang: def.hang, side: def.side(), behind: true };
        // The free edge, wide open and straight: behind the back wall. Bent a quarter to the right, the
        // ward faces left of the front car, and its door is out to the right.
        let edge = |rear: &Moved| {
            let (at, turn) = swung(&door, def.swing, rear).on([0.0; 3], NO_TURN);
            let out = rotate(turn, [def.length, 0.0, 0.0]);
            [at[0] as f32 + out[0], at[1] as f32 + out[1], at[2] as f32 + out[2]]
        };
        assert!(edge(&STRAIGHT)[2] > def.hinge[2] + 0.9, "{:?}", edge(&STRAIGHT));
        let quarter = [0.0, std::f32::consts::FRAC_1_SQRT_2, 0.0, std::f32::consts::FRAC_1_SQRT_2];
        let bent = crate::turret::Lay::of(None, None, 0.0, 0.0).bent(Some(shared::consts::BV206_JOINT), Some(quarter)).rear;
        assert!(edge(&bent)[0] > def.hinge[2] - shared::consts::BV206_JOINT[2] + 0.9, "{:?}", edge(&bent));
    }

    fn kit() -> Kit {
        let piece = |at| Piece { shape: ShapeId::default(), at, reach: Arc::new(Reach::of(&[[0.0; 3], [0.1, 0.1, 0.1]])) };
        let panel = |side, at| Panel { on: ShapeId::default(), piece: piece(at), side, threshold: BUMPER_FALLS, away: [0.0, 0.4, if side == DAMAGE_FRONT { -1.0 } else { 1.0 }] };
        Kit {
            lamps: [None, None],
            cracked: None,
            panels: vec![panel(DAMAGE_FRONT, [0.0, 0.3, -2.0]), panel(DAMAGE_REAR, [0.0, 0.3, 2.0])],
            doors: [Some(Door { piece: piece([-0.8, 0.3, -0.5]), panes: None, swing: 1.1, hang: Hang::Front, side: -1.0, behind: false }), None, None],
        }
    }

    fn thrown(debris: &Debris) -> usize {
        let mut out = Vec::new();
        debris.bodies(&mut out);
        out.len()
    }

    #[test]
    fn what_a_car_first_seen_has_lost_stays_lost_what_it_loses_later_is_thrown_and_a_dent_goes_where_its_side_took_it() {
        let (kit, mut wears, mut debris) = (kit(), Wears::default(), Debris::default());
        let mut damage = [0u8; 11];
        damage[DAMAGE_FRONT] = 170;
        let frame = |wears: &mut Wears, debris: &mut Debris, damage: &[u8], doors: ([f32; MAX_DOORS], u8)| {
            let car = Car { id: 5, kind: KIND_VOLVO_240, position: [0.0; 3], orientation: NO_TURN, velocity: [10.0, 0.0, 0.0], ground: 0.0, damage: Some(damage), doors, rear: STRAIGHT, ridden: false, lit: 0.0, clear: 0.0, wrecked: false };
            let mut bodies = Vec::new();
            let dents = wears.car(&car, &kit, 0.0, (Finish::PLAIN, [Finish::PLAIN; MAX_DOORS]), None, 0.1, debris, &mut bodies);
            (dents, bodies.len())
        };
        // First seen with its front bumper gone: it is not drawn and nothing is thrown, but the
        // front is dented.
        let (dents, drawn) = frame(&mut wears, &mut debris, &damage, SHUT);
        assert_eq!((drawn, thrown(&debris)), (2, 0), "the rear bumper and the door");
        assert_eq!(dents.len(), 1);
        assert_eq!(dents[0].way, [0.0, 0.0, 1.0], "pressed in from the front");
        assert!((dents[0].depth - MAX_DENT * 170.0 / 255.0).abs() < 1e-5);
        assert!(frame(&mut wears, &mut debris, &damage, SHUT).0.is_empty(), "dented once");
        // Then its rear is hit hard: the rear bumper flies off and the rear is dented.
        damage[DAMAGE_REAR] = 200;
        let (dents, drawn) = frame(&mut wears, &mut debris, &damage, SHUT);
        assert_eq!((drawn, thrown(&debris), dents.len()), (1, 1, 1));
        // The door is opened, then torn off.
        for _ in 0..30 {
            frame(&mut wears, &mut debris, &damage, ([1.0, 0.0, 0.0], 0));
        }
        assert!((wears.cars[&5].door_angle[0] - 1.1).abs() < 1e-3, "{:?}", wears.cars[&5].door_angle);
        let (_, drawn) = frame(&mut wears, &mut debris, &damage, ([1.0, 0.0, 0.0], 1));
        assert_eq!((drawn, thrown(&debris)), (0, 2));
        // Put back as new, it is whole again.
        let (_, drawn) = frame(&mut wears, &mut debris, &[0; 11], SHUT);
        assert_eq!(drawn, 3);
        wears.sweep();
        wears.sweep();
        assert!(wears.cars.is_empty(), "those not seen are let go");
    }

    #[test]
    fn a_hurt_wheel_leans_out_to_its_side_and_one_lost_is_thrown_once_unless_it_was_gone_when_first_seen() {
        let mut damage = [0u8; 11];
        damage[DAMAGE_WHEELS] = 128;
        damage[DAMAGE_WHEELS + 3] = WHEEL_GONE;
        assert!(camber(Some(&damage), 0) > 0.15 && camber(Some(&damage), 1) == 0.0);
        assert!((camber(Some(&damage), 3) + MAX_CAMBER).abs() < 1e-6, "the right rear leans the other way, fully");
        let (kit, mut wears, mut debris) = (kit(), Wears::default(), Debris::default());
        let car = Car { id: 9, kind: KIND_VOLVO_240, position: [0.0; 3], orientation: NO_TURN, velocity: [0.0; 3], ground: 0.0, damage: Some(&damage), doors: SHUT, rear: STRAIGHT, ridden: false, lit: 0.0, clear: 0.0, wrecked: false };
        wears.car(&car, &kit, 0.0, (Finish::PLAIN, [Finish::PLAIN; MAX_DOORS]), None, 0.1, &mut debris, &mut Vec::new());
        assert!(!wears.wheel_gone(9, 3), "gone before it was seen");
        wears.car(&car, &kit, 0.0, (Finish::PLAIN, [Finish::PLAIN; MAX_DOORS]), None, 0.1, &mut debris, &mut Vec::new());
        assert!(wears.wheel_gone(9, 2), "lost while seen");
        assert!(!wears.wheel_gone(9, 2), "thrown once");
    }

    #[test]
    fn a_car_that_goes_up_has_its_doors_blown_off_once_and_back_when_it_is_renewed() {
        let (kit, mut wears, mut debris) = (kit(), Wears::default(), Debris::default());
        let damage = [60u8, 60, 60, 60, 0, 0, 0, 0, 0, 0, 0];
        let frame = |wears: &mut Wears, debris: &mut Debris, damage: &[u8], wrecked: bool| {
            let car = Car { id: 7, kind: KIND_VOLVO_240, position: [0.0; 3], orientation: NO_TURN, velocity: [0.0; 3], ground: 0.0, damage: Some(damage), doors: SHUT, rear: STRAIGHT, ridden: false, lit: 0.0, clear: 0.0, wrecked };
            let mut bodies = Vec::new();
            wears.car(&car, &kit, 0.0, (Finish::PLAIN, [Finish::PLAIN; MAX_DOORS]), None, 0.1, debris, &mut bodies);
            bodies.len()
        };
        assert_eq!(frame(&mut wears, &mut debris, &damage, false), 3, "both bumpers and the door");
        assert_eq!(frame(&mut wears, &mut debris, &damage, true), 2, "the door is off");
        assert_eq!(thrown(&debris), 1);
        frame(&mut wears, &mut debris, &damage, true);
        assert_eq!(thrown(&debris), 1, "thrown once");
        assert_eq!(frame(&mut wears, &mut debris, &[0; 11], false), 3, "renewed, it hangs again");
    }
}
