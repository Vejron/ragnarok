//! Where a side's emblem is painted on its army's vehicles (GAME-MODES.md#the-battle): a disc
//! (`emblem_blue` and `emblem_red` of `battle.glb`, built by `tools/vehicles/build_battle.py`) laid on a flat
//! plate of the model, on both sides of it, or once on its middle line (the jeep's bonnet). Every kind an army
//! can have has a row.

use shared::consts::{KIND_AMV, KIND_ARMY_JEEP, KIND_BV206, KIND_CARGO_PLANE, KIND_HIMARS, KIND_HUEY, KIND_PBV, KIND_PE2, KIND_PLANE, KIND_SPITFIRE, KIND_STRF, KIND_TANK, KIND_RG32};

/// What of a vehicle an emblem is on, and moves and comes off with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    /// All that does not move.
    Hull,
    Turret,
    /// The model's nodes `wing_L` and `wing_R`: the one on the emblem's side.
    Wing,
}

/// An emblem on the right side of a kind; there is another opposite it on the left, unless it is on the middle line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Emblem {
    pub on: On,
    /// Its middle in the model's frame at rest, metres, just clear of the plate.
    pub at: [f32; 3],
    /// Out of the plate, unit.
    pub out: [f32; 3],
    /// Which way its top is, about.
    pub up: [f32; 3],
    /// Its diameter, metres.
    pub size: f32,
}

/// An emblem as it is laid on one side of the model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Laid {
    /// The node it is on, or none for the hull.
    pub node: Option<&'static str>,
    pub at: [f32; 3],
    /// The turn that lays the disc, which faces +Z with its top towards +Y, on the plate: x, y, z, w.
    pub turn: [f32; 4],
    pub size: f32,
}

const UP: [f32; 3] = [0.0, 1.0, 0.0];
const AHEAD: [f32; 3] = [0.0, 0.0, -1.0];
const BACK: [f32; 3] = [0.0, 0.0, 1.0];
const RIGHT: [f32; 3] = [1.0, 0.0, 0.0];

/// The emblems of each kind an army can have.
pub const EMBLEMS: [(u8, &[Emblem]); 13] = [
    // On the front plate of its skirts.
    (KIND_TANK, &[Emblem { on: On::Hull, at: [1.704, 0.07, -1.62], out: RIGHT, up: UP, size: 0.56 }]),
    (KIND_STRF, &[Emblem { on: On::Hull, at: [1.714, 0.25, 1.05], out: RIGHT, up: UP, size: 0.6 }]),
    // Between the rail along its side and the edge of its roof.
    (KIND_PBV, &[Emblem { on: On::Hull, at: [1.404, 0.4, -0.3], out: RIGHT, up: UP, size: 0.4 }]),
    // On one plate of its leaning side, between two joints.
    (KIND_AMV, &[Emblem { on: On::Hull, at: [1.307, 0.5, 0.045], out: [0.9686, 0.2485, 0.0], up: UP, size: 0.6 }]),
    // On the armour bolted to its rear doors.
    (KIND_RG32, &[Emblem { on: On::Hull, at: [0.866, 0.235, 0.78], out: RIGHT, up: UP, size: 0.36 }]),
    // On the locker behind its cab.
    (KIND_HIMARS, &[Emblem { on: On::Hull, at: [1.164, 0.78, -0.875], out: RIGHT, up: UP, size: 0.5 }]),
    // On the lower half of its cab's back doors.
    (KIND_BV206, &[Emblem { on: On::Hull, at: [0.916, -0.05, 0.5], out: RIGHT, up: UP, size: 0.42 }]),
    // Where a Camel had its roundels: on the fuselage's sides, on its upper wing and under its lower one.
    (KIND_PLANE, &[
        Emblem { on: On::Hull, at: [0.368, -0.08, 1.37], out: [0.9949, 0.0, 0.1012], up: UP, size: 0.56 },
        Emblem { on: On::Wing, at: [3.13, 1.092, -0.365], out: [0.0, 0.9948, 0.1023], up: AHEAD, size: 0.62 },
        Emblem { on: On::Wing, at: [3.1, -0.306, 0.015], out: [0.0648, -0.997, -0.0428], up: AHEAD, size: 0.62 },
    ]),
    // Behind its code letters, as large as the round of its fuselage lets a flat disc be, and out on its wings.
    (KIND_SPITFIRE, &[
        Emblem { on: On::Hull, at: [0.323, 0.05, 2.801], out: [0.995, 0.053, 0.079], up: UP, size: 0.42 },
        Emblem { on: On::Wing, at: [3.6, -0.234, -0.45], out: [-0.064, 0.996, 0.068], up: AHEAD, size: 0.9 },
    ]),
    // Halfway down the fuselage behind its gunner, as large as the round of it lets a flat disc be, on its wings and under them.
    (KIND_PE2, &[
        Emblem { on: On::Hull, at: [0.519, 0.079, 3.1], out: [0.9973, -0.0509, 0.0528], up: UP, size: 0.38 },
        Emblem { on: On::Wing, at: [5.5, 0.134, 0.4], out: [-0.112, 0.9917, 0.063], up: AHEAD, size: 0.8 },
        Emblem { on: On::Wing, at: [5.5, -0.126, 0.4], out: [0.158, -0.9874, 0.01], up: AHEAD, size: 0.8 },
    ]),
    // Where the sheet it was drawn from has its stars: behind the wheels' fairings, on the flat of its tail, and on its wings.
    (KIND_CARGO_PLANE, &[
        Emblem { on: On::Hull, at: [2.093, 0.0, 7.0], out: [0.991, -0.0255, 0.1314], up: UP, size: 0.95 },
        Emblem { on: On::Wing, at: [8.0, 2.249, 1.2], out: [-0.0015, 0.9849, 0.1731], up: AHEAD, size: 1.2 },
        Emblem { on: On::Wing, at: [8.0, 1.827, 1.2], out: [0.0549, -0.9935, 0.0997], up: AHEAD, size: 1.2 },
    ]),
    // On the cockpit door, under its window: its boom has the crowns and ARMÉN.
    (KIND_HUEY, &[Emblem { on: On::Hull, at: [1.167, 0.14, -1.45], out: [0.9924, 0.023, -0.121], up: UP, size: 0.42 }]),
    // On its bonnet, upright to whoever stands before it.
    (KIND_ARMY_JEEP, &[Emblem { on: On::Hull, at: [0.0, 0.45, -1.04], out: [0.0, 0.991, -0.134], up: BACK, size: 0.58 }]),
];

impl Emblem {
    /// It as laid on the right side of the model, or with `left` on the left.
    pub fn laid(&self, left: bool) -> Laid {
        let sided = |v: [f32; 3]| if left { [-v[0], v[1], v[2]] } else { v };
        let node = match self.on {
            On::Hull => None,
            On::Turret => Some("turret"),
            On::Wing => Some(if left { "wing_L" } else { "wing_R" }),
        };
        let z = unit(sided(self.out));
        let x = unit(cross(self.up, z));
        Laid { node, at: sided(self.at), turn: turned(x, cross(z, x), z), size: self.size }
    }
}

/// The emblems a vehicle of `kind` wears, on both its sides or once on its middle line; none for a kind no army has.
pub fn emblems(kind: u8) -> impl Iterator<Item = Laid> {
    EMBLEMS.iter().filter(move |(of, _)| *of == kind).flat_map(|(_, emblems)| emblems.iter()).flat_map(|emblem| [false, true].into_iter().filter(|left| !left || emblem.at[0] != 0.0).map(|left| emblem.laid(left)))
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let length = v.iter().map(|c| c * c).sum::<f32>().sqrt();
    v.map(|c| c / length)
}

/// The unit quaternion that turns the axes onto `x`, `y` and `z`, which are square to one another.
fn turned(x: [f32; 3], y: [f32; 3], z: [f32; 3]) -> [f32; 4] {
    // Each row is the quaternion times four of one of its own parts: the one of its largest part is the most exact,
    // and the only one there is of a half turn, whose w is nought.
    let rows = [
        [1.0 + x[0] - y[1] - z[2], x[1] + y[0], z[0] + x[2], y[2] - z[1]],
        [x[1] + y[0], 1.0 - x[0] + y[1] - z[2], y[2] + z[1], z[0] - x[2]],
        [z[0] + x[2], y[2] + z[1], 1.0 - x[0] - y[1] + z[2], x[1] - y[0]],
        [y[2] - z[1], z[0] - x[2], x[1] - y[0], 1.0 + x[0] + y[1] + z[2]],
    ];
    let most = (0..4).max_by(|&a, &b| rows[a][a].total_cmp(&rows[b][b])).unwrap_or(3);
    let q = rows[most];
    let length = q.iter().map(|c| c * c).sum::<f32>().sqrt().copysign(if q[3] < 0.0 { -1.0 } else { 1.0 });
    q.map(|c| c / length)
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::quat::rotate;

    #[test]
    fn an_emblem_faces_out_of_its_plate_and_stands_upright_on_both_sides() {
        for (kind, rows) in EMBLEMS {
            for (emblem, left) in rows.iter().flat_map(|emblem| [(emblem, false), (emblem, true)]) {
                let laid = emblem.laid(left);
                let out = rotate(laid.turn, [0.0, 0.0, 1.0]);
                let top = rotate(laid.turn, [0.0, 1.0, 0.0]);
                let dot = |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| a[k] * b[k]).sum::<f32>();
                let want = unit([if left { -emblem.out[0] } else { emblem.out[0] }, emblem.out[1], emblem.out[2]]);
                assert!(dot(out, want) > 0.999, "{kind} {left}: {out:?}");
                // As upright as a plate that leans lets it be.
                let lean = dot(want, emblem.up);
                assert!(dot(top, emblem.up) > 0.99 * (1.0 - lean * lean).sqrt(), "{kind} {left}: {top:?}");
            }
        }
    }
}
