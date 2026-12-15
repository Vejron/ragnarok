import { muzzleNamed } from './looks'

/**
 * How a gun's shot looks at its muzzle, by the kind of gun, from `crates/looks` (`looks::muzzles`), which
 * the Quest reads too. `Effects.gunfire` draws a shot from one and `Effects.barrelSmoke` the smoke after
 * it; `docs/EFFECTS.md#gunfire` has the whole of it.
 */
export { smallArmsOf, turretGunOf, type MuzzleProfile } from './looks'

/** A tank's or an anti-tank gun's cannon: a great flash, jets out of both sides of the brake, a bank of smoke and the ground blown clean. */
export const CANNON = muzzleNamed('cannon')
/** An autocannon: a small sharp flash and thin smoke each round, and a barrel that smokes more the longer it fires. */
export const AUTOCANNON = muzzleNamed('autocannon')
/** A Titan's rotary cannon: an autocannon's shot, larger, with a haze that thickens while the barrels turn. */
export const ROTARY = muzzleNamed('rotary')
/** A mortar: a flash and a column of smoke up out of the tube, and dust off the ground round its baseplate. */
export const MORTAR = muzzleNamed('mortar')
/** A black-powder gun: a long tongue of fire and a great bank of thick, dark smoke that hangs as the wind takes it. */
export const BLACK_POWDER = muzzleNamed('blackPowder')
/** A recoilless launcher's muzzle: a flash and a little smoke ahead (its backblast is drawn apart). */
export const LAUNCHER = muzzleNamed('launcher')
/** A walker's gun, which fires light and not powder: the flash alone. */
export const BEAM = muzzleNamed('beam')
/** An Ion's blasters, which fire light and not powder: no flame or smoke, only a green light thrown about (`Effects.blasterFlash` draws the flash). */
export const BLASTER = muzzleNamed('blaster')
/** A revolver or a flare gun: a short bright flash and a little puff that soon thins. */
export const PISTOL = muzzleNamed('pistol')
/** An assault rifle: a star of a flash, a puff of haze each round, and a barrel that wisps after a long burst. */
export const RIFLE = muzzleNamed('rifle')
/** A sniper's or an anti-tank rifle: a big flash with jets out of its muzzle brake, a cloud of haze that hangs, dust off the ground when fired low, and a smoking barrel. */
export const SNIPER = muzzleNamed('sniper')
/** A shotgun: a fat flash, a long tongue of fire and a puff of grey smoke. */
export const SHOTGUN = muzzleNamed('shotgun')
/** A vehicle's machine gun: a rifle's flash and a little haze each round. */
export const MACHINE_GUN = muzzleNamed('machineGun')
