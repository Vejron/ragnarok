//! How worn a kind's armour or airframe looks in the field: paint chipped to primer and steel along its
//! edges, the steel gone to rust, rust and grime run down its sides, dirt in its corners and dust on what
//! faces up. The browser draws it (`render/creases.ts` finds the edges, the engine's `weathered.wgsl`
//! paints them); the Quest has none yet and draws its vehicles clean.

/// How weathered a kind's vehicles are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weathering {
    /// How worn the cleanest and the most worn of them are, 0 (fresh from the depot) to 1 (a hard
    /// campaign's worth): each vehicle's entity id picks its own between them.
    pub wear: [f32; 2],
}

/// A vehicle in service: worn from fairly clean to battle-worn.
pub const IN_SERVICE: Weathering = Weathering { wear: [0.15, 1.0] };
