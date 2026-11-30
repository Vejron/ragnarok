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

Holding aim narrows the view, but the gun is not brought up to the eye as it is behind the shoulder
(`Character.aiming` stays off): from the eye the raised gun and the hands filled the screen.

Lying down, the eye is over the head at the front of the body (`PRONE_EYE_AHEAD`), with the arms and
the gun in view ahead. This needed a fix that goes beyond first person. The crawl clips lie face down
from the feet at the model's origin, so the drawn body lay entirely ahead of the soldier's centre. The
server has the lying hurtbox centred there with the head at the front, and had the eye over the centre.
So the drawn head was outside the hurtbox, half the hurtbox was bare ground behind the feet, and shots
left from where the feet were drawn. Now the body is drawn `LIE_BACK` (0.8 m) further back, hips over the
centre. The eye is over the head, on the server (`eye_offset`, `Player::eye`) and the client
(`Game.eyeAt`), so shots, bricks, thrown arcs and the camera all start at the head.

The soldier is still drawn, but from the neck up it is folded away (`Character.eyesInside` scales the
neck bone to nothing). Looking down shows the arms, the body and what the hands hold. The neck
folds onto the top of the chest rather than the head shrinking to a point, which left spikes from the
collar into the view.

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
