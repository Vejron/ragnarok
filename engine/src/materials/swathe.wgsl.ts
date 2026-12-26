/**
 * The way the grass is combed at a place on the ground (world x and z, metres), as an angle from the x
 * axis, radians: still swathes a few metres across, which the turf's blades droop along.
 */
export const SWATHE_WGSL = /* wgsl */ `
fn grassSwathe(p: vec2f) -> f32 {
  return 2.2 * sin(p.x * 1.1 + 1.6 * sin(p.y * 0.7)) + 1.8 * sin(p.y * 0.9 - p.x * 0.4);
}
`
