/**
 * A vehicle worn by the field (Material.weathering): paint chipped to a pale primer and to steel along
 * its outward edges, the steel gone to rust in patches, rust and grime run down its upright sides, dirt
 * gathered in its inward corners, and dust on what faces up. Worked out in the mesh's own frame, so it moves with the part, and with no texture: the
 * geometry's custom attribute says how far each pixel is from the creases of its triangle's edges
 * (`creaseData` in the client's `render/creases.ts`):
 *
 * - x, y and z: the distance from each of the triangle's three edges, metres, divided by how sharp the
 *   crease there is (a gentle one wears a thinner band); an edge on a flat face is 100 m further, so it
 *   never counts. A distance to a line is linear over a triangle, so it is exact at every pixel.
 * - w: 16 × a bit for each of x, y and z that is an inward crease, plus the vertex's height over the
 *   vehicle's lowest point, metres (under 16).
 *
 * Needs the scars' noise (`scarNoise`, in COMMON_WGSL) before it.
 */
export const WEATHERED_WGSL = /* wgsl */ `
// Linear colours: the primer under the paint, worn steel, fresh and dark rust, grime and dust.
const WEATHER_PRIMER = vec3f(0.27, 0.26, 0.2);
const WEATHER_STEEL = vec3f(0.2, 0.2, 0.21);
const WEATHER_RUST = vec3f(0.26, 0.075, 0.02);
const WEATHER_RUST_DARK = vec3f(0.09, 0.028, 0.01);
const WEATHER_GRIME = vec3f(0.035, 0.03, 0.02);
const WEATHER_DUST = vec3f(0.36, 0.3, 0.21);
// How far from a sharp outward edge the paint is worn off at full wear, metres, and the share of that
// band nearest the edge where it is worn to the steel.
const WEATHER_CHIP = 0.045;
const WEATHER_STEEL_SHARE = 0.45;
// How far from an inward crease dirt gathers and the light is shut out, metres.
const WEATHER_CREASE = 0.16;
// How wide a streak run down an upright face is, metres, and how far it runs before it changes, metres.
const WEATHER_STREAK_WIDE = 0.035;
const WEATHER_STREAK_RUN = 0.9;

struct WeatherLook {
  rgb: vec3f,
  // How much bare steel shows, 0 to 1: it glints in the sun.
  bare: f32,
}

// \`rgb\` worn at local \`p\` on a face with local normal \`n\` (unit), with the geometry's \`custom\` as
// above, on a vehicle worn \`wear\` (0 to 1) whose chips and streaks lie where its \`seed\` (0 to 1) puts
// them, where a pixel spans \`pixel\` metres.
fn weatheredLook(rgb: vec3f, p: vec3f, n: vec3f, custom: vec4f, wear: f32, seed: f32, pixel: f32) -> WeatherLook {
  let o = vec3f(97.0, 61.0, 37.0) * seed;
  let mask = u32(custom.w / 16.0);
  let height = custom.w - f32(mask) * 16.0;
  let inward = vec3<bool>((mask & 1u) != 0u, (mask & 2u) != 0u, (mask & 4u) != 0u);
  let outer = select(custom.xyz, vec3f(1e3), inward);
  let inner = select(vec3f(1e3), custom.xyz, inward);
  let convex = min(outer.x, min(outer.y, outer.z));
  let concave = min(inner.x, min(inner.y, inner.z));
  // Some places took more of the weather than others.
  let worn = wear * mix(0.45, 1.45, scarNoise(p * 1.7 + o));
  var out = rgb;

  // Chips along the outward edges: primer, then steel nearest the edge, their outline broken by a
  // fine grain. A band thinner than a few pixels would shimmer, so it fades out as it recedes.
  // Along an edge the wear comes and goes: knocked bare in stretches, nearly clean between them.
  let stretch = smoothstep(0.3, 0.75, scarNoise(p * 4.5 + o + vec3f(3.0)));
  let width = WEATHER_CHIP * worn * mix(0.15, 1.3, stretch);
  let grain = scarNoise(p * 38.0 + o) * 0.6 + scarNoise(p * 91.0 + o) * 0.4;
  let e = convex / max(width, 1e-4) + (grain - 0.5) * 1.6 + (1.0 - stretch) * 0.5;
  let soft = pixel / max(width, 1e-4) + 0.04;
  let near = 1.0 - smoothstep(width * 0.4, width * 1.6, pixel);
  let primer = (1.0 - smoothstep(1.0 - soft, 1.0 + soft, e)) * near;
  let steel = (1.0 - smoothstep(WEATHER_STEEL_SHARE - soft, WEATHER_STEEL_SHARE + soft, e)) * near;
  // Steel left bare goes to rust in patches, more of it the longer it has been out.
  let rusty = smoothstep(0.3, 0.6, scarNoise(p * 11.0 + o + vec3f(5.0)) + worn * 0.25);
  let rust = mix(WEATHER_RUST, WEATHER_RUST_DARK, scarNoise(p * 27.0 + o));
  out = mix(out, WEATHER_PRIMER, primer * 0.85);
  out = mix(out, mix(WEATHER_STEEL, rust, rusty), steel);
  var bare = steel * (1.0 - rusty);

  // Dirt in the inward creases, shutting out some of the light, and rust blooming where water stands
  // in a crease on a face that looks up.
  let crease = 1.0 - smoothstep(0.0, WEATHER_CREASE, concave + (grain - 0.5) * 0.04);
  out *= 1.0 - 0.45 * crease;
  out = mix(out, WEATHER_GRIME, crease * 0.45 * min(worn, 1.0));
  let pooled = (1.0 - smoothstep(0.0, WEATHER_CREASE * 0.6 * (0.5 + worn), concave)) * smoothstep(0.3, 0.8, n.y);
  out = mix(out, rust, pooled * smoothstep(0.45, 0.7, scarNoise(p * 7.0 + o + vec3f(9.0))) * min(worn, 1.0));

  // Streaks run down the upright faces: thin columns that start and stop, some grime, some rust.
  let upright = 1.0 - smoothstep(0.3, 0.6, abs(n.y));
  if (upright > 0.0) {
    let across = dot(p, normalize(vec3f(-n.z, 0.0, n.x) + vec3f(1e-5, 0.0, 0.0)));
    let column = scarNoise(vec3f(across / WEATHER_STREAK_WIDE, height / WEATHER_STREAK_RUN, seed * 13.0));
    let runs = smoothstep(0.35, 0.7, scarNoise(vec3f(across * 2.5, height * 0.7, seed * 7.0 + 3.0)));
    // Columns a pixel wide would shimmer: far off they blur into a faint even stain.
    let fine = 1.0 - smoothstep(WEATHER_STREAK_WIDE * 0.3, WEATHER_STREAK_WIDE, pixel);
    let streak = mix(0.25 * runs, smoothstep(0.55, 0.85, column) * runs, fine) * upright * min(worn, 1.0);
    let rusted = smoothstep(0.55, 0.7, scarNoise(vec3f(across * 5.0, 0.0, seed * 5.0 + 1.0)));
    out = mix(out, mix(WEATHER_GRIME, WEATHER_RUST_DARK, rusted), streak * 0.45);
  }

  // Dust settled on what faces up.
  let top = smoothstep(0.6, 0.9, n.y);
  out = mix(out, WEATHER_DUST, top * min(worn, 1.0) * (0.1 + 0.3 * scarNoise(p * 3.0 + o)));

  return WeatherLook(out, bare);
}
`
