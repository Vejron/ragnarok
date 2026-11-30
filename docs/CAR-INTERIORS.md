# Car interiors

What a car looks like from inside it: from the driver's seat in first person (B, [FIRST-PERSON.md](FIRST-PERSON.md)),
from a passenger's, or leaning in at a window. One interior serves every car built by
`tools/vehicles/build_car.py`, and none of it is drawn for a car further off.

## The lining: the backs of the body

A car's body is a skin one face thick whose fronts face out, and the renderer draws only the fronts
of faces. From the driver's head there was therefore no roof, no posts and no sides: only the dash,
the seats and the two front doors' inner skins, floating in the open.

The inside of a roof is the back of the roof. So the lining is not modelled at all: it is the body's
own geometry drawn a second time with a material that shows only the backs of faces
(`LINING` in `render/car.ts`, `side: 'back'`), in the grey of a roof lining.

- **It fits every car** as its body does. The posts stand where the posts are outside, the windows
  are where the windows are, and a new car kind has an interior without anyone building one.
- **It follows the wear.** `CarWear` gives a dented car its own copy of the geometry and cuts panels
  out of it. The lining points at whatever geometry the body has this frame, so a dent is a dent
  inside too and a missing bumper is a hole.
- **Only close up.** `CarModel.showInside(camera)` is called each frame by the `Wear` presenter. The
  lining is drawn while the camera is within the hull's half-length plus `INSIDE_RANGE` (1.5 m) of
  the car's middle, which is anyone in it and anyone at its windows, and not the chase camera 9 m
  behind. The lining meshes are not even made until the camera first comes that close, so a street
  of parked cars costs nothing: no geometry, no draws.
- **Glass is not lined.** From inside a window is a clear opening. The front doors already carry an
  inner skin with glass in it ([DOORS.md](DOORS.md)), so the side windows beside the front seats are tinted.
- **Rounds and blood do not mark it** (`notSurface`): they land on the body the lining is the back of.

## The kit: what the driver looks at

`cockpit()` in `build_car.py` builds the same things into every car that has a steering wheel (the
period cars, the Bronco, the EPA, the bus, the technical and the golf cart):

- **The steering wheel** is a part of its own, the node `steering`: a twelve-sided rim, two spokes
  and a hub, with its origin at the middle of the rim. It stands upright facing the driver, 0.45 m
  ahead of the head and 0.3 m below it, and never nearer the dash than 0.1 m. `CarModel.update`
  turns it about the car's length by the front wheels' angle times `STEERING_RATIO` (4), clockwise
  from the seat for a turn to the right.
- **A column** runs from the wheel into the dash.
- **A binnacle** with two white dials stands on the dash ahead of the driver. In the Bronco, whose
  dash is a wall close to the driver, the dials are set into its face instead.
- **A rear-view mirror** hangs under the head of the windscreen on the period cars.

The seats, the benches and the dash slab are as they were (`cabin`, `seats_for`).

## What it does not do

- The driver's hands stay on what they hold, not on the wheel.
- The bus's glass and the Bronco's windscreen are opaque (`glass` in `KINDS` gives them no
  opacity), so their drivers still cannot see out through them in first person.
- Sealed vehicles and aircraft are not touched.

## Tests

`car.spec.ts`, "the inside of a car": no lining is built for a car seen from the chase camera; from
the driver's head the lining is drawn, is the backs of the body's own geometry and is hidden again
from outside; it follows the body through a dent; and each kind's `steering` node is ahead of and
below the driver's head and turns the way the front wheels do.
