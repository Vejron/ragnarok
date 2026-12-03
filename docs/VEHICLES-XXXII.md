# Vehicles XXXII: the police helicopter

The police helicopter (`KIND_POLICE_HELI`, 58) is a utility helicopter after the UH-1 "Huey", in Swedish police white with a blue and yellow band and POLIS on the boom. It has two seats. The pilot (seat 0) sits front right. The door gunner (seat 1) sits in the open right-hand cargo door behind the tank roof gun's 12.7 mm machine gun on a post. It has a searchlight under the nose and two blue beacons on the roof, and the pilot switches a siren with them. It is for players only: the map editor places it, and the wanted-star police ([EMERGENCY.md](EMERGENCY.md)) never send one.

## Flying it

It flies on the gunship's rotor model ([HELICOPTER.md](HELICOPTER.md)) with a tuning of its own (`FLIGHT` in `crates/shared/src/vehicles/police_heli.rs`):

| | Police helicopter | Air ambulance | Gunship |
|---|---|---|---|
| Mass | about 4 t | 2.6 t | 4.6 t |
| Rotor | two blades, 7.3 m | four, 5.1 m | five, 6 m |
| Flat out | about 55 m/s | 62 m/s | 50 m/s |
| Climb | about 8 m/s | 8 m/s | over 10 m/s |
| Hover lever | 0.588 | 0.56 | 0.53 |

It answers the cyclic and the pedals more slowly than the gunship (`pitch_rate`, `roll_rate`, `yaw_rate`), as its long, slow blades would. Its tail rotor sits on the left of the fin, out at the end of a boom six metres long, and like the others it can be shot away (`Part::TailRotor`, `HELI_TAIL_ROTOR_HP`). The helicopter then spins.

`POLICE_HELI_HOVER_LEVER` was measured by `the_police_helicopters_hover_lever_holds_it_out_of_ground_effect`.

## The door gun

The gun is a `MountDef` like any other (`MOUNTS` in `police_heli.rs`). It fires the tank roof gun's rounds at its rate and heat: ten a second, jamming after about six seconds on the trigger and clearing as it cools. It is shown as the turret (`Show::Turret`), so the client gets its aim, rounds and heat as a technical's gun does. It needs its breech (`Need::Breech`), a module round its receiver in the door.

It cannot turn all the way round, because the cabin is in the way. Nor can it swing about the nose, as the gunship's chin gun does. So `Aim::Mount` has a new field, `centre`: the yaw that the mount's arc of `yaw_limit` either side is laid about, in radians from the nose (+ left). For the door gun the centre is −1.57, straight out to the right, and the limit is 1.3: from 15° off the nose round to 15° off the tail. The arc's ends are taken from the middle of the arc (`Gunnery::turn`), so looking at the tail swings the gun back along the right side rather than through the cabin. A fresh mount starts at its centre (`Mount::fresh`). Every other mount has `centre: 0.0` and works as before. The client's `gun` rig takes the same centre as an optional fourth number, and `Cameras.limitGun` keeps the gunner's look in the same arc.

It points well down (`POLICE_HELI_GUN_PITCH_MIN`, −1.0 rad), so the gunner can shoot from a hover or a banked orbit. The gunner sits on a mount seat (`mount_seat`): they swing round with the gun on the post, seated inboard of it and facing out. A pilot alone can work the gun too: switched to the gunner's seat (Reload), they leave the helicopter flying itself into a hover where it was ([HELICOPTER.md](HELICOPTER.md), "Leaving the controls"), and switch back to fly on.

## Siren and beacons

`BUTTON_SIREN` (bit 18, N) is new. Whoever is at the wheel of a kind with a siren (`shared::vehicles::has_siren`: the police car, the police van, the ambulance and the police helicopter) switches its siren and beacons (`Vehicle.siren`, sent as `FLAG_SIREN`) on and off. One press switches it once, as `BUTTON_LAMP` does. It stays on while any player is aboard, so a pilot who moves to the door gun leaves the hovering helicopter's beacons going, and goes off once every player has got out, unless the vehicle is one of the emergency services' own: their calls still switch those (`Fleet`). So a player can now run the siren in a police car, a van or an ambulance too.

The client's `Beacons` presenter now lights any model that is a `Flasher` (`render/lightbar.ts`), not only a `CarModel`. The cars and the helicopter both find their `beacon_L` and `beacon_R` lenses with `LightBar`. The pilot's seat role is `policePilot`: it is flown as the air ambulance's `airPilot` is, its hint shows "N siren", and on a touch screen it gets a SIREN button.

## The model

`tools/vehicles/build_police_heli.py` builds `client/public/models/police_heli.glb`, about 1,750 triangles:

```sh
/Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_police_heli.py -- --preview <dir>
```

The cabin is a lofted shell (as the air ambulance's is) with an inner lining, glass in the cockpit's nose, chin windows and door windows. The right-hand cargo door is left open, and its panel is slid back along the side. The door gun is `turret` (the cradle, turned about Y) and `gun` (tipped about X). It is built pointing at the nose, and the client swings it out of the door. The previews show it swung out. `render/policeheli.ts` (`PoliceHeliModel`, a `RotorModel`) turns the gun, kicks it when it fires, and gives the searchlight, the barrel for the camera and the beacons. Its rounds are drawn as the technical's are (`Turrets.machineGun` in `entities/presenters/guns.ts`).

## Tests

- `crates/sim/src/vehicle/tests.rs`: it stands on its skids, spins up before it lifts off, hovers on its lever, climbs, flies at about 55 m/s, has a tail that rounds meet, and spins with its tail rotor gone.
- `crates/server/src/mechanics/gunnery/tests.rs`: `the_door_gun_swings_round_the_right_side_and_stops_short_of_the_nose_and_the_tail`, `the_door_gun_fires_jams_when_hot_shows_it_and_clears` and `the_door_gunner_sits_inboard_of_the_gun_and_swings_with_it`.
- `crates/server/src/mechanics/vehicles/tests.rs`: `the_police_helicopters_pilot_switches_its_siren_for_everyone_and_it_stays_on_until_everyone_has_left` and `a_car_without_a_siren_has_none_to_switch`.
- `client/src/__tests__/policeheli.spec.ts`: the model's hubs, seats, gun nodes and aim, beacons, searchlight and budget, and the seats' roles, the gun rig's arc, and the siren hint and button.
