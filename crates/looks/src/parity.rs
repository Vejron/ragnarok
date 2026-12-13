//! The browser's copy of the looks, `client/src/render/looks.generated.json`.

use crate::blasts::{AFTERGLOW, BLASTS, Blast, BlastLight, FLASH, SIZE_BOUNDS, SIZE_RADIUS, WEAPON_BLASTS};
use crate::figure::{FOOTFALLS, GAIT, HARD, LEVELS, PACES, PEOPLE, PICK_CASES, SALT_BODY, SALT_TONE, SALT_TOP, SIT_HEAD, SIT_HEAD_BACK, STAND_HEAD, STEP_AIR, STEP_FEET, SWIM, TONES, WEAPONS, WOMEN, ZOMBIE_DIRT, ZOMBIE_RAGS, ZOMBIE_SKIN, ZOMBIE_STEPS_FROM, ZOMBIE_WALK_SPEED, CIVILIAN_TOPS, LIE_BACK, pick};
use crate::effects::{BLOOD, BOLT_GREEN, BLOOD_THIN, CROWD, CROWD_SHARES, DUST, EARTH, GROUND_THROWN, HALO, HAZE_SHARE, MIST, SPLASH_DROPS, SPLASH_RANGE, SPRAY, THRUSTER_RATE, WATER_THROWN, WRECK_HAZE, WRECK_THROWN};
use crate::kinds::{BODY_COLOURS, KINDS, Paint};
use crate::muzzles::{MUZZLES, Muzzle, SMALL_ARMS};
use crate::paint::{APRON_WIDTH, BED, BED_EDGE, BED_EDGE_WIDTH, FLOORS, FOOT_SHADE, FOOT_SHADE_REACH, GRASS as MEADOW_GRASS, GRAVEL, LITTER, LITTER_MIN, Layer, MEADOW, NOISE_CASES, OPEN, STRAW, TEXELS_PER_METRE, TREE_SHADE, TREE_SHADE_REACH, cover_colour, cover_layers, layer_salt, layer_tile};
use crate::prizes::LYING;
use crate::ragdolls::{APE_HEAD_LENGTH, CAP, DRIVEN, GETUP_BLEND, HEAD, HEAD_LENGTH, SEGMENTS, SPIN_PER_SPEED, THROW_CASES, THROWS, Throw, throw_of};
use crate::tyres::{CLOD_RATE, CLOD_SPAN, CLOD_SPEED, CLODS, DOWNWASH_HEIGHT, DUST as TYRE_DUST, GRASS, GRASS_DUST, GRAVEL_FROM, GRAVEL_RATE, Kick, MARK_JUMP, MARK_LIFE, MARK_LIFT, MARK_RANGE, MARK_STEP, MARKS, MARKS_KEPT, Marked, PLOUGHED, RUT, SLIP, SLIP_CASES, SNOW, SPRAY_RATE, SPRAY_SPEED, STONES, TYRE_PARTICLES, TYRE_SMOKE, tyre_slip};
use crate::trees::{BARK, BIRCH_BOW, BIRCH_LEADER, CARVINGS, FOOT, HASH_CASES, LEAFY, LEAVES, Part, ROCK_LEVELS, SINK, SPRUCE, STONE_SHADE, STONES as ROCK_STONES, TREE_FADE, TREE_LEVELS, TREES, TRUNK_BARK, TRUNK_BIRCH, TURN_CASES, hash_at, tree_turn};
use crate::tracers::{DISC_DRIVER, DISC_PUTTER, Ribbon, SHEATH_GLOW, SHEATH_WIDTH, TRACER_OF, TRACERS};

fn list<T>(items: impl IntoIterator<Item = T>, each: impl Fn(T) -> String) -> String {
    items.into_iter().map(each).collect::<Vec<_>>().join(", ")
}

fn point(at: Option<[f32; 3]>) -> String {
    at.map_or("null".into(), |[x, y, z]| format!("[{x}, {y}, {z}]"))
}

fn muzzle(m: &Muzzle) -> String {
    format!(
        "\"{}\": {{\"flash\": {}, \"flame\": {}, \"smoke\": {}, \"puff\": {}, \"tone\": [{}], \"alpha\": {}, \"hang\": {}, \"brake\": {}, \"sparks\": {}, \"dust\": {}, \"linger\": {}, \"wisps\": {}, \"heat\": {}, \"light\": {{\"color\": {}, \"intensity\": {}, \"radius\": {}, \"life\": {}}}}}",
        m.name, m.flash, m.flame, m.smoke, m.puff, list(m.tone.iter(), u32::to_string), m.alpha, m.hang, m.brake, m.sparks, m.dust, m.linger, m.wisps, m.heat, m.light.colour, m.light.strength, m.light.reach, m.light.life
    )
}

fn blast(b: &Blast) -> String {
    format!("\"{}\": {{\"fire\": {}, \"sparks\": {}, \"smoke\": {}, \"dirt\": {}, \"chunks\": {}, \"ring\": {}, \"wreck\": {}}}", b.name, b.fire, b.sparks, b.smoke, b.dirt, b.chunks, b.ring, b.wreck)
}

fn blast_light(l: &BlastLight) -> String {
    format!("{{\"color\": {}, \"strength\": {}, \"byFire\": {}, \"reach\": {}, \"life\": {}, \"rise\": [{}, {}]}}", l.colour, l.strength, l.by_fire, l.reach, l.life, l.rise[0], l.rise[1])
}

fn ribbon(r: &Ribbon) -> String {
    let narrowed = r.true_width.map_or(String::new(), |near| format!(", \"trueWidth\": {near}, \"minPixels\": {}", r.least.unwrap_or(0.0)));
    format!(
        "{{\"color\": {}, \"colorEnd\": {}, \"glow\": {}, \"alpha\": {}, \"life\": {}, \"width\": {}, \"taper\": {}{narrowed}, \"blend\": \"{}\", \"fog\": {}, \"step\": {}, \"wander\": {}, \"drift\": {}}}",
        r.colour, r.colour_end, r.glow, r.alpha, r.life, r.width, r.taper, if r.added { "additive" } else { "alpha" }, r.fog, r.step, r.wander, r.drift
    )
}

fn marked(m: &Marked) -> String {
    format!("{{\"mark\": {}, \"alpha\": {}, \"cloud\": {}}}", m.mark, m.alpha, m.cloud)
}

fn kick(k: &Kick) -> String {
    format!("{{\"rate\": {}, \"from\": {}, \"alpha\": {}, \"size\": [{}, {}], \"life\": {}}}", k.rate, k.from, k.alpha, k.size[0], k.size[1], k.life)
}

fn layer(l: &Layer) -> String {
    let tint = l.tint.map_or(String::new(), |(tint, share)| format!(", \"tint\": {tint}, \"share\": {share}"));
    format!("{{\"period\": {}, \"cells\": {}, \"strength\": {}{tint}}}", l.period, l.cells, l.strength)
}

/// How the ground's cover is painted.
fn paint_json() -> String {
    let covers = 0..=shared::world::COVER_ASPHALT;
    let lines = [
        format!("\"grass\": {MEADOW_GRASS}"),
        format!("\"covers\": [{}]", list(covers.clone(), |kind| format!("[{kind}, {}]", cover_colour(kind)))),
        format!("\"meadow\": {{\"salt\": {OPEN}, \"layers\": [{}]}}", list(MEADOW, layer)),
        format!(
            "\"layers\": [{}]",
            list(covers.filter(|&kind| !cover_layers(kind).is_empty()), |kind| format!("\n      [{kind}, {}, [{}]]", layer_salt(kind), list(cover_layers(kind), layer)))
        ),
        format!("\"floors\": [{}]", list(FLOORS, |(floor, colour, layers)| format!("\n      [{floor}, {colour}, [{}]]", list(layers, layer)))),
        format!("\"litter\": [{}], \"litterMin\": {LITTER_MIN}", list(LITTER, |(colour, strength, reach)| format!("{{\"color\": {colour}, \"strength\": {strength}, \"reach\": {reach}}}"))),
        format!("\"gravel\": {GRAVEL}, \"apronWidth\": {APRON_WIDTH}, \"straw\": {STRAW}, \"bed\": {BED}, \"bedEdge\": {BED_EDGE}, \"bedEdgeWidth\": {BED_EDGE_WIDTH}"),
        format!("\"footShade\": {{\"reach\": {FOOT_SHADE_REACH}, \"shade\": {FOOT_SHADE}}}, \"treeShade\": {{\"shade\": {TREE_SHADE}, \"reach\": {TREE_SHADE_REACH}}}"),
        format!("\"texelsPerMetre\": {}", TEXELS_PER_METRE.browser),
        format!("\"noiseChecks\": [{}]", list(NOISE_CASES, |(cells, salt, texel)| format!("[{cells}, {salt}, {texel}, {}]", layer_tile(cells, salt)[texel]))),
    ];
    format!("{{\n    {}\n  }}", lines.join(",\n    "))
}

/// How trees and rocks are drawn.
fn trees_json() -> String {
    let part = |p: &Part| match *p {
        Part::Trunk { colour, y0, y1, radius } => format!("{{\"shape\": \"trunk\", \"color\": {colour}, \"y0\": {y0}, \"y1\": {y1}, \"rx\": {radius}}}"),
        Part::Crown { colour, x, y, z, rx, ry } => format!("{{\"shape\": \"ellipsoid\", \"color\": {colour}, \"y0\": {y}, \"rx\": {rx}, \"ry\": {ry}, \"x\": {x}, \"z\": {z}}}"),
        Part::Cone { colour, y0, y1, radius } => format!("{{\"shape\": \"cone\", \"color\": {colour}, \"y0\": {y0}, \"y1\": {y1}, \"rx\": {radius}}}"),
    };
    let (l, s) = (LEAVES, SPRUCE);
    let lines = [
        format!("\"trunks\": {{\"bark\": {TRUNK_BARK}, \"birch\": {TRUNK_BIRCH}}}"),
        format!("\"kinds\": [{}]", list(TREES, |(kind, parts)| format!("\n      [{kind}, [{}]]", list(parts, part)))),
        format!(
            "\"leafy\": [{}]",
            list(LEAFY, |(kind, y)| format!(
                "[{kind}, {{\"aspect\": {}, \"every\": {}, \"clump\": {}, \"most\": {}, \"tufts\": {}, \"core\": {}, \"limbs\": {}, \"hang\": {}}}]",
                y.aspect, y.every, y.clump, y.most, y.tufts, y.core, y.limbs, y.hang
            ))
        ),
        format!(
            "\"leaves\": {{\"inner\": {}, \"from\": {}, \"over\": {}, \"below\": {}, \"warm\": {}, \"core\": {}, \"clump\": [{}, {}], \"lumps\": {}, \"own\": {}, \"inset\": {}, \"lean\": {}, \"tuft\": {}}}",
            l.inner, l.from, l.over, l.below, l.warm, l.core, l.clump[0], l.clump[1], l.lumps, l.own, l.inset, l.lean, l.tuft
        ),
        format!(
            "\"spruce\": {{\"aspect\": {}, \"tiers\": {}, \"tips\": {}, \"tier\": [{}, {}], \"jitter\": [{}, {}], \"tip\": {}, \"notch\": {}, \"ring\": {}, \"apex\": {}, \"under\": {}, \"underPoint\": {}}}",
            s.aspect, s.tiers, s.tips, s.tier[0], s.tier[1], s.jitter[0], s.jitter[1], s.tip, s.notch, s.ring, s.apex, s.under, s.under_point
        ),
        format!("\"birch\": {{\"bow\": {BIRCH_BOW}, \"leader\": {BIRCH_LEADER}}}"),
        format!("\"bark\": {{\"ridges\": {}, \"plates\": {}, \"near\": {}, \"far\": {}}}", BARK.ridges, BARK.plates, BARK.near, BARK.far),
        format!("\"levels\": [{}, {}], \"fade\": {TREE_FADE}, \"rockLevels\": [{}, {}]", TREE_LEVELS.browser[0], TREE_LEVELS.browser[1], ROCK_LEVELS.browser[0], ROCK_LEVELS.browser[1]),
        format!("\"turnChecks\": [{}]", list(TURN_CASES, |(x, z)| format!("[{x}, {z}, {}]", tree_turn(x, z)))),
        format!(
            "\"carvings\": [{}]",
            list(CARVINGS, |(kind, carvings)| format!(
                "[{kind}, [{}]]",
                list(carvings, |c| format!("{{\"cuts\": {}, \"depth\": [{}, {}], {}\"squash\": {}, \"bump\": {}}}", c.cuts, c.depth[0], c.depth[1], c.top.map_or(String::new(), |top| format!("\"top\": {top}, ")), c.squash, c.bump))
            ))
        ),
        format!("\"stones\": [{}], \"stoneShade\": [{}, {}]", list(ROCK_STONES, |(colour, weight)| format!("[{colour}, {weight}]")), STONE_SHADE[0], STONE_SHADE[1]),
        format!("\"foot\": {{\"from\": {}, \"over\": {}, \"low\": {}}}, \"sink\": [{}, {}]", FOOT.from, FOOT.over, FOOT.low, SINK[0], SINK[1]),
        format!("\"hashChecks\": [{}]", list(HASH_CASES, |(x, z, salt)| format!("[{x}, {z}, {salt}, {}]", hash_at(x, z, salt)))),
    ];
    format!("{{\n    {}\n  }}", lines.join(",\n    "))
}

/// How a ragdoll carries a figure.
fn ragdolls_json() -> String {
    let throw = |t: &Throw| format!("{{\"name\": \"{}\", \"along\": {}, \"lift\": {}, \"liftPerPower\": {}, \"headAlong\": {}, \"headLift\": {}}}", t.name, t.along, t.lift, t.lift_per_power, t.head_along, t.head_lift);
    let vector = |[x, y, z]: [f32; 3]| format!("[{x}, {y}, {z}]");
    let lines = [
        format!("\"cap\": {CAP}, \"getupBlend\": {GETUP_BLEND}, \"spinPerSpeed\": {SPIN_PER_SPEED}, \"head\": {HEAD}, \"headLength\": {HEAD_LENGTH}, \"apeHeadLength\": {APE_HEAD_LENGTH}"),
        format!("\"segments\": [{}]", list(SEGMENTS, |(from, to)| format!("[\"{from}\", {}]", to.map_or("null".into(), |to| format!("\"{to}\""))))),
        format!("\"driven\": [{}]", list(DRIVEN, |(joint, part)| format!("[\"{joint}\", {part}]"))),
        format!("\"throws\": [{}]", list(THROWS, |(style, t)| format!("[{style}, {}]", t.map_or("null".into(), |t| throw(&t))))),
        format!(
            "\"throwChecks\": [{}]",
            list(THROW_CASES, |(style, way, power)| {
                let (body, head) = throw_of(style).map_or(([0.0; 3], [0.0; 3]), |t| t.of(way, power));
                format!("[{style}, [{}, {}], {power}, {}, {}]", way[0], way[1], vector(body), vector(head))
            })
        ),
    ];
    format!("{{\n    {}\n  }}", lines.join(",\n    "))
}

/// How someone on foot is drawn.
fn figure_json() -> String {
    let names = |names: &[&str]| list(names, |name| format!("\"{name}\""));
    let g = GAIT;
    let lines = [
        format!("\"people\": {{{}}}", list(PEOPLE, |people| format!("\"{}\": [{}]", people.name, names(people.bodies)))),
        format!("\"women\": [{}], \"tones\": [{}]", names(&WOMEN), names(&TONES)),
        format!("\"civilianTops\": [{}]", list(CIVILIAN_TOPS, |top| top.to_string())),
        format!("\"zombie\": {{\"rags\": {ZOMBIE_RAGS}, \"skin\": {ZOMBIE_SKIN}, \"dirt\": {ZOMBIE_DIRT}, \"walkSpeed\": {ZOMBIE_WALK_SPEED}, \"stepsFrom\": {ZOMBIE_STEPS_FROM}}}"),
        format!("\"salts\": {{\"body\": {SALT_BODY}, \"top\": {SALT_TOP}, \"tone\": {SALT_TONE}}}"),
        format!("\"pickChecks\": [{}]", list(PICK_CASES, |(id, salt, n)| format!("[{id}, {salt}, {n}, {}]", pick(id, salt, n)))),
        format!("\"weapons\": [{}]", list(WEAPONS, |(item, node)| format!("[{item}, \"{node}\"]"))),
        format!("\"paces\": {{{}}}", list(PACES, |(clip, pace)| format!("\"{clip}\": {}", pace.browser))),
        format!("\"hard\": {{\"walk\": {}, \"run\": {}, \"crouch\": {}, \"crawl\": {}, \"zombie\": {}}}", HARD.walk, HARD.run, HARD.crouch, HARD.crawl, HARD.zombie),
        format!("\"footfalls\": [{}, {}], \"stepFeet\": {STEP_FEET}, \"stepAir\": {STEP_AIR}", FOOTFALLS[0], FOOTFALLS[1]),
        format!(
            "\"gait\": {{\"still\": {}, \"fullStep\": {}, \"walk\": {}, \"run\": {}, \"blend\": {}, \"air\": {}, \"crouch\": {}, \"lie\": {}, \"slide\": {}, \"fall\": {}, \"freefallVy\": {}, \"freefallAfter\": {}, \"twistLimit\": {}, \"twistSettled\": {}, \"turnRate\": {}, \"stepPerTurn\": {}, \"lying\": {}}}",
            g.still, g.full_step, g.walk, g.run, g.blend, g.air, g.crouch, g.lie, g.slide, g.fall, g.freefall_vy, g.freefall_after, g.twist_limit, g.twist_settled, g.turn_rate, g.step_per_turn, g.lying
        ),
        format!("\"swim\": {{\"still\": {}, \"full\": {}, \"stroke\": {}, \"pace\": {}}}", SWIM.still, SWIM.full, SWIM.stroke, SWIM.pace),
        format!("\"lieBack\": {LIE_BACK}, \"sitHead\": {SIT_HEAD}, \"sitHeadBack\": {SIT_HEAD_BACK}, \"standHead\": {STAND_HEAD}"),
        format!("\"levels\": [{}]", list(LEVELS, |level| format!("{{\"from\": {}, \"fade\": {}}}", level.from.browser, level.fade))),
    ];
    format!("{{\n    {}\n  }}", lines.join(",\n    "))
}

/// What tyres and tracks leave on the ground and throw up.
fn tyres_json() -> String {
    let s = SLIP;
    let lines = [
        format!("\"marks\": [{}]", list(MARKS, |(surface, m)| format!("[{surface}, {}]", marked(&m)))),
        format!("\"grass\": {}", marked(&GRASS)),
        format!("\"snow\": {}, \"ploughed\": {PLOUGHED}", marked(&SNOW)),
        format!("\"markLife\": {MARK_LIFE}, \"markStep\": {MARK_STEP}, \"markJump\": {MARK_JUMP}, \"markLift\": {MARK_LIFT}, \"marksKept\": {}, \"markRange\": {MARK_RANGE}, \"particleRange\": {TYRE_PARTICLES}", MARKS_KEPT.browser),
        format!(
            "\"slip\": {{\"grip\": {}, \"slide\": {}, \"lock\": {}, \"lockSpeed\": {}, \"lockSpan\": {}, \"lockFrom\": {}, \"spin\": {}, \"spinSpeed\": {}, \"spinMoving\": {}, \"spinSpan\": {}, \"spinFrom\": {}}}",
            s.grip, s.slide, s.lock, s.lock_speed, s.lock_span, s.lock_from, s.spin, s.spin_speed, s.spin_moving, s.spin_span, s.spin_from
        ),
        format!("\"slipChecks\": [{}]", list(SLIP_CASES, |(sideways, speed, accel, driven)| format!("[{sideways}, {speed}, {accel}, {driven}, {}]", tyre_slip(sideways, speed, accel, driven)))),
        format!(
            "\"rut\": {{\"wet\": {}, \"wetSpeed\": {}, \"soft\": {}, \"trackedSpeed\": {}, \"rollingSpeed\": {}, \"from\": {}, \"boost\": {}}}",
            RUT.wet, RUT.wet_speed, RUT.soft, RUT.tracked_speed, RUT.rolling_speed, RUT.from, RUT.boost
        ),
        format!("\"smoke\": {}, \"dust\": {}, \"grassDust\": {GRASS_DUST}", kick(&TYRE_SMOKE), kick(&TYRE_DUST)),
        format!("\"gravel\": {{\"rate\": {GRAVEL_RATE}, \"from\": {GRAVEL_FROM}, \"colours\": [{}, {}]}}", STONES[0], STONES[1]),
        format!("\"clods\": {{\"rate\": {CLOD_RATE}, \"speed\": {CLOD_SPEED}, \"span\": {CLOD_SPAN}, \"colours\": [{}, {}]}}", CLODS[0], CLODS[1]),
        format!("\"spray\": {{\"speed\": {SPRAY_SPEED}, \"rate\": {SPRAY_RATE}}}, \"downwash\": {DOWNWASH_HEIGHT}"),
    ];
    format!("{{\n    {}\n  }}", lines.join(",\n    "))
}

/// What effects look like: blasts, muzzles, the ground thrown up, halos, splashes and what rounds
/// leave behind them.
fn effects_json() -> String {
    let lines = [
        format!("\"muzzles\": {{\n    {}\n  }}", MUZZLES.iter().map(|m| muzzle(m)).collect::<Vec<_>>().join(",\n    ")),
        format!("\"smallArms\": [{}]", list(SMALL_ARMS, |(item, m)| format!("{{\"item\": {item}, \"muzzle\": \"{}\"}}", m.name))),
        format!("\"blasts\": {{\n    {}\n  }}", BLASTS.iter().map(blast).collect::<Vec<_>>().join(",\n    ")),
        format!("\"weaponBlasts\": [{}]", list(WEAPON_BLASTS, |w| format!("{{\"weapon\": {}, \"radius\": {}, \"blast\": \"{}\"}}", w.weapon, w.radius, w.blast.name))),
        format!("\"blastLights\": {{\"flash\": {}, \"afterglow\": {}, \"sizeRadius\": {SIZE_RADIUS}, \"sizeBounds\": [{}, {}]}}", blast_light(&FLASH), blast_light(&AFTERGLOW), SIZE_BOUNDS[0], SIZE_BOUNDS[1]),
        format!(
            "\"ground\": {{\"thrown\": [{}], \"earth\": {EARTH}, \"water\": {WATER_THROWN}, \"wreck\": {WRECK_THROWN}, \"dust\": {DUST}, \"hazeShare\": {HAZE_SHARE}, \"wreckHaze\": {WRECK_HAZE}}}",
            list(GROUND_THROWN, |(surface, colour)| format!("[{surface}, {colour}]"))
        ),
        format!("\"halo\": {{\"spread\": {}, \"reach\": {}, \"strength\": {}, \"linger\": {}}}", HALO.spread, HALO.reach, HALO.strength, HALO.linger),
        format!("\"splash\": {{\"range\": {SPLASH_RANGE}, \"drops\": {SPLASH_DROPS}, \"spray\": {SPRAY}, \"mist\": {MIST}}}"),
        format!("\"boltGreen\": {BOLT_GREEN}"),
        format!("\"discs\": {{\"driver\": {DISC_DRIVER}, \"putter\": {DISC_PUTTER}}}"),
        format!("\"sheath\": {{\"width\": {SHEATH_WIDTH}, \"glow\": {SHEATH_GLOW}}}"),
        format!("\"tracers\": {{\n    {}\n  }}", TRACERS.iter().map(|t| format!("\"{}\": [{}]", t.name, list(t.ribbons, ribbon))).collect::<Vec<_>>().join(",\n    ")),
        format!("\"tyres\": {}", tyres_json()),
        format!("\"figure\": {}", figure_json()),
        format!("\"ragdolls\": {}", ragdolls_json()),
        format!("\"trees\": {}", trees_json()),
        format!("\"paint\": {}", paint_json()),
        format!("\"tracerOf\": [{}]", list(TRACER_OF, |(projectile, t)| format!("{{\"projectile\": {projectile}, \"tracer\": \"{}\"}}", t.name))),
    ];
    lines.join(",\n  ")
}

/// The tables as JSON, each kind on its own line, colours as numbers (0xrrggbb).
fn looks_json() -> String {
    let kinds: Vec<String> = KINDS.iter().map(|look| {
        let paint = match look.paint {
            Paint::Modelled => "null".into(),
            Paint::Coats(coats) => format!("{{\"coats\": [{}]}}", list(coats, u32::to_string)),
            Paint::Camo(camo) => format!("{{\"camo\": [{}]}}", list(camo, |[a, b, c]| format!("[{a}, {b}, {c}]"))),
            Paint::Pairs(pairs) => format!("{{\"pairs\": [{}]}}", list(pairs, |[a, b]| format!("[{a}, {b}]"))),
        };
        let slide = look.slide.map_or("null".into(), |s| format!("{{\"stroke\": {}, \"seconds\": {}, \"eased\": {}, \"along\": {}}}", s.stroke, s.seconds, s.eased, s.along));
        format!(
            "\n    {{\"kind\": {}, \"paint\": {paint}, \"slide\": {slide}, \"driverHead\": {}, \"gunnerHead\": {}, \"lamps\": {}, \"gun\": {}, \"marks\": {}}}",
            look.kind,
            point(look.driver_head),
            point(look.gunner_head),
            look.lamps,
            look.gun.map_or("null".into(), |gun| format!("\"{}\"", gun.name)),
            look.marks
        )
    }).collect();
    let kinds = kinds.join(",");
    format!(
        "{{\n  \"kinds\": [{kinds}\n  ],\n  \"bodyColours\": [{}],\n  \"blood\": {BLOOD},\n  \"bloodThin\": {BLOOD_THIN},\n  \"crowd\": [{}, {}],\n  \"crowdShares\": [{}, {}],\n  \"thrusterRate\": {},\n  \"lying\": [{}],\n  {}\n}}\n",
        list(BODY_COLOURS, u32::to_string),
        CROWD.browser[0],
        CROWD.browser[1],
        CROWD_SHARES[0],
        CROWD_SHARES[1],
        THRUSTER_RATE.browser,
        list(LYING, |l| format!("{{\"kind\": {}, \"lift\": {}, \"scale\": {}}}", l.kind, l.lift, l.scale)),
        effects_json()
    )
}

#[test]
fn the_browsers_copy_is_current() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/src/render/looks.generated.json");
    let actual = looks_json();
    if std::env::var_os("UPDATE_PARITY").is_some() {
        std::fs::write(&path, &actual).unwrap();
    }
    let committed = std::fs::read_to_string(&path).expect("client/src/render/looks.generated.json; write it with UPDATE_PARITY=1 cargo test -p looks");
    assert_eq!(committed, actual, "the looks changed: regenerate client/src/render/looks.generated.json with UPDATE_PARITY=1 cargo test -p looks");
}
