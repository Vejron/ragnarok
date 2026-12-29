//! The browser's copy of the looks, `client/src/render/looks.generated.json`.

use crate::blasts::{AFTERGLOW, BLASTS, BURN, Blast, BlastLight, COOK_OFFS, FLASH, SIZE_BOUNDS, SIZE_RADIUS, STRUCK_HIGH, THROWN, VARY, WEAPON_BLASTS};
use crate::figure::{FOOTFALLS, GAIT, HARD, LEVELS, PACES, PEOPLE, PICK_CASES, SALT_BODY, SALT_TONE, SALT_TOP, SIT_HEAD, SIT_HEAD_BACK, STAND_HEAD, STEP_AIR, STEP_FEET, SWIM, TONES, WEAPONS, WOMEN, ZOMBIE_DIRT, ZOMBIE_RAGS, ZOMBIE_SKIN, ZOMBIE_STEPS_FROM, ZOMBIE_WALK_SPEED, CIVILIAN_TOPS, COATS, COAT_YELLOW, LIE_BACK, pick};
use crate::gear::Fold;
use crate::footfall::{PAD_ROUND, PADS, SMASHED, STEP_DUST, STEP_FELT, STEP_HEARD, STEP_SHAKE};
use crate::engines::{ChopFilter, Drive, KINDS as SOUNDS, SynthSpec};
use crate::effects::{BARE, BLOOD, BOLT_GREEN, BLOOD_THIN, CROWD, CROWD_SHARES, DUST, GROUND_THROWN, HALO, HAZE_SHARE, MIST, SNOW_THROWN, SPLASH_DROPS, SPLASH_RANGE, SPRAY, STRUCK, Soil, THRUSTER_RATE, WATER_THROWN, WRECK_HAZE, WRECK_THROWN};
use crate::ground::{Ground, STEP_FLOOR, STEP_WADE, SURFACES, ground_of, wetness};
use crate::hull::{LOOKS as SCARS, SCAR_BLOOD, SCAR_CRACK, SCAR_DENT, SCAR_GOUGE, SCAR_HOLE, SCAR_HOT, SCAR_SOOT, SIZE_BOUNDS as HULL_SIZE_BOUNDS, SIZE_PER, SOOT_EDGE, SOOT_NEAR, SOOT_RADIUS, SOOT_STRENGTH, SOOT_WITHIN, STYLES, hit, soot};
use crate::kinds::{BODY_COLOURS, KINDS, Paint, Searchlight};
use crate::sounds::{Layer as SoundLayer, RECIPES, Tone};
use crate::spin::{AT_ONCE, ROTOR_ACCEL, follow, prop_speed, rotor_speed};
use crate::wear;
use crate::muzzles::{MUZZLES, Muzzle, SMALL_ARMS};
use crate::paint::{APRON_WIDTH, BED, BED_EDGE, BED_EDGE_WIDTH, FLOORS, FOOT_SHADE, FOOT_SHADE_REACH, GRASS as MEADOW_GRASS, GRAVEL, LITTER, LITTER_MIN, Layer, MEADOW, NOISE_CASES, OPEN, STRAW, TEXELS_PER_METRE, TREE_SHADE, TREE_SHADE_REACH, cover_colour, cover_layers, layer_salt, layer_tile};
use crate::prizes::LYING;
use crate::emblems::{EMBLEMS, emblems};
use crate::ragdolls::HEAD_LENGTH;
use crate::ranks::{SLIDE_CORNER, SLIDE_WIDTH, insignia};
use crate::tyres::{CLOD_RATE, CLOD_SPAN, CLOD_SPEED, CLODS, DOWNWASH_HEIGHT, DUST as TYRE_DUST, GRASS, GRASS_DUST, GRAVEL_FROM, GRAVEL_RATE, JUMP, Kick, MARK_JUMP, MARK_LIFE, MARK_LIFT, MARK_RANGE, MARK_STEP, MARKS, MARKS_KEPT, Marked, PLOUGHED, RUT, SLIP, SLIP_CASES, SNOW, SPRAY_RATE, SPRAY_SPEED, STONES, TYRE_PARTICLES, TYRE_SMOKE, tyre_slip};
use crate::trees::{BARK_REPEAT, BIRCH_BARK, BIRCH_BOW, LEAF_SPRAY, BIRCH_LEADER, CARVINGS, FOOT, HASH_CASES, LEAFY, LEAVES, PINE, PINE_BARK, PINE_SPRAY, Part, ROCK_LEVELS, SINK, SPRUCE, SPRUCE_SPRAY, STONE_SHADE, STONES as ROCK_STONES, TREE_FADE, TREE_LEVELS, TREES, TRUNK_BARK, TRUNK_BIRCH, TURN_CASES, hash_at, tree_turn};
use crate::tracers::{DISC_DRIVER, DISC_PUTTER, LIVE_GRENADE, Ribbon, SHEATH_GLOW, SHEATH_WIDTH, TRACER_OF, TRACERS};

fn list<T>(items: impl IntoIterator<Item = T>, each: impl Fn(T) -> String) -> String {
    items.into_iter().map(each).collect::<Vec<_>>().join(", ")
}

fn point(at: Option<[f32; 3]>) -> String {
    at.map_or("null".into(), |[x, y, z]| format!("[{x}, {y}, {z}]"))
}

fn muzzle(m: &Muzzle) -> String {
    format!(
        "\"{}\": {{\"flash\": {}, \"star\": {}, \"flame\": {}, \"smoke\": {}, \"puff\": {}, \"tone\": [{}], \"alpha\": {}, \"hang\": {}, \"brake\": {}, \"sparks\": {}, \"embers\": {}, \"dust\": {}, \"linger\": {}, \"wisps\": {}, \"heat\": {}, \"light\": {{\"color\": {}, \"intensity\": {}, \"radius\": {}, \"life\": {}}}}}",
        m.name, m.flash, m.star, m.flame, m.smoke, m.puff, list(m.tone.iter(), u32::to_string), m.alpha, m.hang, m.brake, m.sparks, m.embers, m.dust, m.linger, m.wisps, m.heat, m.light.colour, m.light.strength, m.light.reach, m.light.life
    )
}

fn blast(b: &Blast) -> String {
    format!(
        "\"{}\": {{\"fire\": {}, \"kind\": \"{}\", \"burn\": {}, \"jet\": {}, \"sparks\": {}, \"smoke\": {}, \"column\": {}, \"smokeColor\": [{}, {}], \"fingers\": {}, \"fan\": [{}, {}], \"dirt\": {}, \"chunks\": {}, \"ring\": {}, \"wreck\": {}, \"cooks\": [{}, {}]}}",
        b.name, b.fire, b.kind.name(), b.burn, b.jet, b.sparks, b.smoke, b.column, b.smoke_colour[0], b.smoke_colour[1], b.fingers, b.fan[0], b.fan[1], b.dirt, b.chunks, b.ring, b.wreck, b.cooks[0], b.cooks[1]
    )
}

fn soil(s: &Soil) -> String {
    format!("{{\"color\": {}, \"clods\": {}, \"dust\": {}, \"sparks\": {}}}", s.colour, s.clods, s.dust, s.sparks)
}

fn blast_light(l: &BlastLight) -> String {
    format!("{{\"color\": {}, \"strength\": {}, \"byFire\": {}, \"reach\": {}, \"life\": {}, \"rise\": [{}, {}]}}", l.colour, l.strength, l.by_fire, l.reach, l.life, l.rise[0], l.rise[1])
}

fn ribbon(r: &Ribbon) -> String {
    let narrowed = r.true_width.map_or(String::new(), |near| format!(", \"trueWidth\": {near}, \"minPixels\": {}", r.least.unwrap_or(0.0)));
    let near = r.near_fade.map_or(String::new(), |near| format!(", \"nearFade\": {near}"));
    format!(
        "{{\"color\": {}, \"colorEnd\": {}, \"glow\": {}, \"alpha\": {}, \"life\": {}, \"width\": {}, \"taper\": {}{narrowed}{near}, \"blend\": \"{}\", \"sheath\": {}, \"soft\": {}, \"round\": {}, \"fog\": {}, \"step\": {}, \"wander\": {}, \"drift\": {}}}",
        r.colour, r.colour_end, r.glow, r.alpha, r.life, r.width, r.taper, if r.added { "additive" } else { "alpha" }, r.added && r.sheath, r.soft, r.round, r.fog, r.step, r.wander, r.drift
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
    let (l, s, b, p, y) = (LEAVES, SPRUCE, BIRCH_BARK, PINE_BARK, LEAF_SPRAY);
    let lines = [
        format!("\"trunks\": {{\"bark\": {TRUNK_BARK}, \"birch\": {TRUNK_BIRCH}}}"),
        format!("\"kinds\": [{}]", list(TREES, |(kind, parts)| format!("\n      [{kind}, [{}]]", list(parts, part)))),
        format!(
            "\"leafy\": [{}]",
            list(LEAFY, |(kind, y)| format!(
                "[{kind}, {{\"aspect\": {}, \"clump\": {}, \"most\": {}, \"tufts\": {}, \"core\": {}, \"limbs\": {}, \"hang\": {}, \"cards\": {}, \"more\": {}}}]",
                y.aspect, y.clump, y.most, y.tufts, y.core, y.limbs, y.hang, y.cards, y.more
            ))
        ),
        format!(
            "\"leafSpray\": {{\"px\": {}, \"spread\": {}, \"leaves\": {:?}, \"length\": {}, \"sizes\": {:?}, \"width\": {}, \"blade\": {:?}, \"tone\": {}, \"fold\": {}, \"yellowed\": {}, \"card\": {}, \"strand\": {:?}, \"lift\": {:?}, \"droop\": {}}}",
            y.px, y.spread, y.leaves, y.length, y.sizes, y.width, y.blade, y.tone, y.fold, y.yellowed, y.card, y.strand, y.lift, y.droop
        ),
        {
            let n = SPRUCE_SPRAY;
            format!(
                "\"spruceSpray\": {{\"twigs\": {:?}, \"needles\": {}, \"length\": {}, \"width\": {}, \"lean\": {}, \"tone\": {}, \"bare\": {}, \"whorls\": {}, \"old\": {}, \"boughs\": {:?}, \"pitch\": {:?}, \"sag\": {}, \"upturn\": {}, \"bend\": {}, \"fold\": {}, \"roll\": {}, \"wide\": {}, \"shade\": {:?}, \"crowd\": {}, \"trunk\": {:?}, \"leader\": {:?}}}",
                n.twigs, n.needles, n.length, n.width, n.lean, n.tone, n.bare, n.whorls, n.old, n.boughs, n.pitch, n.sag, n.upturn, n.bend, n.fold, n.roll, n.wide, n.shade, n.crowd, n.trunk, n.leader
            )
        },
        {
            let n = PINE_SPRAY;
            format!(
                "\"pineSpray\": {{\"brushes\": {}, \"needles\": {}, \"length\": {}, \"shortest\": {}, \"width\": {}, \"fan\": {}, \"tone\": {}}}",
                n.brushes, n.needles, n.length, n.shortest, n.width, n.fan, n.tone
            )
        },
        {
            let n = PINE;
            format!(
                "\"pine\": {{\"aspect\": {}, \"trunk\": {:?}, \"crook\": {}, \"copper\": {}, \"turns\": {:?}, \"limbs\": {}, \"from\": {:?}, \"reach\": {:?}, \"uneven\": {}, \"climb\": {:?}, \"upturn\": {}, \"bend\": {}, \"thick\": {:?}, \"stubs\": {}, \"dead\": {:?}, \"stub\": {}, \"cards\": {}, \"inner\": {:?}, \"card\": {:?}, \"lift\": {:?}, \"roll\": {}, \"shade\": {:?}}}",
                n.aspect, n.trunk, n.crook, n.copper, n.turns, n.limbs, n.from, n.reach, n.uneven, n.climb, n.upturn, n.bend, n.thick, n.stubs, n.dead, n.stub, n.cards, n.inner, n.card, n.lift, n.roll, n.shade
            )
        },
        format!(
            "\"leaves\": {{\"inner\": {}, \"from\": {}, \"over\": {}, \"below\": {}, \"warm\": {}, \"core\": {}, \"clump\": [{}, {}], \"lumps\": {}, \"own\": {}, \"inset\": {}, \"lean\": {}, \"tuft\": {}}}",
            l.inner, l.from, l.over, l.below, l.warm, l.core, l.clump[0], l.clump[1], l.lumps, l.own, l.inset, l.lean, l.tuft
        ),
        format!(
            "\"spruce\": {{\"aspect\": {}, \"tier\": {:?}, \"jitter\": {:?}}}",
            s.aspect, s.tier, s.jitter
        ),
        format!("\"birch\": {{\"bow\": {BIRCH_BOW}, \"leader\": {BIRCH_LEADER}}}"),
        format!("\"barkRepeat\": {BARK_REPEAT}"),
        format!("\"pineBark\": {{\"plate\": {:?}, \"furrow\": {:?}, \"furrows\": {:?}, \"patches\": {:?}, \"fade\": {:?}}}", p.plate, p.furrow, p.furrows, p.patches, p.fade),
        format!("\"birchBark\": {{\"dark\": {:?}, \"lines\": {:?}, \"cut\": {:?}, \"fissures\": {:?}, \"foot\": {:?}, \"fade\": {:?}}}", b.dark, b.lines, b.cut, b.fissures, b.foot, b.fade),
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

/// How far a soldier's head runs along its joint, metres, where a wound is pinned to it.
fn ragdolls_json() -> String {
    format!("{{\"headLength\": {HEAD_LENGTH}}}")
}

/// How someone on foot is drawn.
fn figure_json() -> String {
    let names = |names: &[&str]| list(names, |name| format!("\"{name}\""));
    let g = GAIT;
    let lines = [
        format!("\"people\": {{{}}}", list(PEOPLE, |people| format!("\"{}\": [{}]", people.name, names(people.bodies)))),
        format!("\"women\": [{}], \"tones\": [{}]", names(&WOMEN), names(&TONES)),
        format!("\"civilianTops\": [{}]", list(CIVILIAN_TOPS, |top| top.to_string())),
        format!("\"coats\": [{}], \"coatYellow\": {COAT_YELLOW}", list(COATS, |(colour, cloth)| format!("[{colour}, {cloth}]"))),
        format!("\"zombie\": {{\"rags\": {ZOMBIE_RAGS}, \"skin\": {ZOMBIE_SKIN}, \"dirt\": {ZOMBIE_DIRT}, \"walkSpeed\": {ZOMBIE_WALK_SPEED}, \"stepsFrom\": {ZOMBIE_STEPS_FROM}}}"),
        format!("\"salts\": {{\"body\": {SALT_BODY}, \"top\": {SALT_TOP}, \"tone\": {SALT_TONE}}}"),
        format!("\"pickChecks\": [{}]", list(PICK_CASES, |(id, salt, n)| format!("[{id}, {salt}, {n}, {}]", pick(id, salt, n)))),
        format!("\"weapons\": [{}]", list(WEAPONS, |(item, node)| format!("[{item}, \"{node}\"]"))),
        format!(
            "\"sights\": [{}]",
            list(crate::sights::SIGHTS, |(item, s)| format!(
                "{{\"item\": {item}, \"back\": {}, \"up\": {}, \"left\": {}, \"radius\": {}, \"zoom\": {}, \"dot\": {}, \"marks\": [{}]}}",
                s.back, s.up, s.left, s.radius, s.zoom, s.dot, list(s.marks, |far| s.sunk(*far).to_string())
            ))
        ),
        format!("\"paces\": {{{}}}", list(PACES, |(clip, pace)| format!("\"{clip}\": {pace}"))),
        format!("\"hard\": {{\"walk\": {}, \"run\": {}, \"crouch\": {}, \"crawl\": {}, \"zombie\": {}}}", HARD.walk, HARD.run, HARD.crouch, HARD.crawl, HARD.zombie),
        format!("\"footfalls\": [{}, {}], \"stepFeet\": {STEP_FEET}, \"stepAir\": {STEP_AIR}", FOOTFALLS[0], FOOTFALLS[1]),
        format!(
            "\"gait\": {{\"still\": {}, \"fullStep\": {}, \"walk\": {}, \"run\": {}, \"blend\": {}, \"air\": {}, \"crouch\": {}, \"lie\": {}, \"slide\": {}, \"fall\": {}, \"switch\": {}, \"wayHold\": {}, \"takeoffVy\": {}, \"freefallVy\": {}, \"freefallAfter\": {}, \"twistLimit\": {}, \"twistSettled\": {}, \"turnRate\": {}, \"stepPerTurn\": {}, \"lying\": {}}}",
            g.still, g.full_step, g.walk, g.run, g.blend, g.air, g.crouch, g.lie, g.slide, g.fall, g.switch, g.way_hold, g.takeoff_vy, g.freefall_vy, g.freefall_after, g.twist_limit, g.twist_settled, g.turn_rate, g.step_per_turn, g.lying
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
        format!("\"jump\": {JUMP}"),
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

/// What a round leaves on a vehicle's armour.
fn hull_json() -> String {
    let lines = [
        format!("\"scarBits\": {{\"dent\": {SCAR_DENT}, \"hole\": {SCAR_HOLE}, \"gouge\": {SCAR_GOUGE}, \"soot\": {SCAR_SOOT}, \"hot\": {SCAR_HOT}, \"crack\": {SCAR_CRACK}, \"blood\": {SCAR_BLOOD}}}"),
        format!("\"looks\": {{{}}}", list(SCARS, |l| format!("\"{}\": {{\"reach\": {}, \"depth\": {}, \"style\": {}}}", l.name, l.reach, l.depth, l.style))),
        format!(
            "\"hits\": [{}]",
            list(STYLES, |style| {
                let h = hit(style);
                format!("\n      {{\"style\": {style}, \"met\": \"{}\", \"big\": {}, \"heavy\": {}, \"look\": \"{}\", \"calibre\": {}, \"strength\": {}, \"jolt\": {}}}", h.met.name(), h.big, h.heavy, h.look.name, h.calibre, h.strength, h.jolt)
            })
        ),
        format!("\"size\": {{\"per\": {SIZE_PER}, \"bounds\": [{}, {}]}}", HULL_SIZE_BOUNDS[0], HULL_SIZE_BOUNDS[1]),
        format!(
            "\"soot\": {{\"within\": {SOOT_WITHIN}, \"strength\": {SOOT_STRENGTH}, \"radius\": {SOOT_RADIUS}, \"edge\": {SOOT_EDGE}, \"near\": {SOOT_NEAR}, \"checks\": [{}]}}",
            list([(7.0, 0.0, 1.0), (7.0, 1.0, 1.0), (3.5, 0.4, 4.0), (12.0, 0.75, 0.3)], |(radius, share, size)| format!("[{radius}, {share}, {size}, {}]", soot(radius, share, size)))
        ),
    ];
    format!("{{\n    {}\n  }}", lines.join(",\n    "))
}

/// How a car shows its crash damage.
fn wear_json() -> String {
    format!(
        "{{\"lightsBreak\": {}, \"glassCracks\": {}, \"bumperFalls\": {}, \"doorFalls\": {}, \"maxDent\": {}, \"dentReach\": {}, \"maxCamber\": {}, \"doorFollow\": {}, \"tornKeeps\": {}, \"flungKeeps\": {}, \"fling\": [{}, {}], \"broken\": {}, \"cracked\": {}, \"wreckPieces\": [{}], \"wreckOut\": [{}, {}], \"wreckUp\": [{}, {}], \"wreckSpin\": {}}}",
        wear::LIGHTS_BREAK, wear::GLASS_CRACKS, wear::BUMPER_FALLS, wear::DOOR_FALLS, wear::MAX_DENT, wear::DENT_REACH, wear::MAX_CAMBER, wear::DOOR_FOLLOW, wear::TORN_KEEPS, wear::FLUNG_KEEPS, wear::FLING[0], wear::FLING[1], wear::BROKEN, wear::CRACKED,
        list(wear::WRECK_PIECES, |name| format!("\"{name}\"")), wear::WRECK_OUT[0], wear::WRECK_OUT[1], wear::WRECK_UP[0], wear::WRECK_UP[1], wear::WRECK_SPIN
    )
}

/// The ground as it is heard, and the cases the browser's `groundOf` and `surfaceWetness` are held to.
fn ground_json() -> String {
    let lines = [
        format!("\"stepWade\": {STEP_WADE}, \"stepFloor\": {STEP_FLOOR}"),
        format!("\"grounds\": [{}]", list(Ground::ALL, |ground| format!("\"{}\"", ground.name()))),
        format!("\"wetChecks\": [{}]", list(SURFACES, |surface| format!("[{surface}, {}]", wetness(surface)))),
        format!(
            "\"groundChecks\": [{}]",
            list(SURFACES.flat_map(|surface| [(false, false), (true, false), (false, true), (true, true)].map(|(winter, iced)| (surface, winter, iced))), |(surface, winter, iced)| format!(
                "[{surface}, {winter}, {iced}, \"{}\"]",
                ground_of(surface, winter, iced).name()
            ))
        ),
    ];
    format!("{{\n    {}\n  }}", lines.join(",\n    "))
}

/// How rotors, propellers and screws are drawn turning, and the cases the browser's `rotorSpeed`,
/// `propSpeed` and `followSpeed` are held to: each helicopter told a share, flown and unflown, and each
/// kind with a propeller or screw flown at a standstill, slow and past its fastest, cut and unflown.
fn spin_json() -> String {
    let rotors = KINDS.iter().filter_map(|look| look.rotor.map(|rotor| (look.kind, rotor)));
    let rotor_cases = rotors.flat_map(|(kind, rotor)| [(Some(0.5), false), (Some(1.0), true), (None, true), (None, false)].map(|(air, piloted)| (kind, rotor, air, piloted)));
    let props = KINDS.iter().filter_map(|look| look.prop.map(|prop| (look.kind, prop)));
    let prop_cases = props.flat_map(|(kind, prop)| [(true, false, 0.0), (true, false, 4.5), (true, false, 35.0), (true, true, 12.0), (false, false, 12.0)].map(|(piloted, cut, ground)| (kind, prop, piloted, cut, ground)));
    let follow_cases = [(0.0, 45.0, 30.0, 30.0, 0.25), (45.0, 0.0, 30.0, 30.0, 0.25), (0.0, 60.0, AT_ONCE, 30.0, 0.011), (60.0, 0.0, AT_ONCE, 30.0, 0.011), (20.0, 22.0, 14.0, 14.0, 0.5), (9.0, 0.0, AT_ONCE, AT_ONCE, 0.0)];
    let lines = [
        format!("\"rotorAccel\": {ROTOR_ACCEL}"),
        format!(
            "\"rotorChecks\": [{}]",
            list(rotor_cases, |(kind, rotor, air, piloted)| format!("[{kind}, {}, {piloted}, {}]", air.map_or("null".into(), |air: f32| air.to_string()), rotor_speed(rotor, air, piloted)))
        ),
        format!(
            "\"propChecks\": [{}]",
            list(prop_cases, |(kind, prop, piloted, cut, ground)| format!("[{kind}, {piloted}, {cut}, {ground}, {}]", prop_speed(prop, piloted, cut, ground)))
        ),
        format!(
            "\"followChecks\": [{}]",
            list(follow_cases, |(drawn, told, up, down, seconds)| format!("[{drawn}, {told}, {up}, {down}, {seconds}, {}]", follow(drawn, told, up, down, seconds)))
        ),
    ];
    format!("{{\n    {}\n  }}", lines.join(",\n    "))
}

/// The sounds made without a recording.
fn sounds_json() -> String {
    let range = |[least, most]: [f32; 2]| format!("[{least}, {most}]");
    let sound_layer = |l: &SoundLayer| {
        let tone = match l.tone {
            Tone::Burst(pass) => format!("\"burst\": \"{}\"", pass.name()),
            Tone::Ping(wave) => format!("\"ping\": \"{}\"", wave.name()),
        };
        format!(
            "{{{tone}, \"from\": {}, \"to\": {}, \"length\": {}, \"level\": {}, \"delay\": {}, \"count\": {}, \"every\": {}}}",
            range(l.from), l.to, range(l.length), range(l.level), range(l.delay), l.count, l.every
        )
    };
    format!("{{\n    {}\n  }}", RECIPES.iter().map(|r| format!("\"{}\": {{\"seconds\": {}, \"layers\": [{}]}}", r.name, r.seconds, list(r.layers, sound_layer))).collect::<Vec<_>>().join(",\n    "))
}

/// What effects look like: blasts, muzzles, the ground thrown up, halos, splashes and what rounds
/// leave behind them.
fn effects_json() -> String {
    let lines = [
        format!("\"muzzles\": {{\n    {}\n  }}", MUZZLES.iter().map(|m| muzzle(m)).collect::<Vec<_>>().join(",\n    ")),
        format!("\"smallArms\": [{}]", list(SMALL_ARMS, |(item, m)| format!("{{\"item\": {item}, \"muzzle\": \"{}\"}}", m.name))),
        format!("\"blasts\": {{\n    {}\n  }}", BLASTS.iter().map(blast).collect::<Vec<_>>().join(",\n    ")),
        format!("\"weaponBlasts\": [{}]", list(WEAPON_BLASTS, |w| format!("{{\"weapon\": {}, \"radius\": {}, \"blast\": \"{}\"}}", w.weapon, w.radius, w.blast.name))),
        format!("\"blastLights\": {{\"flash\": {}, \"afterglow\": {}, \"sizeRadius\": {SIZE_RADIUS}, \"sizeBounds\": [{}, {}], \"burn\": {BURN}}}", blast_light(&FLASH), blast_light(&AFTERGLOW), SIZE_BOUNDS[0], SIZE_BOUNDS[1]),
        {
            let range = |[least, most]: [f32; 2]| format!("[{least}, {most}]");
            format!(
                "\"blastVary\": {{\"fire\": {}, \"height\": {}, \"spread\": {}, \"lopsided\": {}, \"tint\": {}}},\n  \"cookOffs\": {{\"after\": {}, \"size\": {}, \"off\": {}}},\n  \"struckHigh\": {STRUCK_HIGH},\n  \"blastThrown\": [{}, {}]",
                range(VARY.fire), range(VARY.height), range(VARY.spread), range(VARY.lopsided), range(VARY.tint), range(COOK_OFFS.after), range(COOK_OFFS.size), COOK_OFFS.off, THROWN[0], THROWN[1]
            )
        },
        format!(
            "\"ground\": {{\"thrown\": [{}], \"bare\": {}, \"struck\": {}, \"snow\": {}, \"water\": {WATER_THROWN}, \"wreck\": {WRECK_THROWN}, \"dust\": {DUST}, \"hazeShare\": {HAZE_SHARE}, \"wreckHaze\": {WRECK_HAZE}}}",
            list(GROUND_THROWN, |(surface, thrown)| format!("{{\"surface\": {surface}, \"soil\": {}}}", soil(&thrown))),
            soil(&BARE),
            soil(&STRUCK),
            soil(&SNOW_THROWN)
        ),
        format!("\"halo\": {{\"spread\": {}, \"reach\": {}, \"strength\": {}, \"linger\": {}}}", HALO.spread, HALO.reach, HALO.strength, HALO.linger),
        format!("\"splash\": {{\"range\": {SPLASH_RANGE}, \"drops\": {SPLASH_DROPS}, \"spray\": {SPRAY}, \"mist\": {MIST}}}"),
        format!("\"boltGreen\": {BOLT_GREEN}"),
        format!("\"discs\": {{\"driver\": {DISC_DRIVER}, \"putter\": {DISC_PUTTER}}}"),
        format!("\"sheath\": {{\"width\": {SHEATH_WIDTH}, \"glow\": {SHEATH_GLOW}}}"),
        format!("\"tracers\": {{\n    {}\n  }}", TRACERS.iter().map(|t| format!("\"{}\": [{}]", t.name, list(t.ribbons, ribbon))).collect::<Vec<_>>().join(",\n    ")),
        format!("\"liveGrenade\": {{\"every\": {}, \"lit\": {}, \"color\": {}, \"glow\": {}, \"size\": {}}}", LIVE_GRENADE.every, LIVE_GRENADE.lit, LIVE_GRENADE.colour, LIVE_GRENADE.glow, LIVE_GRENADE.size),
        {
            let (d, range) = (STEP_DUST, |[least, most]: [f32; 2]| format!("[{least}, {most}]"));
            let dust = format!(
                "\"puffs\": {}, \"from\": {}, \"out\": {}, \"up\": {}, \"life\": {}, \"size\": [{}, {}, {}], \"alpha\": {}, \"drag\": {}",
                d.puffs.browser, range(d.from), range(d.out), range(d.up), range(d.life), d.size[0], d.size[1], d.size[2], d.alpha, d.drag
            );
            let pads = list(PADS, |pad| format!("[{}, {}, {}, {}]", pad.at[0], pad.at[1], pad.half[0], pad.half[1]));
            format!("\"footfall\": {{\"pads\": [{pads}], \"round\": {PAD_ROUND}, \"dust\": {{{dust}}}, \"heard\": {STEP_HEARD}, \"smashed\": {SMASHED}, \"felt\": {STEP_FELT}, \"shake\": {}}}", STEP_SHAKE.browser)
        },
        format!("\"tyres\": {}", tyres_json()),
        format!("\"figure\": {}", figure_json()),
        format!("\"ragdolls\": {}", ragdolls_json()),
        format!("\"trees\": {}", trees_json()),
        format!("\"paint\": {}", paint_json()),
        format!("\"hull\": {}", hull_json()),
        format!("\"wear\": {}", wear_json()),
        format!("\"spin\": {}", spin_json()),
        format!("\"farWheels\": {}", crate::tracks::FAR_WHEELS),
        format!("\"underfoot\": {}", ground_json()),
        format!("\"sounds\": {}", sounds_json()),
        format!("\"engines\": [{}\n  ]", list(SOUNDS, |sound| format!("\n    {}", kind_sound(sound)))),
        format!("\"tracerOf\": [{}]", list(TRACER_OF, |(projectile, t)| format!("{{\"projectile\": {projectile}, \"tracer\": \"{}\"}}", t.name))),
    ];
    lines.join(",\n  ")
}

fn synth(s: &SynthSpec) -> String {
    let firing = s.firing.map_or(String::new(), |firing| format!("\"firing\": [{}], ", list(firing, f64::to_string)));
    let howl = s.howl.map_or(String::new(), |h| {
        format!(
            ", \"howl\": {{\"level\": {}, \"ratio\": {}, \"detune\": {}, \"formants\": [{}, {}], \"q\": {}, \"breath\": {}, \"waver\": {}, \"depth\": {}}}",
            h.level, h.ratio, h.detune, h.formants[0], h.formants[1], h.q, h.breath, h.waver, h.depth
        )
    });
    format!(
        "{{\"cylinders\": {}, \"stroke\": {}, {firing}\"imbalance\": {}, \"jitter\": {}, \"pulse\": {}, \"knock\": {}, \"pipe\": {}, \"resonance\": {}, \"body\": {}, \"intake\": {}, \"mech\": {}, \"crackle\": {}, \"whine\": {}, \"whineRatio\": {}, \"roar\": {}, \"roarHz\": {}, \"gain\": {}{howl}}}",
        s.cylinders, s.stroke, s.imbalance, s.jitter, s.pulse, s.knock, s.pipe, s.resonance, s.body, s.intake, s.mech, s.crackle, s.whine, s.whine_ratio, s.roar, s.roar_hz, s.gain
    )
}

/// How a kind is heard, as the browser's `KindSound`.
fn kind_sound(sound: &crate::engines::KindSound) -> String {
    let chop = format!("{{\"type\": \"{}\", \"hz\": {}}}", if sound.chop.kind == ChopFilter::Bandpass { "bandpass" } else { "lowpass" }, sound.chop.hz);
    let engine = sound.engine.map_or("{\"name\": \"none\"}".into(), |m| {
        let name = match m.name {
            Drive::Gears => "gears",
            Drive::Cvt => "cvt",
            Drive::Electric => "electric",
            Drive::Marine => "marine",
            Drive::Rotary => "rotary",
            Drive::Rotor => "rotor",
            Drive::Props => "props",
            Drive::Flat => "flat",
            Drive::Ion => "ion",
        };
        format!(
            "{{\"name\": \"{name}\", \"synth\": {}, \"idle\": {}, \"redline\": {}, \"spin\": {}, \"shifts\": [{}], \"top\": {}, \"level\": {}, \"tracks\": {}}}",
            synth(&m.synth),
            m.idle,
            m.redline,
            m.spin,
            list(m.shifts, f64::to_string),
            m.top,
            m.level,
            m.tracks
        )
    });
    format!("{{\"kind\": {}, \"chop\": {chop}, \"engine\": {engine}}}", sound.kind)
}

/// The tables as JSON, each kind on its own line, colours as numbers (0xrrggbb).
fn looks_json() -> String {
    let kinds: Vec<String> = KINDS.iter().map(|look| {
        let paint = match look.paint {
            Paint::Modelled => "null".into(),
            Paint::Coats(coats) => format!("{{\"coats\": [{}]}}", list(coats, u32::to_string)),
            Paint::Camo(camo) => format!("{{\"camo\": [{}]}}", list(camo, |[a, b, c, d]| format!("[{a}, {b}, {c}, {d}]"))),
        };
        let slide = look.slide.map_or("null".into(), |s| format!("{{\"stroke\": {}, \"seconds\": {}, \"eased\": {}, \"along\": {}}}", s.stroke, s.seconds, s.eased, s.along));
        let rotor = look.rotor.map_or("null".into(), |r| format!("{{\"speed\": {}, \"tail\": {}}}", r.speed, r.tail));
        let prop = look.prop.map_or("null".into(), |p| {
            let cut = p.cut.map_or("null".into(), |cut| cut.to_string());
            format!("{{\"speed\": {}, \"perSpeed\": {}, \"fastest\": {}, \"cut\": {cut}, \"up\": {}, \"down\": {}}}", p.speed, p.per_speed, p.fastest, p.up, p.down)
        });
        let searchlight = match look.searchlight {
            None => "null".into(),
            Some(Searchlight::Nose { at, ahead, dip }) => format!("{{\"nose\": {}, \"ahead\": {ahead}, \"dip\": {dip}}}", point(Some(at))),
        };
        let weathering = look.weathering.map_or("null".into(), |w| format!("{{\"wear\": [{}, {}]}}", w.wear[0], w.wear[1]));
        let tracks = look.tracks.map_or("null".into(), |t| format!("{{\"pads\": {}, \"guides\": {}, \"steel\": {}, \"rubber\": {}, \"mud\": {}}}", t.pads, t.guides, t.steel, t.rubber, t.mud));
        let folds = |folds: &[Fold]| folds.iter().map(|f| format!("{{\"node\": \"{}\", \"axis\": [{}], \"angle\": {}, \"from\": {}, \"to\": {}}}", f.node, list(f.axis, |c| c.to_string()), f.angle, f.from, f.to)).collect::<Vec<_>>().join(", ");
        let gear = look.gear.map_or("null".into(), |g| format!("{{\"folds\": [{}], \"over\": {}, \"seconds\": {}}}", folds(g.folds), g.over, g.seconds));
        let ramp = folds(look.ramp);
        format!(
            "\n    {{\"kind\": {}, \"paint\": {paint}, \"slide\": {slide}, \"lamps\": {}, \"gun\": {}, \"marks\": {}, \"rotor\": {rotor}, \"prop\": {prop}, \"searchlight\": {searchlight}, \"enclosed\": {}, \"weathering\": {weathering}, \"tracks\": {tracks}, \"gear\": {gear}, \"ramp\": [{ramp}]}}",
            look.kind,
            look.lamps,
            look.gun.map_or("null".into(), |gun| format!("\"{}\"", gun.name)),
            look.marks,
            look.enclosed
        )
    }).collect();
    let kinds = kinds.join(",");
    format!(
        "{{\n  \"kinds\": [{kinds}\n  ],\n  \"bodyColours\": [{}],\n  \"blood\": {BLOOD},\n  \"bloodThin\": {BLOOD_THIN},\n  \"crowd\": [{}, {}],\n  \"crowdShares\": [{}, {}],\n  \"thrusterRate\": {},\n  \"lying\": [{}],\n  \"emblems\": [{}],\n  \"slide\": {{\"width\": {SLIDE_WIDTH}, \"corner\": {SLIDE_CORNER}}},\n  \"insignia\": [{}],\n  {}\n}}\n",
        list(BODY_COLOURS, u32::to_string),
        CROWD.browser[0],
        CROWD.browser[1],
        CROWD_SHARES[0],
        CROWD_SHARES[1],
        THRUSTER_RATE.browser,
        list(LYING, |l| format!("{{\"kind\": {}, \"lift\": {}, \"scale\": {}}}", l.kind, l.lift, l.scale)),
        list(EMBLEMS.iter().flat_map(|&(kind, _)| emblems(kind).map(move |laid| (kind, laid))), |(kind, laid)| {
            format!("{{\"kind\": {kind}, \"node\": {}, \"at\": [{}], \"turn\": [{}], \"size\": {}}}", laid.node.map_or("null".into(), |node| format!("\"{node}\"")), list(laid.at, |c| c.to_string()), list(laid.turn, |c| c.to_string()), laid.size)
        }),
        list(0..shared::ranks::RANKS.len(), |rank| {
            let insignia = insignia(rank);
            format!("\n    {{\"slide\": {}, \"strokes\": [{}]}}", insignia.slide, list(insignia.strokes, |s| format!("[{}, {}, {}, {}, {}, {}]", s.from[0], s.from[1], s.to[0], s.to[1], s.width, s.colour)))
        }),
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
