# First person

B switches the whole game between third person and first person, on foot and in every seat. Before,
first person existed only in a few places: down a scope, down a tank's sight with aim held, a drone's
feed, the submarine's periscope and the Titan's cockpit (which B already toggled). The switch is
remembered between games (`Controls.firstPerson` in `controls.ts`). On a touch screen, which has no B,
it is a checkbox in the pause screen's Controls panel. It is also in the Settings page's Controls card.

## What each view is

**On foot** the camera is at the eye (`EYE_HEIGHT` over the capsule, lower crouched or lying down), looking
along the look (`Game.aimCamera`, through `Scene.scopeFrom`). The rest works as before:
- aim held still narrows the view;
- a scope still zooms;
- the camera still follows a golf ball or a thrown disc.

A gun with sights (`SIGHTS` in `render/character.ts`) is held low and ready at the bottom of the view,
`FIRST_PERSON_READY` of the way up to the eye, rather than at the hip where it is out of sight. Holding
aim brings it the rest of the way up with the same aim overlay as behind the shoulder. As it comes up the
eye moves from the head to behind the sights (`Character.sightEye`, `Game.behindSights`). Each gun's
eye is a distance back from its muzzle along the look and a height over its bore, measured on the guns
in `build_character.py`:

| Gun | Back from the muzzle (m) | Over the bore (m) | Where |
|---|---|---|---|
| Ak 5 | 0.78 | 0.10 | Over the top of the red dot: in the model it is a solid tube that cannot be looked through. |
| Shotgun | 0.85 | 0.07 | Down the rib to the bead, high enough to clear the stock as it dips to the shoulder. |
| Revolver | 0.78 | 0.03 | At arm's length. |
| Psg 90, anti-tank rifle | 1.02, 1.25 | 0.08, 0.09 | Rarely used: aiming with them looks down the scope instead. |

The Carl Gustaf has no sight eye. Its shoulder pose does not hold the tube level, so a fixed offset from
its muzzle missed its sight. It is raised as before, and the eye stays in the head.

The server shoots from the head's eye along the look, and the eye behind the sights is some 10 cm above
it. Looking parallel to that ray, the shot would land 10 cm under the crosshair at every range. So the
view from the sights turns a little, onto what the eye's ray meets (or a point `SIGHT_CONVERGE`, 300 m,
out). The middle of the screen is then where the round goes, as for a mounted gun's reticle.

Lying down, the eye is over the head at the front of the body (`PRONE_EYE_AHEAD`), with the arms and
the gun in view ahead. This needed a fix that goes beyond first person. The crawl clips lie face down
from the feet at the model's origin, so the drawn body lay entirely ahead of the soldier's centre. The
server has the lying hurtbox centred there with the head at the front, and had the eye over the centre.
So the drawn head was outside the hurtbox, half the hurtbox was bare ground behind the feet, and shots
left from where the feet were drawn. Now the body is drawn `LIE_BACK` (0.875 m) further back, hips over the
centre. The eye is over the head, on the server (`eye_offset`, `Player::eye`) and the client
(`Game.eyeAt`), so shots, bricks, thrown arcs and the camera all start at the head.

On foot, only the forearms, the hands and what they hold are drawn (`ARMS_ONLY`). The clips pose the
body to be seen from behind, and an eye inside it saw it fold and clip: the chest twisting to the aim,
the shoulders and collar rising into the view, legs striding below. The whole body still casts its shadow,
and shows in the water's mirror image. The cut is at the elbow, so a look straight down finds sleeves
ending at the cuff rather than shoulders hanging in the air. The headlamp is not drawn either, but its
beam still shines from the head.

The hiding is done on the GPU, per bone (`SkinnedMesh.hiddenBones`). The bone table writes whether a bone
is hidden into the w of its matrix's first column, which is nought in an affine matrix
(`BoneTable.sync`). Blended by the vertex's weights it is how much of the vertex is hidden
(`skinHidden` in `common.wgsl.ts`). The vertex stage moves a vertex mostly on hidden bones to the eye
(`frame.cameraPos`). Every triangle it is part of then lies in a plane through the eye, is seen edge on
and covers nothing. Nothing is discarded, so the tiled GPU keeps its hidden-surface removal for the
character's pipelines. The shadow passes take the flag out of the matrix and draw it all, and so does the
mirror image's pass.

In a seat the soldier is drawn whole but for the head, which is folded away from the neck
(`Character.eyesInside` scales the neck bone to nothing): sitting still, the body barely moves, and the
legs and the arms on the wheel help place the eye in the cab.

**In a seat** each camera rig (`cameras.ts`) has a first-person view.

| Rig | First person |
|---|---|
| `drive` | From the seat's eye, fixed to the hull (`fromHull`). The look turns with the vehicle and eases back ahead when the mouse rests, and the view climbs, dips and rolls with it. |
| `pilot`, `aviator` | From the pilot's seat along the same easy view as behind, rolled with the airframe (`fpvFrom`). |
| `gun`, `tanker`, `pintle`, `walker` | From the gun's sight, `SIGHT_EYE_UP` over its pivot, at the normal field of view (`overSight`). With aim held on a seat with a sight, it zooms with the range readout, as it always did. |
| `passenger` | From the head, where the passenger's own shots leave. |
| `mortar` | From the crew's head behind it. Laying from above (aim held) is unchanged. |
| `titan` | The cockpit view in its head (VEHICLES-XIV.md), as B gave before. |
| `fpv`, `periscope` | Unchanged: they were already first person. |

The seat's eye (`seatEye`) is taken from the first of these that exists:
1. the occupant's head, when they show in the seat (`seatHead`);
2. the seat's own `eye` in `SeatView`, in the hull frame;
3. a point `HATCH_UP` over the top of the hull's box, `HATCH_AHEAD` of its half-length forward, as a
   head out of a hatch would be.

The tanks, the Pbv, the Strf, the AMV and the hen have sealed crews with no head point, so their
drivers fall back to the hatch. Some of these views clip through their own hulls. A sealed seat that
looks wrong is fixed with an `eye` row in its `kinds/<kind>.ts`.

A car seen from its own seats shows the inside of its body, a steering wheel that turns and its
instruments ([CAR-INTERIORS.md](CAR-INTERIORS.md)).

## The server's side

On foot, the server builds the crosshair's ray from the pivot behind the right shoulder
(`Player::pivot`, `ON_FOOT_SHOULDER` to the right). With the camera at the eye, that ray would put shots
0.6 m right of the crosshair up close. So the client holds `BUTTON_FIRST_PERSON` (bit 16 of `buttons`,
which protocol 108 widened to 32 bits) while it is in first person, and the server acts on it:

- **`combat::aim`** treats it as it does a scope: the shot leaves the eye (the head, in a seat) straight
  along the look. Unlike a scope, it is still scattered over the gun's cone.
- **`building::aim`** follows the ray from the eye, and the client's `Bricklayer` does the same from the
  frame's buttons, so the ghost cube and the predicted brick match.
- **`gunnery::wanted`** lays a reticle mount from `(0, SIGHT_EYE_UP)`, its sight's eye, as it does for a
  sight held. Any gunner in first person then hits what the middle of the screen is on.

On foot the client draws no blocked-shot mark in first person, since the eye's line is the crosshair's.

## Tests

- `combat::tests::in_first_person_a_shot_leaves_the_eye_along_the_look`
- `building::tests::in_first_person_a_brick_goes_where_the_eye_looks`
- `gunnery::tests::in_first_person_a_gunner_lays_the_gun_from_its_sights_eye`
- `combat::tests::lying_down_a_soldier_sees_and_shoots_from_the_head_at_the_front_of_their_body`
- `seats.spec.ts`: the driver's view turning with the car, a gun's sight eye, and a sealed hull's hatch.
- `character.spec.ts`, "Character seen from its own eyes": only the forearms, hands and gun shown on foot, the
  head alone hidden sitting, the gun held ready, and the eye behind the rifle's sights.
- `engine/test/bones.test.ts`: the bone table carries the hidden flag and leaves the matrix otherwise as it was.
