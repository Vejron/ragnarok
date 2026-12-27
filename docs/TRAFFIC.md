# Traffic, emergency services and buses

A world can have traffic: cars that drive its roads on errands of their own, keep their distance, slow for bends and give way at junctions, at two for every kilometre of lane they drive, a thousand or more on a big world. They are ordinary cars to look at, to shoot at, to be run over by and to take. Police cars and ambulances are cars of the traffic with somewhere to be ([Emergency services](#emergency-services)), and buses run the major roads on lines the importer finds ([Buses](#buses)).

Nobody can see a thousand cars at once, and that is what makes it possible. A vehicle as the game knows it is a rigid body on sprung wheels that the physics steps every tick, about 0.025 ms each when it moves, so a thousand of them would be more than a whole 16.7 ms tick. Spread over a world of 40 km², a thousand cars put a few dozen within sight of any one player. Only those need to be vehicles, and only the ones beside a player need their physics ([The three levels](#the-three-levels)).

## In play

- **Cars** are the period cars of 1980 to 1995 ([VEHICLE-KINDS.md](VEHICLE-KINDS.md)): Saabs, Volvos, Opels, Fords and Golfs twice as often as Broncos, Mantas, Transporter vans and EPA traktors. An EPA does 30 km/h and no more, whatever the road, so it is what the others queue behind and pass. They drive on the right, at up to 22 m/s on a big road and 10 m/s on a small one, and slower through bends and turns. Each has a pace of its own, from three quarters of its road's speed to 15 % over it.
- **At a junction** a car waits its turn. A junction belongs to one road into it at a time: the cars on that road follow each other across for up to 15 seconds, then the other roads get theirs. A car on a small road gives way to one arriving on a bigger road.
- **They stop for you.** A car brakes for someone on foot in its path and for a vehicle ahead of it, on the path it will drive and not just straight ahead of its nose. It waits for a person as long as they stand there.
- **They go round what is left in the road.** A vehicle standing in a car's lane (a wreck, a car you parked) is gone round, slowly, on the other side of the road once nobody is coming, or in the next lane where the road has one. Cars coming the other way wait 20 m off for one that is out.
- **They overtake.** A car that catches a slower one pulls out and passes where the road is straight, the line down its middle is not solid, and nobody is coming for as far as the pass takes. One that misjudges it drops back and pulls in behind again.
- **They keep off a broken bridge.** When a deck is blown through, its road is shut within a few seconds, and so is whatever road only led to it. Cars already heading for it drive to the end of their road and stand there; those on the broken span are left to the physics.
- **Someone drives them.** A car near enough to see into has its driver at the wheel.
- **They can be taken.** Press E beside one that stands or crawls (under 3 m/s) and its driver climbs out by their door, and runs; you get in once they are out ([VEHICLES.md](VEHICLES.md)). Out of the car they are the same person, in the same colour. With you at the wheel it is yours, and it is no longer traffic. A car that is driving is not boarded.
- **Aim a gun at one** (right mouse, down the sights) from within 30 m and keep it there for 0.4 seconds, and its driver does one of three things. A gun that is only in your hand is nothing to them, whichever way it points. Four in ten stop, get out with their hands up for two seconds and run, leaving you the car. Four in ten flee. Two in ten drive at you for up to 4 seconds if you are ahead of them and within 40 m, and then flee.
- **A driver who flees** goes flat out on the straights and faster than traffic through the bends for 20 seconds, waits at no junction, sits a metre off the car ahead, and passes whatever is slower wherever they are: across a solid line, into the face of whoever is coming, round a queue. One that is boxed in for 3 seconds gets out and runs.
- **Shoot the car** and half the drivers lose their heads: flat out, braking for nothing, the wheel thrown from side to side, until the car hits something or 12 seconds are up. Then they get out and run, if the crash left them a car to get out of. The other half do as their nerve has them. A driver who is hit themselves always panics.
- **A blast** within 150 m makes drivers hurry for 12 seconds: 1.4 times their pace, closer to the car ahead, and readier to pass. One within 40 m they take as meant for them: they flee, panic, or stop and run for it. A Titan's foot coming down does the same, heard from 120 m.
- **Gunfire** within 80 m makes them hurry for 8 seconds. A round that goes by within 4 m of the car makes a timid driver stand on the brake and get down for two to four seconds, and then drive off; the others drive off at once.
- **The driver can be shot at the wheel**, as a player in that seat can: over the side of a Bronco, through the glass of any other car. Wounded, they take it as a threat. Shot dead in a car that is going, they stay slumped at the wheel and it runs on, a little off straight, the foot still down half the time, until it stops against something or has run 8 seconds; then the body falls out beside the door.
- **Out of the car a driver is a civilian**: a soldier's body, as a bot's or a zombie's is, with a mind that runs (`civilians.rs`). They run from a Titan with a pilot aboard within 70 m, or else from the nearest soldier, by the way pathfinding finds round buildings, and are gone once no player is within 150 m. Shot, blasted or run over, they are hurt, thrown, knocked down, lose limbs and die exactly as a soldier does ([SOLDIER.md](SOLDIER.md)).
- **A badly damaged car leaves the road.** Under half its health, or with a wheel gone, it pulls onto the verge on its right, and its driver gets out and runs. A scratched one drives on.
- **The roads clear themselves.** A car that has stood 45 seconds with nobody watching starts afresh somewhere else; one that is watched is left by its driver after two minutes. Cars that are nobody's any more (given up, pulled over, taken by a player and left, driverless) are taken away, sooner when they block the road and sooner still when nobody is looking ([Healing](#healing)).
- **They can be wrecked.** A wreck burns where it lies and is taken away after 8 seconds, its driver with it.
- **The roads stay as busy.** For every car taken or wrecked, another starts somewhere nobody is looking. A car that drives out of the world by a road that leaves it comes back in by another.

## Turning it on

| Where | What |
|---|---|
| `worlds/<name>/scenario.json` | `"traffic": { "per_km": 2 }`, or **Traffic on the roads** under Streets in the editor's Scenario panel ([GAME-MODES.md](GAME-MODES.md#turning-a-mode-on)) |
| Server | `RAGNAROK_TRAFFIC=n` puts `n` cars on each kilometre of driven lane whatever the scenario says |
| `World::traffic` | How many cars the room wants for each kilometre of lane the traffic drives. `Traffic` does nothing while it is 0. At most `TRAFFIC_MAX` (4000) cars |

The number follows the network: a road that leads nowhere is not driven and counts for nothing, and when a bridge is shut the cars that its roads accounted for are taken away. Nothing in the world's files changes, and the client is sent vehicles and their drivers like any others.

## The three levels

`crates/server/src/mechanics/traffic.rs` keeps every car at one of three levels:

| Level | When | What it is |
|---|---|---|
| On rails, unseen | No player within 320 m | A row in a table: the way it is on, how far along, its speed, the way it takes next. Moved once in four ticks, by four ticks' worth |
| On rails, shown | A player within 320 m (out again at 350 m) | A vehicle like any other, whose body is put where its row says each tick (`Physics::set_car_rails`, `place_car`). The physics works out no wheels, springs or engine for it |
| Physical | A player within 45 m, or it is hurt, boarded, held up for 8 s, or its driver has been threatened | Its body is let go at the speed it had. `Traffic` steers and throttles it along its lane (`Autopilot`), and whatever hits it moves it |

- 320 m is past the 300 m a player is told of vehicles at (`INTEREST_RADIUS`), so a car is already driving when it comes into view, and 350 m is past the 340 m a player keeps one they were told of.
- At most `SHOWN_MAX` (384) cars are shown at once, within the 512 vehicles a world may have, and at most `PHYSICAL_MAX` (96) of them are physical. Past either, cars stay as they are.
- A physical car goes back on rails when no player is within 70 m, its driver is calm and it drives its lane as the rails would have it: within 0.8 m and 0.12 rad, upright and sound (half its health or more, and all its wheels). Otherwise it stays physical until it is out of sight.
- A physical car that leaves the road by 20 m, lands on its roof or sticks three times is abandoned where it is if a player is within 60 m, and else taken away.
- A physical car's body is wherever its driver has got it, which lags what the traffic asked of it. So it looks ahead along where its body is as well as along where it is steering to (`Car::lateral`).
- "A player" is a person: bots, zombies and bus drivers do not make traffic real.
- A car on rails rides at the height its springs would hold it (`Physics::car_ride_height`), so letting it go neither drops it nor makes it hop; a test in `crates/sim` holds that to 5 cm.
- A car on rails is not looked at for trees and fences to drive through: asking the physics that for every moving vehicle each tick was the biggest single cost traffic had.

## The road network

The world has its roads as centre lines cut at the tiles' edges, with nothing to say which meet. The server joins them into a graph once, the first tick traffic is wanted (`traffic/graph.rs`, a few tens of milliseconds on a big world):

- **A node** wherever a road ends or two roads share a point, to the metre, so the halves of a road cut at a tile's edge meet.
- **Levels.** Roads meet only where their surfaces are within 1.5 m of each other, and a point in the middle of a stretch a bridge carries is on a level of its own. So a road through an underpass does not meet the road on the bridge over it, even where one ends right under the other.
- **An edge** for each stretch between two nodes: its centre line with a point every 6 m at most, the height of the road's surface at each (the deck's on a bridge, found from below: see [Broken bridges](#broken-bridges)), its lanes each way and its speed.
- **A way** is an edge driven one way. Only the ways that lead somewhere are driven: one with a lane its way, that traffic can come into and get out of again by another road. A cul-de-sac goes, and whatever only led to it.
- **A portal** is the end of a road within 60 m of the world's edge. A car that arrives at one is gone, and comes in again at another.
- **A turn** from one way into the next is a curve from lane to lane over the last 7 m of one and the first 7 m of the other, taken at the speed its sharpness allows.

What the world's roads do not say, and what is made of it:

- **No speed limits.** A big road with two lanes a way is driven at 22 m/s, another big road at 16, a small road at 10 and a single lane at 7.
- **Which way a road runs** is `Road::one_way`: a road of a single lane is written the same whether it is one-way or not. A single lane that is not one-way is driven both ways, each car keeping to its side of it.
- **No lanes on a bridge.** A bridge's own road is taken as one lane each way, and the wrong way over a divided road's bridge is found to lead nowhere and dropped.

`network_around_a_place` prints the network round a point, for a junction that does not work:

```sh
WORLD=$PWD/worlds/umea/world.msgpack AT=-3378,-841 REACH=40 cargo test --release -p server -- --ignored --nocapture network_around
```

## Driving

One rule (`limit`) gives how fast a car may go, on rails or physical: the least of its road's speed, the speed the bends ahead allow, the speed that keeps 3 m and a second's travel behind the car in front, the speed that stops short of what it saw in its way, the speed of the turn ahead, and the speed that stops 9 m short of a junction that is not yet its road's. A car on rails moves by that; a physical car's throttle and brake aim for it, and it steers at a point on its lane 5 to 14 m ahead.

A shown car looks ahead every fourth tick (`sight`): along the path it will drive, every 2 m for as far as it needs to stop in (up to 90 m), for a vehicle that is not on rails or someone on foot. Cars on rails are not looked for, as the network already keeps them apart. A car that is unseen looks for nothing: there is nothing there but other rows.

A junction is not handed to another road while the last road's cars are still on it, for up to 6 seconds after their time is up, so cars do not cross through each other.

Three things keep the roads from filling with cars that wait for each other:

- A car that has waited 5 seconds at a junction for room on the road beyond goes anyway. Round a small block of short roads each car would else wait for the one ahead for good.
- A car does not turn straight back to the node it came from by a road beside its own.
- A car that has stood for a minute where nobody sees it starts afresh elsewhere.

## Out of the lane

A car has a place across the road as well as along it (`decide`): `shift`, metres left of its lane, moving towards `aside`, which is 0 or one lane's width (2.6 to 3.5 m). Out is the next lane its own way where its road has two, and else the other side of the road.

| | Passing a slower car | Going round a standing vehicle |
|---|---|---|
| When | The car ahead is 2.5 m/s slower than this one would drive (its pace, and no more than its kind goes), within 12 m and a metre more for every m/s, rolling, with 25 m clear ahead of it | A vehicle that is not traffic stands in its path within 25 m |
| Where | A straight stretch, no solid centre line, done 45 m or more short of the next junction | Anywhere the way round is clear and on the asphalt, done 12 m short of the next junction |
| Clear of oncoming | For the whole pass and what the fastest car could cover meanwhile, plus 40 m, counting a car that could come onto the road at the next junction | Nobody so near that they could not stop 20 m short of it: whoever comes waits |
| Speed | Its own pace | 4 m/s |
| Called off | Someone is coming who would be there before it is past and back in: it drops back behind the car and pulls in. Or the junction is near | Only before its nose is up to the thing: after that it goes on |

- "The next junction" is where a third road meets this one. A road is cut into stretches wherever anything touches it and at every tile's edge (about 50 m on average in town), and a car that is out stays out from one stretch of the same road onto the next (`road_ahead`); held to one stretch, a car in town would never have room to pull out at all.
- A car that is out passing does not brake for a car coming the other way: it has allowed for it. The one coming brakes only if they are about to meet all the same. Both wait for a car that is out going round a standing vehicle.
- The length of a pass is worked out from how the passing car gathers speed (`gaining`), for starting it and for calling it off alike, so one is not called off the moment it starts.
- A car that stands waiting in a queue is not gone round: only a vehicle that is not traffic counts as standing.
- A physical car stops 14 m short of a standing vehicle, for room to steer out. If it eases up to it and still has not cleared it, it backs up a second and tries again.
- Every car finds the car ahead of it by where the cars on its lane are, not by the order they came onto it, since passing changes that.

## Drivers

A driver (`traffic/drivers.rs`) is a light entity, as a rooster is: a kind (`KIND_CIVILIAN`), a place and health, with no body in the physics, no input and no profile. That is why there can be a few hundred of them.

- **One for each shown car within 150 m of a player** (gone again beyond 180 m). Nobody sees into a car from further.
- **At the wheel** the driver is sent as a rider of seat 0 of their car, and the client draws them as it draws any rider. The vehicle's own seats stay empty on the server, so the autopilot goes on driving, and a player who boards takes seat 0. `Traffic` sees a player there, gives the car up (`abandon`) and puts the driver out beside the door (`put_out`).
- **Threatened** (`threats`, every fourth tick): a player on foot aims a gun (`BUTTON_ALT`) whose line of fire meets the car's hull within 30 m with nothing between them, for 0.4 seconds; or the car has less health than when its driver last looked.
- **Nerve** is rolled from the traffic's own dice when a row starts afresh: `GivesUp`, `Flees` or `Rams`, and with it whether the driver is `rash`. **Mood** is what the driver is about now, and `limit`, `decide` and `drive` read it:

| Mood | What the car does |
|---|---|
| `GivingUp`, `Ducking` | Held to 0 m/s |
| `Hurrying` | 1.4 times its pace, half the headway, passes with half the clearances. Stays on rails |
| `Fleeing` | Top speed, 1 m behind the car ahead, no junction waited at, passes with no checks at all |
| `Ramming` | Steers at the player instead of along its lane, with nothing in its way counted |
| `Panicking` | Throttle flat; steers for a point 2 to 5 m to one side of its lane, thrown again every 0.4 to 1.2 s, with 1.8 times the lock; no rule about leaving the road applies |
| `Runaway` | The driver is dead: a fixed wheel and throttle until it stops |
| `PullingOver` | For the verge at 4 m/s ([Healing](#healing)) |
| `Responding`, `Parked`, `Yielding` | The emergency services' and the traffic a siren clears ([Emergency services](#emergency-services)) |

- **Hearing** (`hear`): `Traffic` reads the world's `Noise` events, which blasts and shots already make for bots and deer. A noise with no line and at least the reach of a Titan's footfall (`HEAR_STOMP`) is a blast; one with a line is a shot, and how near the car its round goes is the distance from the car to that line.
- **What counts as a hit on the car** is damage with someone behind it (`HurtBy`): a round, a blast, a player's car driven into it. A knock from another car of the traffic is only a knock.
- **Crashes are the game's own.** A panicking car is an ordinary physical car at full throttle: what it hits, what that costs it and whether it goes up are `vehicles::crash`'s business. A car on rails cannot be moved, so one that finds a vehicle within a metre ahead in its path is let off its rails first (`STRUCK_WITHIN`).
- **Getting out** (`put_out`, `TrafficCall::Afoot`): `Traffic` asks the room, which takes the light driver entity away and makes a `Player` under the same id beside the door (`Game::street`), so clients see the same person step out. They are on no team, with empty hands and a random outfit, and never come back once dead (no `Respawn`). What they took at the wheel (health, limbs lost) goes with them. One dead at the wheel lies there.
- **Hurt at the wheel**, a driver takes whoever did it (`HurtBy`) as the threat. Dead, `threats` gives the car up, and `put_out` lays the body beside the door, where it lies 10 seconds.
- **They can be hit wherever they are.** A driver has a soldier's hurtbox. On foot it stands on their feet. At the wheel `life::anchor` hangs it from seat 0's head point of their car and names the car, which is all `life::body` needs to make the short capsule of a rider of it; so the hull stops what it stops for a player there, and a round through an EPA's glass goes on to the driver. `run_down_creatures` leaves a seated driver out: they are in a car, not under one.

### Civilians

The civilian's mind (`Civilian`, `Civilians` in `crates/server/src/mechanics/civilians.rs`) writes the input a player would send each tick:

- **Hands up** (`Player::surrendered`, `STANCE_SURRENDER`) for 2 seconds if they gave the car up, facing whoever it was. Hurt, they drop them and run.
- **Running:** about four times a second they look for the nearest soldier on foot within 45 m (anyone not a civilian), and run from them. Each run is a 30 m leg away, slanted by up to 0.7 radians that is their own, so a crowd scatters. The way there is `navigation`'s, steered round what is close ahead and pushed apart from the others, as zombies walk (`bots::follow`, `steer`, `push`). A leg that would take them back towards the threat is dropped for a new one. Further than 70 m from the threat they walk.
- **Knocked down** (the soldier's `Character::down`), they lie there, and once the knockdown is over lie on (`stunned`, the mind keeping `down` up): half a second, up to 8 s more by how badly they are hurt (the health lost, and half as much again for each leg gone, all of it at most), and up to 3 s more by chance. Then they stand still for `GETUP_TICKS` (2 s, the length of the client's get-up clip) before running on, so getting up is not drawn sliding along the ground.
- **Gone** (`TrafficCall::Gone`, `Game::leave`) once no player is within 150 m, after 120 s on their feet, or 10 s after dying.
- **Nobody's enemy** (`civilians::is_noncombatant`, which bus drivers and the emergency services are too): bots do not spot them, they never come back as ghosts, they never drop in by parachute, and killing one counts as no kill. Clients draw them as `KIND_CIVILIAN`, and leave them out of the kill feed and the scoreboard.

## Healing

Left alone, the roads near a player silt up: a car given up at gunpoint stands in its lane, the cars behind go round it or queue, one of them is shoved off its line, and so on. Three rules undo that.

**Watched** means a player is within 150 m and the spot is within half a radian of where they look, or within 40 m of them whichever way they face (`watched`). No ray is cast: a car behind a house counts as watched, which only makes it stay longer.

**A badly damaged car pulls over** (`Mood::PullingOver`). A car that is not `sound` steers for the verge at 4 m/s, its side half a metre past the road's edge, stops there, and is given up. If it has not got there in 15 seconds it is given up where it is. A sound car goes back on rails.

**A car that stands too long gives up waiting** (`Car::stood`, counted for physical cars too):

| Car | Stood | What happens |
|---|---|---|
| Unseen | 60 s | Starts afresh elsewhere |
| Shown, not watched | 45 s | Starts afresh elsewhere, vehicle and driver gone |
| Shown, watched | 120 s | Its driver gets out and runs, and the car is nobody's |

A junction's turn is 15 seconds, so an ordinary wait reaches none of these.

**A car that is nobody's is taken away** (`Abandoned`). A player in it has it, for as long as they sit there. A player within 15 m of one that is in nobody's way stops its clock: it may be theirs.

| Where it stands | Not watched | Watched |
|---|---|---|
| In the traffic's way | 20 s | 90 s |
| Anywhere else | 45 s | 5 min |
| Wrecked | 8 s | 8 s |

- It is in the traffic's way for 10 seconds after a car of the traffic last found it standing in its path (`sight_along` says which vehicle that was), whether that car then went round it or not.
- At most `ABANDONED_MAX` (24) stand at once. Past that the ones empty longest go, watched or not.
- So a car can vanish while someone looks at it, after a minute and a half in the road. That is the price of a road that clears with a player standing by it.
- Vehicles that were never traffic (the world's own, a player's) are not touched: a road blocked with those stays blocked, and the cars that queue at it come and go by the standing rule.

## Broken bridges

When the network is made, the height of each bridge's roadway is recorded every 2 m along its road. One bridge is looked at every fourth tick (`inspect`), so a few hundred are all seen within a minute or so. Where the roadway is a metre below what it was, the road is shut (`Graph::shut`) and the driven ways are found again, which takes the roads that only led to the bridge with it.

The roadway is found from below: up from the ground to the deck's underside, then down onto its top from 3 m over that. Found from the sky, a stay cable, a pylon or a tree over the road would be found first.

## Emergency services

A world with roads can have emergency services. Kill a civilian and the body no longer just fades: it lies there until an ambulance has come and its medics have carried it off. If it was a player who did it, they are *wanted*, and the police come for them: to arrest them at first, and to shoot them once it has gone far enough. A few police cars are out on patrol all the while.

It is built not to run away with itself. There are sixteen police cars, eight police vans and two ambulances and never more, each with a crew of two but the vans, which carry four; casualties near each other are one call; the police hurt nobody but the one they are after; and every chase ends by the same rule, that a car whose suspect is wanted no more goes home.

### Turning them on

| Where | What |
|---|---|
| `scenario.json` | `"emergency": { "patrols": 2, "police": true, "ambulance": true }`, or **Police and ambulances** under Streets in the editor's Scenario panel (it needs traffic) |
| `RAGNAROK_EMERGENCY=n` | police and ambulances with `n` patrols, whatever the scenario says; `0` is neither |

It needs roads to drive (200 m of driven lane, as traffic does), and works with the traffic itself turned off. In a world with none, the dead lie their 10 seconds.

### Casualties and the ambulance

- **Casualties.** A civilian who is killed lies where they fell. One who is badly hurt (40% of their health left or less, or a leg gone) goes down and stays down, alive. Both wait for an ambulance for up to 90 seconds, and for as long as it takes once one is on its way to them (four minutes at the most). Nobody comes for a hurt civilian in that time, and they get up and run after all. As ever, they are gone once no player is within 150 m.
- **The ambulance** is called 4 seconds after the first casualty, for everyone who lies within 60 m of them in the next two minutes: one ambulance, however many there are. It comes fast with its siren on, parks on the verge by the place, and two medics get out. Each walks to a casualty, kneels by them for 2 seconds, and carries them back; then goes for the next, until nobody is left or it has taken four. They get in and it drives off as traffic, and is gone once nobody sees it.
- **Medics keep out of a fight.** While a shot or a blast has gone off within 40 m in the last 5 seconds, they stay in the ambulance, and those already out crouch where they are.
- **At most 12 casualties** lie waiting at once. Past that, the dead who have lain longest are gone.

### Wanted

A crime gives a player heat, shown as one to five stars at the top left of their screen, faint while no police see them (`Vitals::wanted`):

| Stars | Heat | Police cars | Police vans | They |
|---|---|---|---|---|
| 1 | 10 | 1 | | arrest |
| 2 | 30 | 2 | | arrest |
| 3 | 60 | 4 | | shoot to kill, with revolvers |
| 4 | 100 | 4 | 2 | shoot to kill, the vans' officers with rifles and Carl Gustafs |
| 5 | 150 | 4 | 4 | shoot to kill, the vans' officers with rifles and Carl Gustafs |

**What they carry** (`officer_loadout`). The two officers of a police car have a revolver each and nothing else, at any number of stars. A police van brings four, armed for a fight: each has an AK5 as well, and the two who get out on the right a Carl Gustaf too. An officer keeps what they got out with.

**Crimes:**

| What | Heat | Seen by |
|---|---|---|
| Hurting a civilian or a driver of the traffic (once per victim in 10 s) | 10 | anyone |
| Killing one, or wrecking a car of the traffic with its driver in it | 25 | anyone |
| Hurting a medic or an officer | 30 | anyone |
| Killing one | 50 | anyone |
| Damaging a police car or an ambulance (once in 3 s) | 15 | anyone |
| Wrecking one | 40 | anyone |
| Taking one | 30 | anyone |
| Taking a car of the traffic | 15 | police within 60 m with a clear view |
| Firing a gun (once in 5 s; alone it never passes two stars) | 10 | police in earshot |
| A round that passes within 4 m of the police (once in 3 s) | 20 | them |
| Moving faster than 3 m/s in their sight for 20 s (alone it never passes three stars) | 10 | them |

Only a player can be wanted. A bot that kills a civilian brings the ambulance and no police.

### The police

- **They come by road** to where the player was last seen, two cars a second until there are as many as the stars call for. The nearest patrol car goes if it can be there in 90 seconds and no fresh one could be there sooner. A fresh one starts near the player, out of their sight: 120 to 220 m off, and further by how far they go in 6 seconds (up to 150 m more), ahead of them within 0.7 rad of the way they go when they go faster than 5 m/s, on a road no more than 45 seconds' drive away (`fleet::start_near`). Out of sight means every person is 350 m off, or at least 100 m off with something between, or with it more than 1.2 rad off the way they look (`traffic::hidden`). Where there is no such place it starts 250 m or more away, out of everyone's sight, as an ambulance does. While they drive they are told every 2 seconds where the player is now, if any of them can see.
- **Those left behind are called off.** A police car more than 250 m from where it looks for its suspect, that has got no 10 m nearer there in 8 seconds and has nobody out of it, is gone at once where nobody sees it go, and else drives off (`FleetOrder::Recall`); another comes from ahead in its place. An officer more than 150 m from where the police last knew the suspect to be, where nobody sees them, is gone.
- **They leave the road for you.** A police car within 150 m of a player the police can see goes after them across fields (`fleet::chase`): within 80 m by the way the soldiers' grid finds round buildings, heading for the furthest corner of it within 30 m that it has room to drive straight to, and round whatever it feels ahead with a fan of rays as wide as the car (`mechanics/steering.rs`), slowing for what is ahead and for sharp turns. Water too deep to wade and steep banks count as in the way. One who drives is chased flat out and rammed, on the boost while it is more than 20 m behind and heading within 0.3 rad of them. One on foot, or in a vehicle that has all but stopped, it brakes hard (6 m/s²) to pull up 10 m short of, and its chase is over once it is within 8 m of that and slower than 6 m/s. A car that gets stuck on the way (three goes at backing out) stops where it is. Out of sight or further off, it goes back to following by road.
- **Pulling over.** A police car on its way that comes within 50 m of where it looks for the player pulls onto the verge where it is (`FleetOrder::Pull`): as far on as it takes to brake from its speed at 7 m/s², 12 m at the least. So cars that come together each stop where they are, rather than queue for the one spot on the road nearest the player. One counts as parked once it is within 6 m of its spot and slower than 3 m/s.
- **Officers get out** where the car has pulled up or got stuck, or parked on the road within 60 m of the player, as it rolls to a stop: the police look at their cars five times a second (`DISPATCH_EVERY`), and send more and call off those left behind once a second. The two of them run for the player, or for where they were last seen. They climb out by the front doors and leave them standing open ([VEHICLES.md](VEHICLES.md)): the two who get out are the two who drove there. A van's four get out together, the two in front by their doors and the two behind them straight onto the ground beside it (its sliding door does not work), and all four get back in when it is over.
- **A police car or an ambulance with its crew in it cannot be taken**: nobody drags an officer out. One they have left parked can be, and that is a crime.
- **An arrest** (one and two stars) takes an officer within 3 m with a clear view, and the player keeping still (under 1.5 m/s on foot, under 2 m/s in a vehicle, or knocked down) for 2 seconds. Moving off breaks it. Arrested, the player is out of their vehicle, has what a fresh life carries, is fined a fifth of their cash, and starts again where a life starts. It is not a death.
- **From three stars** the officers fight as soldiers do ([BOTS.md](BOTS.md)): each has a bot's mind (`Bot`, skill 0.5, courage 0.7 or more) that takes over. They close in bounds, kneel to fire, move between spots, take cover to reload or when hit, and with two on one suspect one goes round the side. They see, hear and turn to their suspect alone, never give in, and take no room among a scenario's bots (`MAX_BOTS`). An officer with a Carl Gustaf uses it on a suspect in a tank, never on anyone else nor on a car. The officers' own mind takes them back for the arrest, the search and the walk to the car.
- **A suspect in a tank** is not to be arrested, so at one and two stars too the officers' soldier minds take over. An officer with nothing that hurts a tank, which below four stars is all of them, keeps their distance and fires on it anyway: they back off to about 45 m, kneel there in the open where they can see it, and fire for 2 to 4 seconds at a time with 1 to 2 seconds between (`bots/evade.rs`, `OFFICER_*`). It does the tank no harm. The cars keep off as well: none leaves the road to drive up to a tank, they pull over where the road brings them within 50 m, or as near as it goes.
- **Getting away.** The police see a player within 80 m with nothing between them, officers and cars alike. One in a vehicle is seen when the vehicle is (`wanted::in_sight`). Unseen for 20, 30, 60, 90 or 120 seconds (by the stars), a player is wanted no more. From three stars, once the player has been out of sight 3 seconds, each car searches its own spot ahead of where they were going: as far on as they could have gone since at the speed they were last seen at (up to 150 m), and up to 60 m to one side or the other. The time only counts once they are 50 m from where they were last seen, or a police car has got there and not found them: standing at the scene waiting for the police is not getting away. Officers who lose sight of the player go to where they were last seen, give it 20 seconds, and walk back.
- **It ends** when the player dies, is arrested, gets away or leaves the game. The officers walk back to their car, get in, and it drives off; a police car joins the patrols if they are a car short, and is otherwise gone once nobody sees it. Standing down is not for good: officers on their way back who find their suspect wanted again (a round into one of them, or into their car) go after them from where they are, and a police car that has been let go and is still driving off within 150 m of a new crime is the one that answers it, stopping on the verge where it is (`FleetOrder::Hail`) with its crew out again.
- **Traffic makes way.** Cars up to 80 m ahead of a siren pull onto the verge and stop, and drive on 2 seconds after it has passed. A car with its siren on drives at one and a half times the road's speed, is given every junction, and passes what has not got out of its way.
- **The cars** are a white Volvo 240, a white Transporter van for the police and a yellow one for the ambulance, each with a light bar that flashes and a two-tone siren while it is on its way, and a mark on the minimap ([VEHICLE-KINDS.md](VEHICLE-KINDS.md)).
- **Patrols** are police cars driving as traffic does, with no siren. A scenario says how many (sixteen at the most, `fleet::CARS`). The vans do not patrol.

### What keeps it orderly

1. **A fixed fleet.** Sixteen police cars and two ambulances with two people in each, and eight police vans with four. A unit nobody is near is a row of the traffic's table on the road network and nothing more, so the number costs nothing until they are near a player. A unit that is wrecked, taken or stuck is lost, and its place is free for the next call; an ambulance that was on its way is replaced after 20 seconds.
2. **One incident, one ambulance.** A third place with casualties waits while both are out, and its dead are gone after their 90 seconds.
3. **An officer's rounds are for their suspect alone.** They take no health off anyone else, nor off a vehicle the suspect is not in (`emergency::misses`), so police fire makes no casualties and no bystander is ever dragged into it.
4. **A police car or an ambulance on its way knocks down whoever it hits and takes no health for it**, unless that is someone the police are after (`emergency::spares`).
5. **Each suspect has their own cars**, the most wanted served first, and a car keeps its suspect.
6. **The services are nobody's enemy and nobody's fright.** Bots do not shoot at them, civilians do not run from them, drivers are not frightened by their guns, and they do not hurt each other.
7. **One rule for going home**: a unit whose suspect has no heat leaves. Nothing else has to remember to call it off.

### How it is made

`Traffic` drives; `Emergency` commands. They share `World::fleet`: orders one way (`FleetOrder::Send`, `Redirect`, `Release`), and where each unit is the other (`Unit`).

- **The fleet** (`traffic/fleet.rs`) is `FLEET` (26) rows ahead of the traffic's in the same table (the police cars, then the vans, then the ambulances; `FleetOrder::Send` names the kind wanted, and `Unit::kind` says what each is), so a police car is on rails where nobody is near, a vehicle where someone is, and physical beside them, as any car of the traffic. A row has a `Duty`: `Dormant` (on no road), `Patrol`, `Responding`, `Chasing` (off its lane, driven straight at a player by `fleet::chase`), `OnScene` or `Leaving`. A unit off the road keeps looking up the road nearest it, and drives back onto that one when it is sent on or let go.
- **Finding the way** (`traffic/route.rs`). Traffic wanders; a unit is sent somewhere. `Graph::locate` finds the road nearest a place from a 64 m grid of the edges, preferring one on the level of the place to a bridge over it. `Graph::route` is Dijkstra over the ways, by time at each road's speed, so it never turns straight back and a place just behind is reached round the block; on a big world a route takes a fraction of a millisecond. The plan is a queue of ways the row takes at each junction in place of a random one; off its plan, or with a road ahead shut, it plans again, and with no way left it is lost.
- **Casualties** are state on the civilian (`Civilian::hurt`, `claimed`), not another entity.
- **Incidents and suspects** (`crates/server/src/mechanics/emergency.rs`) are looked at once a second. A unit is sent *for* something, its tag: an incident's number or a suspect's id, which is how the two sides know whose a unit is.
- **The crews** are at the wheel only as the traffic's drivers are, a light entity, two of them: the driver in seat 0 and their mate in seat 1. Parked, each climbs out by their door (`Emergency::put_out`), and once out is turned, under the same id, into a player with no connection (`Medic`, `Officer`) by the room, as civilians are (`EmergencyCall`), with minds of a few states each (`emergency/medics.rs`, `emergency/officers.rs`) that walk by the bots' pathfinding. Back at a free door they climb in and are its crew again under the same id (`EmergencyCall::Aboard`), and the car drives off with them. A car that nobody saw into as it came has nobody in it, and its crew appear at its doors.
- **Heat** is a `Wanted` component on the player (`emergency/wanted.rs`), judged from the `Damaged` events that already name the attacker, from the noises shots make, and from who sits at a wheel they should not.

### Not done

- Officers do not shoot from the car: a player who never slows down is only chased and rammed.
- The grid a chasing car finds its way by is the soldiers', which knows nothing of how wide a car is: it scrapes a corner now and then, and backs out of what it sticks on; after three goes its officers walk.
- The second of a crew is not seen in the car, only the one at the wheel.
- A casualty is gone from the ground when a medic has lifted them; nothing is seen carried.
- Road blocks, helicopters, and police on foot patrol.

## Buses

A world can have public transport. With `"buses": true` in its `area.json` the importer finds up to three bus lines along the world's major roads, and the server runs buses up and down them, halting at every stop. Anyone can ride. The bus itself is an ordinary vehicle ([VEHICLE-KINDS.md](VEHICLE-KINDS.md)).

### In play

- **A line** runs along major road (motorway down to secondary) from one end to the other. Buses drive it out and back, keeping to the right of the road's middle, at up to 13 m/s.
- **A stop** has one blue sign on a pole, on the verge. It is never on a bridge, and on a divided road it is on the outside, not between the carriageways. A bus halts at every stop for 8 seconds. The lines and their stops are drawn in red on the minimap.
- **Boarding** is E at the front door, as for any vehicle. The driver has seat 0, so you get the first free passenger seat. E again gets you off, wherever the bus is.
- **At the end of a line** everyone is set down. The bus waits out its halt and is then turned to face back along the line on the other side of the road. A twelve-metre bus cannot turn round on a ten-metre road, so this is a snap, not a manoeuvre.
- **The driver can be killed.** The driver is a civilian with empty hands and no team, who does not come back. A bus with no driver is anyone's: its driver's seat is free and it drives like any car (`Strayed`). After `BUS_RETURN` (60 s) a fresh bus with a new driver starts from an end of the line. The old bus is taken away once it has stood empty for a minute, and a wrecked one after 8 seconds.
- **How many.** Each line gets enough buses for a wait of about three minutes at a stop, never fewer than two, and a world never runs more than `BUS_MAX` (12).

A bus does not brake for people on the road: like every vehicle it runs them over. It does slow and stop for a vehicle or a wall ahead.

### Turning them on

| Where | What |
|---|---|
| `worlds/<name>/area.json` | `"buses": true` |
| Map editor | **Public transport (buses)** in the world panel. Generate the world again to apply. |
| `osm-import` | Reads the option, finds the lines once the tiles are built (`crates/osm-import/src/buslines.rs`) and puts them in the manifest. It prints each line's length and stops. |
| `Manifest::bus_lines` | The lines, whole, like the ski lifts: `BusLine { points, stops, signs }`, centimetres. Empty when the option is off. |
| Server | `WorldFile::bus_lines`, copied from the manifest. The `Buses` mechanic does nothing when it is empty. |
| Client | `WorldData.busLines`. `render/busstops.ts` draws the signs. |

After changing what OpenStreetMap elements the importer keeps, the local extract's index must be rebuilt once: `cargo run --release -p osm-import -- --fetch-osm sweden`.

### Finding the lines

The lines are found on the finished world, from the `ROAD_MAJOR` pieces in its tiles, so they work the same for a world built from OpenStreetMap or from an orienteering map.

1. **The network.** Road points within a metre of each other are one node, which joins the halves of a road cut at a tile's edge. Points nearer than 30 m to the world's edge are left out, so a line ends inside the world.
2. **The longest line.** In each separate piece of the network, the node furthest along the roads from any start is one end, and the node furthest from that is the other. The shortest way between them is the line.
3. **Divided roads.** Up one carriageway and back down the other is the same road twice. A line is cut wherever it comes back within 40 m of where it was more than 300 m earlier, and the longest piece is kept. Road within 40 m of a line counts as that line's road, so the next line does not run down the other carriageway.
4. **Hooks.** A line that starts in a roundabout or a junction may begin the wrong way for a few metres. A turn of more than a radian within 60 m of an end is cut off.
5. **More lines.** The same again over road no line has yet, up to `BUS_LINES` (3) lines. A line under a kilometre is dropped.
6. **Stops.** An OpenStreetMap bus stop (`highway=bus_stop`) within 25 m of a line is a stop on it. Stops closer together than 150 m are one stop. Both ends are stops, and any stretch longer than 600 m without one gets stops about 400 m apart.
7. **Where a stop can be.** Not within 10 m of a road a bridge's deck carries (so not on a bridge, and not under one), and only where its sign has somewhere to stand (`sign`): 0.6 m outside the road's edge, or up to 3 m further to get past a cycle path, at least 0.5 m clear of every road and path, on a side with no carriageway within 8 m beyond the edge. The right of the way out is tried first. A mapped stop that fails this is left out, a generated one is moved along the line in 10 m steps to the nearest place that passes, and a line is cut back at each end to a point that passes.

Where a town's major roads are the motorways round it, the lines run round the town rather than through it: the streets through the town are minor roads.

### Running them

`Buses` (`crates/server/src/mechanics/buses.rs`) ticks after `Bots` and `Zombies` and before `Vehicles`, so the input it writes drives the bus the same tick.

- **The driver** is a `Player` with no connection and a `BusDriver` component, as a zombie is a player with made-up input. It is not a `Bot`: it does not fight and takes no bot's place. A player joins and leaves through the room, so `Buses` asks for drivers in `World::bus_calls` and `Game::staff_buses` answers each tick.
- **Steering** is at a point 8 to 16 m ahead on the line (further the faster it goes), 1.75 m right of the road's middle (`BUS_LANE`), turning as the arc through that point asks.
- **Speed** is 13 m/s, less for a bend within 42 m (the turn of the line over each 6 m sets the bend's speed, never under 3 m/s, held until the tail is round it), for the next stop, and for what a ray from the nose finds ahead. It stops 4 m behind a vehicle; after 15 seconds held up it pushes on at a creep.
- **Stuck.** A bus that gets no nearer its stop for 6 seconds backs out for 2. After three of those, or when it is more than 25 m from its line, it is put back on the line where it was, but only when nobody but the driver is aboard.

### Roads the importer mends for vehicles

Driving real roads without a player's eyes finds places no vehicle can pass, so the importer mends them for every vehicle (`crates/osm-import/src/bridge.rs`, `assemble.rs`):

- **Cuttings.** Where a path goes under a road that OpenStreetMap does not map as a bridge, the terrain has a trench across the road. A drivable road over a dip narrower than 24 m and deeper than 1.5 m gets a deck over it, flush with the road and with no railings (`cuttings`, `Pylons::Flush`). The way under it stays open.
- **Short bridges.** A bridge under 12 m is left to the terrain, unless the ground under it dips more than a metre.
- **Bridges in several ways.** Bridge ways that meet end to end are built as one bridge (`joined_bridges`), so none comes down to the ground where one way ends.
- **Divided roads.** Two bridges side by side share one deck wide enough for both (`twin_decks`). Where decks still overlap, the railing between them is left out.
- **Banks.** OpenStreetMap often ends a bridge part of the way down the bank. A bridge whose road goes on rising past its end is lengthened along that road to the top of the rise, up to 40 m (`onto_the_banks`).
- **Ramps** come all the way down to the lip every deck has over the ground.
- **Piers** are left out where they would stand on a road or a track under the bridge.
- **Bridges over roads** clear a bus. The height model rarely has the embankments a road over another stands on, so a deck that ran between the ground at its ends would stand too low over the roads under it, and a deck is solid down to the ground. A deck, or its ramp, over a drivable road leaves `bridge::HEADROOM_ROAD` (4.7 m) clear under its slab, as an underpass is dug to. A slip road that joins a deck lifted this way climbs to it on a ramp of its own (`slips`).
- **A road's end at a bridge** dips down the bank and reads as a cutting. A deck over a cutting that a lengthened bridge covers is left out (`clear_of_bridges`).
- **The road on a deck** is not painted on the ground under it (`Road::carried`, [WORLD.md](WORLD.md)).

## What it costs

`full_room_tick_cost` takes `TRAFFIC=n`, and `ON_ROADS=1` to stand the 64 players beside roads all over the world; `traffic_on_a_real_world` and `buses_on_a_real_world` (ignored) run a real world's traffic or buses with nobody watching and print what a tick costs:

```sh
RAGNAROK_WORLD=$PWD/worlds/umea/world.msgpack TRAFFIC=2 SPREAD=1 ON_ROADS=1 cargo test --release -p server -- --ignored --nocapture full_room
WORLD=$PWD/worlds/umea/world.msgpack MINUTES=30 cargo test --release -p server -- --ignored --nocapture traffic_on_a_real_world
WORLD=$PWD/worlds/umea/world.msgpack MINUTES=20 cargo test --release -p server -- --ignored --nocapture buses_on_a_real_world
```

With 1200 cars and 64 players each beside a road of their own, traffic costs about 1.5 ms of a tick, most of it the physics: about half of `Vehicles` is the broad phase finding what each moved body is near in a world of a quarter of a million trees and buildings, and a quarter the wheels of the physical cars. Setting the far cars down as bodies that stand, moved only in the ticks a snapshot is taken after, measured no faster. A bus costs about 0.025 ms a tick.

The traffic's tests (`traffic/tests.rs`, `civilians/tests.rs`, `emergency/tests.rs`, `buses/tests.rs`) run on the traffic's fixed dice (`Rng::from_seed` in `Traffic::default`), as every server test runs on fixed ones. Under other dice some of them fail, mostly because they pick a car that then is an EPA or turns off; change the seed and expect to adjust a few.

## Not done

Passengers in the traffic's cars, lamps at night, parked cars and traffic lights.
