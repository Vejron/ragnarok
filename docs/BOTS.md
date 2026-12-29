# Bots

Bots are enemy soldiers run by the server. A bot walks a patrol route. When it sees someone who is not on its team, it goes after them and shoots. When it loses sight of them it goes to where they were last seen, looks round there, and then goes back to its route. A gunshot or a blast it hears, or a hit it takes, sends it to look where that came from, and someone running up behind it is heard too. It finds its way round buildings, walls and trees. Two bots can crew a tank, which drives along the roads and shells whoever its gunner sees (see [Tank crews](#tank-crews)).

Bots are placed per world as squads in its `scenario.json`, which brings them on, sets objectives and ends in a win or a loss ([GAME-MODES.md](GAME-MODES.md#scenarios)). Tanks are the only vehicles bots use. The police's officers fight with a bot's mind too ([TRAFFIC.md](TRAFFIC.md#emergency-services)), and zombies and civilians walk by the bots' pathfinding.

## Trying it

```sh
RAGNAROK_BOTS=6 cargo run -p server        # six bots on made-up loops near the player spawns
RAGNAROK_TANKS=2 cargo run -p server       # two tank crews, driving along the nearest roads
```

To see what they are thinking, add `RUST_LOG=info,server::mechanics::bots=debug`. It logs each time a bot spots someone.

## Placing bots

Bots are placed as members of a squad in the world's `worlds/<name>/scenario.json` ([GAME-MODES.md](GAME-MODES.md#scenarios)), which the map editor writes in its Scenario mode ([EDITOR.md](EDITOR.md#squads-of-bots-and-tanks)). A squad gives all its bots one team, skill and loadout ([Squads](GAME-MODES.md#squads)), and a trigger brings it on: a squad spawned when the scenario starts, with `respawn`, is there all the time. Each of its bots is written as:

```json
"bots": [
  { "lat": 63.8201, "lon": 20.2934 },
  { "lat": 63.8205, "lon": 20.2950,
    "route": [ { "lat": 63.8205, "lon": 20.2950 }, { "lat": 63.8209, "lon": 20.2950 }, { "lat": 63.8209, "lon": 20.2962 } ] }
]
```

| Field | Default | Meaning |
|---|---|---|
| `lat`, `lon` | required | Where the bot spawns, and respawns after dying if its squad respawns. |
| `route` | none | The waypoints it walks round, in order, looping. It finds its own way between them, so a route can go round buildings. With no route it makes up a short loop of open ground within 25 m of home. A route of only its own spot makes it stand guard there. |

The squad's `team` (`1` by default) is the bot's: bots on the same team ignore and cannot hurt each other, and bots on different teams fight each other. Its `skill` (`0.5`) is how good a shot the bot is, from `0` (a raw recruit) to `1` (a marksman); see [Fighting](#fighting).

A bot or waypoint outside the world's tiles stops the server at start, with a message saying which; the editor only lets them go on painted tiles. Restart the server after saving.

## Tank crews

A tank crew is two bots in one tank, `KIND_TANK`. The driver sits in seat 0 and the gunner in seat 1, and each writes the input a person in that seat would send, so `Vehicles` and `Gunnery` drive the real tank (`mechanics/bots/crew.rs`). A scenario squad brings them on with `tanks`, and `RAGNAROK_TANKS=n` adds `n` at the world's spawn points, from the last back.

- **The route.** A tank drives round its waypoints and round what stands on its way (`steering::feel`). It feels along the way it is to drive, round its bends, with rays across its whole width, out to 6 m and 1.5 m more for every m/s. With something on it, it takes the heading nearest its way that is clear, and slows to stop short of what is ahead. It feels every third tick and goes by that in between. Water deeper than 0.6 m and a bank rising more than 1.6 m in 4 m count as in the way. On a bridge the deck counts as the ground, and all of its wheels or tracks have to be on it. It runs over trees and through walls it can break, as anyone's does. With no route it drives along the nearest road (`crew::road_route`): from the road point nearest it, 300 m out each way and back, with a waypoint at least every 8 m. Roads that meet end to end are one network, and at a junction it keeps to whichever road runs straightest on.
- **Others of its side.** It keeps behind a vehicle that goes the same way, and waits for it. It goes round one that is empty, wrecked or cannot move, and round any other that has stood still for 8 s. When two meet they both keep right, and where their ways cross the one that would be there later lets the other by.
- **Driving.** It steers for the next waypoint in proportion to how far off it is heading, turns on the spot when that is more than 0.7 rad, and eases off the throttle in between. Coming up to a waypoint where the route turns sharply, it slows over the last 25 m: to 3 m/s for a right angle, and to almost nothing to turn right round at the end of a road. It goes on to the next waypoint within 5 m of one.
- **Stuck.** When it has not got 3 m nearer to where it is going in 5 s, or has no room ahead whichever way it turns, it turns about in several goes (`steering/manoeuvre.rs`): a few moves forwards and backwards, found among the walls and vehicles that stand there. If there are none, it backs straight out for 2 s, longer the second time. It backs only as far as it is clear behind it, and one that waits right behind it backs too, to make room. Waiting for a friend is not being stuck.
- **A way round** (`bots/detour.rs`). A wall too long to feel its way past, or a dead end, it gets round by a way of its own, looked for on the grid [for vehicles](#finding-the-way). That way keeps off the spot where it got stuck, for 30 s, and off the vehicles and wrecks that stand within 60 m. One with orders looks for how to get back onto its route 25, 50 or 100 m further on; one without looks for the way to its next waypoint, or to where it saw or heard someone. Only where there is none does it make for the waypoint after.
- **The gunner** looks from just above the turret 10 times a second, all round, out to 120 m, at people on foot and in vehicles other than its own. It leaves civilians, the police and medics, and anyone who has surrendered alone. It does not see through anything solid. It lays the gun where the shell will meet the target (`gunnery::lay`): the elevation that lands a shell (140 m/s, falling) on them, ahead of them by how far they move while it flies, less of that at low skill. To that it adds an error of up to 0.04 rad at skill 0 and 0.004 rad at skill 1, three times that on first sight and settling over a second. It takes 1.2 s to react at skill 0, down to 0.4 s at skill 1. It fires once the gun lies within 0.02 rad of where it wants it and the line from the muzzle is clear, as often as the gun reloads (3 s). It never fires at anyone nearer than 12 m, where the burst would reach its own tank.
- **What the driver does about it.** The gunner's state is the crew's. While the gunner sees someone, the driver halts. When the gunner loses them, or hears something, or the tank is hit, the driver drives to where that was, and halts 15 m short. The gunner swings the turret there, and after 20 s with no sight of anyone, or once there, it sweeps the turret round for 6 s. Then they go back to the route, from the waypoint nearest. The leash is the same 150 m from the route as on foot.
- **Alone.** With nobody at the wheel, and no driver on the way back to it, the gunner takes the wheel once it has nobody to fight. A driver alone in a vehicle whose gun it reaches from the wheel (a tank, a Strf 90, a PBV 302: a mount with a `stand_in` seat) looks out as the gunner would, stops when it sees someone, fires for up to 20 s and then drives on for at least 10 s.
- **Out.** A crew whose tank can neither move nor fire gets out at once, whoever is in sight, and fights on foot. One that can still fire stays in it.
- **On foot.** A crewman out of its tank, from respawning or being put out, walks back to it if it is within 60 m, can still move or fire, and its seat is free or its mate's is, and gets in once within reach. It does not do this while fighting someone it can see. Otherwise it fights on foot like any bot. A wreck kills its crew, as it kills anyone inside. A crew that respawns gets up beside where the tank was parked, and is back in when the tank is put back there, 10 s after it was wrecked.
- **A scenario's tanks** go when their crew have gone and no one is in them: at once, or for a wreck, once it has burnt out. So a cleared squad leaves no tank behind for anyone, and `remove` and starting again take its tanks with its bots.

## In a battle

In [the battle](GAME-MODES.md#the-battle) and at [the front](GAME-MODES.md#the-front) bots go where the `Director` sends them (`Bot::march`), and that comes before anything they hear: they fight whom they see, and go on their way once they have not seen them for 3 s. At an enemy close by whom they only hear they [stop and look](#hearing).

- **In a squad** (`Bot::squad`). The [squads](GAME-MODES.md#how-the-armies-fight) of a battle move and fight as one:
  - *Together on the way.* Whoever is more than 7 m ahead of another of them walks slowly until that one has caught up.
  - *Into the same fight.* When one of them has an enemy in sight, those within 40 m turn to that enemy too. A tank they leave to whoever has something against it.
  - *By halves.* One half runs while the other is down and fires, and they change over every 3.5 s, in place of the bounds a bot on its own takes. Those on their way round the side cover the others in the same turns.
  - *In place* they kneel side by side and sweep their eyes over the way the enemy comes from.
- **Held up.** One under orders who has not come any nearer in 3 s looks for [another way](#finding-the-way), and with none to be found runs a few steps to one side and goes on. One whose post somebody has parked on takes the ground beside the vehicle for its post (`Bot::moves_over`).
- **Who takes whose seat.** When the gunner falls one of the troops who ride along takes the gun, and when the driver does the gunner takes the wheel once nobody is in sight. A seat is left free for a crewman within 40 m of the vehicle, who is on the way back to it. What a crew left alone does, and when it gets out, is as for a [tank crew](#tank-crews).
- **Crews.** Any vehicle with a gun on a turret or a mount has the same crew (`crew::Gun` takes its seat, reach and round from the vehicle's `MountDef`). Slow guns, the tanks', leave aircraft alone, and the cannons of the Strf 90 and the PBV and the RG-32's machine gun fire at them: the machine gun at any and the cannons at planes as far off as they see, the cannons at a helicopter from 100 m. A gun with two kinds of round is loaded with armour-piercing for armour and high explosive for everything else.
- **Whom a gunner takes.** Vehicles from 250 m, before anyone on foot who is not within 30 m. Someone on foot is seen from 120 m, and from less crouched, lying down or standing still, though a gunner keeps someone it is firing at a little further than that. No more than two gunners fire at the same person. A person's vehicle is noticed late, and has no more than two at it either ([People in it](GAME-MODES.md#people-in-it)).
- **How it fires.** A tank fires a shell every 6 to 8 s at someone on foot, every 5 to 7 s at a vehicle with a person in it and every 3 to 4 s at any other. The other guns fire short bursts with a pause between, shorter bursts and longer pauses for someone on foot or a person's vehicle. The first rounds at those go wide, the next close in, and a gunner that loses them starts over when it finds them again. So a dash between two pieces of cover mostly comes off, and staying in the open does not. The numbers are at the top of `bots/crew.rs`.
- **Smoke** (`bots/screen.rs`). The gunner of a vehicle with smoke dischargers, a tank, turns the turret towards the enemy and throws a salvo when one hit has cost it a fifth of its health, and when what is left of its platoon falls back. It does not when smoke already hides it. Smoke stops a bot's sight as it does yours ([EFFECTS.md](EFFECTS.md#smoke-screens)).
- **Whom nobody aims at.** An army's [ambulance](GAME-MODES.md#the-ambulance), everyone in it and its crew on foot (`bots::left_alone`). Its crew never look for a fight themselves.
- **Mortars** (`bots/lob.rs`). An AMV's gunner sees nobody itself. It fires at an enemy on the ground whom any other bot of its side has in sight, 60 to 295 m off: vehicles first, then people standing together, and nothing that goes faster than 7 m/s. It holds its fire while anyone of its side is within 18 m of the mark. It fires a pair of bombs and waits 9 to 13 s; the first pair comes down up to 12 m wide and the next ones closer, so whoever keeps moving gets away. It fires only standing still. One told to shell a place, as the staff of a front does (`Bot::fires_on`), fires a pair here and a pair there all over it when nobody is in sight.
- **Drone operators** (`bots/operator.rs`). With no enemy in sight, one that has a drone picks someone any other bot of its side has in sight, 40 to 375 m off: people on foot first, the more of them together the better, then open vehicles, and on one launch in six a PBV 302 before anyone. It leaves other shut vehicles, aircraft, anything faster than 14 m/s and whoever has one of its own side within 10 m alone, and each mark gets one drone at a time. The drone crosses 35 m over the ground, climbs over what is in its way and dives once the line down is clear, at where the mark was at the last look, ahead of them by less than they move at low skill and up to 2.4 m wide; for the last 12 m it no longer turns after them. When its mark dies, is gone from sight for 3 s or gets one of the operator's side beside them, it takes another within reach of its battery, and with none after 8 s it is recalled. One set down to harry a place (`Bot::fires_on`) knows of everyone in it.
- **Driving** (`bots/march.rs`). Down a route once, to its end, at 13 m/s at the most and 20 m behind the vehicle ahead, so that a column stays together, and at three quarters of that while the gunner has someone in sight. A driver halts to fire only when its platoon's turn to stand has come (`Drill`). Otherwise it drives as a tank crew does: it keeps to the road, waits behind its friends and turns about when it is stuck. Wheeled vehicles steer for a point ahead, tracked ones turn on the spot, and the Bv 206, which bends to turn, is driven as a wheeled one.
- **Across country.** Off the road a vehicle has a way of its own, found on a second grid (`World::tracks`, see [Finding the way](#finding-the-way)): round houses, walls, rocks, deep water and steep banks, and for the light ones round trees. Ditches are gone round where that is not far, since a wheeled vehicle that creeps into one 1 m deep does not get out. For the same reason one keeps out of them when it turns off its way.
- **Pilots** (`bots/pilot.rs`). A plane flies itself towards where its pilot looks, as it does for a person. The pilot circles the ground being fought over, each at a height of its own, and comes down with the cannon on someone on foot or in an open vehicle, breaking off 110 m out. While it has a bomb it goes for tanks and other shut vehicles first, turning in on them from its circle: it flies over at 50 m and lets one bomb go as it would fall on them, and strafes for at least 30 s before the next. Then it climbs away to come round again. It gives way to aircraft it is about to meet, pulls up from ground and buildings ahead, and stays well inside the world's edge. With no bombs left it only strafes until the next one is there. It never lands, unless it is based at [an airfield](#pilots-of-an-airfield).
- **Helicopter pilots** (`bots/rotor.rs`). A helicopter does not fly itself for its pilot, so the bot works the stick, the lever and the pedals as a person does, towards the way and the height it wants. The `Director` gives it a `Course`: to stay, to land at a spot, or to circle over a place. It goes straight up off the ground first, crosses at 45 m and 32 m/s, comes down along a glide and sinks the last of it at 3 m/s at the most, since faster would put it in its own downwash. It keeps 14 m over every roof under and ahead of it, and climbs or sinks out of the way of other aircraft.
- **Door gunners** take only whom the gun can be brought round to. From the air they see people on foot twice as far off, and take them and open vehicles before the shut ones their gun does nothing to. At people on foot they fire bursts of 10–16 rounds with 1.5–2.5 s between, long enough to walk the rounds onto them.

### Pilots of an airfield

At [the front](GAME-MODES.md#the-airfield) a pilot sits in their aircraft on its stand until the staff gives them a `Task`: to cover a place, circling over it and going down on whoever fights there as any pilot does, or to bomb it. Then they fly a whole `Mission` (`bots/airfield.rs`), stage by stage:

- **Out.** Along the taxiway to the end of the strips and onto the one to take off from, once that is free, and up. They leave only with an aircraft that is nearly whole.
- **A raid** goes in level, 75 m up, over whichever of the enemy within 110 m of the place has the most of them close by, a vehicle counting for four on foot, and lays a stick of four bombs across them. It spares whoever has one of its own side within 22 m. Then it goes on for 430 m and comes round for the next.
- **An air drop** ([The air drop](GAME-MODES.md#the-air-drop)) goes in level and slowly along a line of its own (`Run`), clear of the hills on the way, with some 600 m to settle on it, and is let go only from a transport that is on that line. One that has missed it goes round again.
- **Home** when the bombs are gone, after 270 s, with less than 0.45 of its health left, or with a wing, an engine or its tank hurt.
- **Down.** Round to the start of the other strip, in along a slope of 8 %, and down on it, with the throttle shut for the last 5 m. One that comes in off its line or its height, or finds somebody on the strip, goes round again, and with someone else on the way in it waits its turn over the countryside.
- **In.** Off the strip by the next link, across the first strip once that is free, and round behind the stands into its own from the back.

They keep clear of each other by the layout, which has them go round one way. One that is stuck on its way over the ground for 4 minutes is given up, and stands on its stand again as if it had been lost.

### Resting

A soldier told to stay where they are does nothing at all once they stand there and all is quiet (`bots/rest.rs`, `Bot::rest`): they neither think nor take a step, so those who guard places nobody is near cost next to nothing. It is quiet with no enemy within 450 m, no person within 250 m, to whom they would look like statues, and nothing driving past within 60 m at more than 6 m/s. A hit, a noise or a vehicle that runs into them wakes them at once and keeps them awake for 10 s. One who rests at the wheel has the handbrake on. Those who man a front's checkpoints rest, and so do the guards and the crews that wait at its airfields.

## On the HUD

Every player's `profiles` entry says which team they are on and whether they are a bot ([NETWORKING.md](NETWORKING.md)).

- **Scoreboard** (Tab). When there is more than one side, the board is split into them, each with its kills and deaths between them: yours first, then the rest by kills (`sides` in `client/src/scoreboard.ts`). People are one side, "People", although they are all against all. Each bot team is "Team N". Bots are tagged BOT, here and in the kill feed.
- **Minimap.** It marks gunfire for 4 s where it came from, as a fading diamond: red for a bot, the shooter's outfit colour for a person, the colour of the shooter's side in a [battle](GAME-MODES.md#on-screen), and orange for a rocket, shell or grenade, whose shooter is not sent. It leaves out your own shots and your side's, and a shell or rocket that started within 10 m of you. Gunfire is shown only when the server sent it, so only within the range snapshots cover. Allies (players on your team, other than 0) are shown as dots while in view, in their side's colour in a battle and teal otherwise. Outside a battle people are on no team, so only a bot would see any. The full map (M) shows the same marks. The marks are kept by `Blips` (`client/src/blips.ts`).

## What a bot does

| Mode | What it does | Ends when |
|---|---|---|
| **Patrol** | Walks to its next waypoint and then the one after, looping. It sees in a 120° cone in front, out to 60 m. | It sees an enemy, hears something or is hit, and switches to Pursue. |
| **Pursue** | While it sees the target it fights them (see [Fighting](#fighting)). Out of sight, it runs to where they were last seen, or to where it heard something (see [Hearing](#hearing)). While alert it sees all round. | It reaches the last-seen spot and finds no one there, or gets stuck (Search). It goes 150 m from its route (Patrol). |
| **Search** | Stands where it lost them and turns slowly, for 6 s. | It sees someone, hears something or is hit (Pursue), or time runs out and it goes back to the nearest waypoint (Patrol). |

- **Sight.** A bot looks 10 times a second, each bot on its own beat. It sees a living person on foot (or a drone pilot's kneeling body) when nothing solid stands between its eye and their chest, or the head of someone kneeling behind what hides that: terrain, buildings, trees and vehicles all block sight, and a field of wheat hides whoever is low in it (see [Awareness](#awareness)). It picks the nearest enemy it can see, on foot or in a vehicle (see [Vehicles](#vehicles)).
- **Moving.** It turns at up to 6 rad/s and only walks once it is facing roughly where it is going. It walks on patrol and runs when pursuing. It walks the way it finds (see [Finding the way](#finding-the-way)), one corner at a time. If something the grid does not know about, such as a vehicle, is within 1.2 m ahead, it tries headings up to ±1.8 rad off. When it has not got 0.5 m closer to the next corner in 3 s, or has walked for 6 s without getting that far from one spot, it gives up the goal: on patrol it moves on to the next waypoint, and in a pursuit it starts searching.
- **Unarmed.** A bot with no gun runs at the target, stops 3 m away and faces them.
- **Dying.** A bot dies, is scored and respawns like anyone else (after 3 s, at its home). It comes back on patrol, with whatever it was doing forgotten.
- **Teams.** `Player::team` is `TEAM_NONE` (0) for people, who still all fight each other, so people and bots are always enemies. Friendly fire is off for any non-zero team. That covers bullets, blasts and roadkill, since they all go through `life::damage_entity`.

## Fighting

A bot fights while it can see its target. It starts with the standard loadout, with hand grenades in place of the drone (`rifle_hotbar`). One bot in `ANTI_TANK_ONE_IN` (by its id) carries a Carl Gustaf in place of the flare; in [the battle](GAME-MODES.md#the-battle) it is one rifleman of each squad instead, and about one rifleman in four has a K98 in place of the AK5 (`k98_hotbar`). It uses the guns, the Carl Gustaf and the grenades.

- **Gun.** It takes the shotgun under 10 m and keeps it until 15 m, and otherwise the AK5. With neither, it takes the K98, then the revolver, then the sniper, then any gun but the anti-tank ones. With no one in sight it holds the gun it would use at 30 m. Against a vehicle see [Vehicles](#vehicles).
- **Distance.** It closes in until it is near enough for that gun: 5 m with the shotgun, 15 m with the AK5, 25 m with the K98, 12 m with the revolver, 35 m with the sniper, 60 m with the Carl Gustaf or the AT rifle; 1.4 times that with no aggression, half with full. Further off than that and than 8 m, it closes **in bounds**: it runs 3 to 5 s by the way it finds, not firing, then gets down on one knee and fires for 2 to 3 s, and runs again. Within 8 m it walks at them firing. A bound starts with it down and firing.
- **Standing off.** At its distance it settles and aims down the sights (`BUTTON_ALT`: a quarter of the spread). A bot's shot is scattered over its gun's cone (`effective_spread`); a player's goes true. Every 5 to 9 s it **moves to another spot**: 8 m round the target, keeping its distance, on whichever side is open and less in front of them, giving the move up after 4 s. A bot of skill 0.3 or more sidesteps while it stands, at a little under half a walk: a step one way for 0.6 to 1.6 s, as long standing still, then a step the other way; kneeling or flat, it keeps still. Anywhere else it moves it turns to face where it goes, so it does not crab about.
- **Reacting.** From the moment it catches sight of someone, it holds its fire for 0.7 s at skill 0, down to 0.2 s at skill 1. It waits again each time it loses sight of them and sees them again.
- **Aiming.** It aims at the chest, as low as a crouch or a knee has it (or at the head, where that is all it sees), where it thinks the target is by now. It knows only what it saw at its last look, so it extrapolates their speed from the last two looks. It aims ahead by the distance they run while the round flies, at 280 m/s, and above by how far the round drops on the way. A skill-0 bot leads by only 30 per cent of that. A shotgun needs no lead. To all of that it adds an aim error, drawn afresh at every look: up to 0.1 rad at skill 0 and 0.008 rad at skill 1, three times that on first sight, settling over about a second of watching. Its first rounds also go 2 m wide to one side and walk in over 1.5 s at skill 0, down to 0.6 s at skill 1, so the misses warn you. The error grows up to four times over as its nerve goes, by a quarter while it moves, and by 4 per cent per m/s the target moves, up to 10 m/s.
- **Firing.** It fires only once it faces within 0.05 rad of where it means to shoot. It fires the AK5 in bursts of 3 to 6 rounds, then pauses 0.6 s at skill 0, down to 0.25 s at skill 1. It presses again for every round of the other guns, as fast as each gun allows.
- **Reloading.** It reloads when the gun in hand is empty. With no one in sight, it also tops up any gun that is not full.
- **Where the shot goes.** A bot's shot leaves its eye along its look direction (`combat::fire_gun`). Kneeling, it looks out from as high as it stands but aims and fires from its knee. A person's shot goes towards what the over-the-shoulder camera's crosshair is on, and a bot has no camera.

Against someone running across its front at 4 m/s, 25 m away, over 10 s, a bot typically takes about 24 health at skill 0, 120 at skill 0.5 and 430 at skill 1. Results vary widely below skill 1.

### Attack tokens

However many bots are after someone, only a few at a time try to kill them (`bots/tokens.rs`). Each target has 2 tokens at skill 0, up to 4 at skill 1, but never more than one fewer than the bots after it, and roles are handed out twice a second. A bot on its own attacks.

| Role | Who | What it does |
|---|---|---|
| Attacker | Holds a token, or is within 8 m of the target | Fights as described above |
| Flanker | Up to 2 on a target, with no token | Runs for a point 8 to 12 m from the target, about 100° round from where it was, the first on the side further out of the target's view. It has 8 s, and does not fire on the way unless it comes within 8 m |
| Suppressor | Sees the target, no token | Stays put and fires 3 m wide |
| Holder | Does not see the target, no token | Waits crouched 20 m from where the target was last seen |

Two or more on one target always leave one without a token, to flank or keep heads down: a pair is an attacker and a flanker. A token lasts 4 s, then its holder competes again. It goes back at once if the bot dies, breaks for cover, or reloads. The next goes to a flanker that got there, then to whoever sees the target, nearest first. Bots in a fight share where the target was last seen. Once no one has seen the target for 5 s they all go looking, as lone bots do.

### Grenades

A bot with hand grenades throws them at people on foot 10 to 27 m off (`bots/grenade.rs`), whatever its role.

- **At whom.** Someone who went behind something up to 3 s ago, who has kept to within 3.5 m for 1.2 s, who has another enemy within 6.5 m, or whom others of its squad see and it does not. Never at anyone in a vehicle.
- **How.** It stops and takes the grenade out for half a second. Then it works out the throw by going through the flight tick by tick as the server will, bounces and all: the flat way first, and over what is in between if that does not do. It throws only if the grenade will burst within 3 m of its mark, 8 m from anyone of its side and 7 m from itself. If the target is out of its sight, it keeps down until it has burst and fires on whoever comes out.
- **How often.** It waits 8 to 15 s between two, or 2 s if it found no way to throw one. There is one at a time for each target, and no more than half the grenades there may be in the air are bots', so there is always room for a person's.
- **At a person** in a battle there are 15 s between two, and the first in 45 s goes 7 m wide.
- **Running from one.** Whoever sees a grenade come down within 7 m, anyone's, runs from it after 0.45 s at skill 1 and 1 s at skill 0. With less than half a second left it drops flat instead. One that lands behind it, more than 3 m off, it does not see.

### Awareness

A bot does not see someone the moment a ray reaches them (`bots/senses.rs`). In view, an awareness meter fills in 0.2 s for someone in plain sight, and takes longer in proportion to:

| | Share |
|---|---|
| Distance | full to 15 m, falling to 0.15 at 60 m |
| Stance | crouched 0.6, lying 0.3 |
| Moving | still 0.7, walking 1, running 1.3 |
| Light | down to 0.35 at night, 1.2 with a lamp lit, day or night |
| Wheat | standing in it 0.5; crouched and moving 0.15; crouched and still, or lying, not seen at all |

Wheat (`Tile::crops`, [GROUND-COVER.md](GROUND-COVER.md)) only counts when it also stands 2 m from the person toward the bot, so at a field's near edge they are in plain view, and never in a winter world, whose fields are stubble. Someone it hides altogether is gone to a bot that was watching them too, as if behind a wall: it goes to where it last saw them. A tank's gunner is fooled the same way.

Within 3 m it is instant, wheat or not, and a bot already alert fills it three times as fast. At 0.4 a patrolling bot stops and stares at the spot. The meter fades at 0.25 a second with no one in view. Night is the server's clock (`senses::darkness`, which zombies rise by too); the server cannot see a client's `?time=` pin.

### Nerve and temper

Each bot rolls a temper when it is added: `courage`, `aggression` and `patience`, each 0 to 1. Courage rolls below 0.9, except one bot in 16, which gets 1 and never breaks. A squad's `temper` replaces the roll.

Nerve runs from 1 (calm) to 0 (`bots/nerve.rs`). It comes back at 0.06 a second, 0.16 in cover. Each of these takes away the amount shown, less up to 70 per cent with courage:

| What happens | Nerve lost |
|---|---|
| A hit | 0.25, plus 0.01 per point of damage |
| A blast within 15 m | 0.15 |
| An enemy round passing within 2.5 m, even through a wall | 0.12 |
| A soldier on its side killed within 20 m | 0.3 |

Below `0.55 × (1 − courage)` it has broken: it stops advancing, goes prone and looks for cover. With courage under 0.35 and no cover to be found it **runs**: away from the threat in 30 m legs for 6 to 10 s, then turns to search for them. Under 0.08 it freezes and holds its fire. Enough suppressing fire pins a bot without hitting it.

While it fights at its distance it picks a stance every 1.5 to 4 s. Past 5 m it kneels six times in ten, up to always with full patience, unless a wall would stop its rounds from down there, and past 25 m with a sniper it may lie down, more often the more patient it is.

**Cover** (`bots/cover.rs`). A broken bot looks for cover, as does any with an empty gun, and one hit by someone it cannot see. It tries 8 points 3 to 12 m away, straight away from the threat first, for one the threat cannot see with the bot crouched, so a low wall will do, and which is under 18 m away by the path it would take. It runs there, crouches, reloads and calms down. It comes out once steady, or after 3 s with no patience, up to 10 s with full, heading 3 to 6 m to the side of where it last saw the target. Seen at its spot, it comes out at once. With no point to be found, it stays where it is, prone.

### Wounded and giving in

A hurt bot in cover, unseen, bandages itself if it has a bandage (`bots/wounded.rs`). It does not [mend by itself](SOLDIER.md#bandages-and-mending) as a player does. In a battle the badly hurt go to their side's [ambulance](GAME-MODES.md#the-ambulance). A bot that has frozen with no cover to be found, within 25 m of its target, may give in. With courage under 0.35 and no friend within 15 m it surrenders for 20 s: hands up (`STANCE_SURRENDER`), not firing, ignored by other bots, then back to its route. With patience of 0.6 or more it plays dead for 15 s instead, lying still, and goes for anyone within 6 m, aim all ready.

### Passing out

A bot on foot may pass out from a hit (`mechanics/faint.rs`), the police's officers too. It drops where it stands, a ragdoll, and lies there knowing nothing.

- **When.** Any hit that leaves it with less than 50 of its 150 health can do it. The chance rises evenly from nothing at 50 to one in two with next to nothing left, and is half as large again after a hit in the head, the neck, a lung or the liver.
- **Left alone.** No bot aims at it (`bots::left_alone`), it holds no ground, and a person can still finish it off.
- **How it ends.** About two in three bleed to death, 20 to 40 s later, and the kill goes to whoever knocked them out, with that weapon. The rest come round after 10 to 20 s with the health they had, shaken (nerve 0.5 at the most), get up and go on.
- **An ambulance** beside it stops the bleeding, and it comes round once it is over 50 health.
- One that ends up in water or in an ape's hands comes round at once.

People, civilians, zombies and whoever is in a vehicle never pass out.

### On patrol

At a waypoint it stops half the time, for 1 to 4 s, to look about. One time in five it cuts out the next waypoint, and it walks on at a new pace. Surprised on patrol, it can take up to 0.6 s longer to react at skill 0.

### Bailing out

The bots in an aircraft that burns get out of it as anyone does, with its speed ([VEHICLES.md](VEHICLES.md)), and come down under parachutes (`bots/parachute.rs`), as does a bot that falls off anything high enough and the riflemen of [an air drop](GAME-MODES.md#the-air-drop).

- **Opening.** It falls for 0.5 to 1 s, each bot its own time, and opens the canopy if there are 10 m or more under it. Lower than that there is no time, and it hits the ground as [anyone falling does](SOLDIER.md#falling-and-the-parachute): from about 15 m up it dies.
- **Steering.** It glides for where it was going, or for dry land to either side if that way ends in water, and stops gliding on 8 m over the ground or once it is there.
- **Nothing else.** Its hands are on the lines, so it neither fights nor listens until it is down. One that is knocked down in the air cannot open a canopy.

## Vehicles

A bot sees whoever is in a vehicle as it sees anyone (`bots::sighting`), and does not take the vehicle round them for a wall. What they are to it depends on how the crew sit (`VehicleDef::crew`):

- **Behind glass or open** (cars, the helicopter): it fights them as anyone, aiming at the rider's head over the door. Rounds go through the glass (`combat::strike`). It leads them by the vehicle's speed. Past 15 m it takes up a Carl Gustaf or an AT rifle for it if it has one.
- **Sealed in** (tanks, the RG-32, the robots): rifles do no harm. With a Carl Gustaf or an AT rifle it fights from 60 m, kneeling, and fires that. Without one, or with the tank nearer than 20 m, it **gets away** (`bots/evade.rs`): to a spot the tank cannot see within a short run, else off in 30 m legs until it is 50 m away and out of sight, and there it keeps down. One with a Carl Gustaf or an AT rifle turns to fight with it again once it is 30 m off. One without fires on the tank anyway from where it keeps down, if it can see it and is 20 m or more from it: after 3 to 6 s, for 1.5 to 3 s at a time with 3 to 6 s between, with its rifle or whatever else it has. It does no harm, but the crew know they are seen. Ten seconds after it last saw the tank it goes back to searching. A police officer without one does not hide from the tank: they back off only until they are about 45 m from it (`OFFICER_KEEP_AWAY` and a margin), kneel there in its sight, and fire for 2 to 4 s at a time with 1 to 2 s between.
- **Dodging.** A vehicle within 30 m doing more than 6 m/s whose path will pass within 4 m of a bot in the next 3 s has it sprint off the vehicle's line for 1.2 s, on the side it is already on, whatever else it was doing. A Titan is dodged from as far out as its feet are, 7 m further to either side. It sets off at once by its sideways and forward axes and turns to face the way it runs as it goes (7 rad/s), so it is running, not crabbing, by the end of it.
- **Noticing.** A vehicle with someone in it is taken in at once within 40 m, and three times as fast as someone on foot further off.
- **Engines.** A vehicle someone drives faster than 3 m/s is heard once a second: a tank 90 m off, anything else 40 m. A bot goes to look, as at gunfire; its own side's engines it ignores.

## Hearing

Each tick a bot listens to the noises made since it last listened (`Noise` events, see `crate::events`). It does not listen while it is fighting someone it can see.

| Noise | Carries | Made in |
|---|---|---|
| A person's gun firing, from where they stand | 80 m | `combat::fire_gun` |
| A vehicle's machine gun firing, from the muzzle | 80 m | `gunnery::machine_gun` |
| A shell, cannon round or mortar bomb being fired, from the muzzle | 150 m | `gunnery::fire` |
| Any blast: a shell, rocket, grenade or bomb bursting, or a wreck going up | 150 m | `combat::blast_at` |
| The steps of someone who runs, walks, or goes crouched; crawling makes no sound | 24 m, 11 m, 4 m | `bots/hearing.rs` |

- **Going to look.** It takes the nearest noise it hears and goes to look where it came from, as it goes to where it last saw someone: it runs there alert, so it sees all round, and if it finds no one it searches there for 6 s. A noise from over 15 m seems to come from 12 per cent of the distance beside where it was, a different way for each bot.
- **Through a wall.** With a house or a hill between, a noise carries half as far, a blast three quarters, and from over 5 m it seems to come from 25 per cent of the distance beside. That is a ray for each noise a bot would heed, and all of them together cast no more than 40 a tick: past that they hear as in the open.
- **Steps** are for bots on foot alone: those in vehicles hear none, and neither does anything else that listens. How fast someone goes tells how far they are heard. A bot leaves its own side's alone. At anyone else's it stops, turns and looks for 1.2 s, and when it hears another up to 8 s after that it goes to look.
- **Under orders** in a battle a soldier goes nowhere for a noise. With nobody in sight, they stop for 1.2 s at an enemy's step, or at an enemy's shot within the 60 m they see, turn and look, and go on. They do so once in 8 s at the most, so that a noisy battle does not hold a squad up.
- **Whose noise.** It ignores only its own. A teammate's gunfire brings it to help, and so does an enemy's.
- **Busy.** Already on its way to look somewhere, it changes its mind only for a noise at least 10 m nearer. In a busy fight the nearest shot jumps from one shooter to another each tick, and every change of goal is a new search for a way, so changing its mind for every shot cost ten times as much.
- **Too far.** It ignores a noise more than 150 m from its route, where it would give up the chase on the way. The leash is measured from the nearest waypoint, not from home, so a squad sent 200 m to attack still fights when it gets there.
- **Being hit.** A hit sends it to look where the hit came from: the attacker, or the centre of a blast (`Bots::react` sets `Bot::hit_from` from the tick's `Damaged` events). So a calm bot shot from behind turns round, and if it can see the attacker it fights back. A hit counts for more than a noise, but not while it is fighting someone it can see.
- Noises are made through `bots::make_noise`, which sends a `Noise` event only when something listens (`bots::listening`: bots, zombies, wild animals, traffic and the emergency services); each bot reads them once, at the start of the next tick.

## Finding the way

`crates/server/src/navigation.rs` keeps a grid of 1 m cells over the world (`World::nav`). Each cell is open or blocked, and an open cell has the height of its floor.

- **A cell's floor** is the topmost static surface under its middle: the ground, a bridge, a deck or a roof. Under the roof of a house it is the ground floor, where someone can stand there. Vehicles are not part of the grid.
- **Blocked.** A cell is blocked when a 1 m box over it, from 0.5 m above its floor to 1.9 m, touches anything static: a wall, a tree, a rock, the world's edge, or ground too steep to climb. Buildings are hollow meshes, so this box is what makes their thin walls block the cells they pass through. An alley needs to be about 2 m wide to be open.
- **Low lines.** A guard rail or a low wall, up to 1.05 m high with room above it, blocks its cells too, but not for bots with a soldier's legs (`find_path_over`): to them it is dear ground, which they cross where the way round is some 16 m longer or more. They jump it from 1.5 m off. Zombies, civilians, medics and the police walk round.
- **Joining.** Two cells side by side join when their floors are within 1 m of each other. So steps and slopes up to about 45° can be walked, a bridge joins the road at its ends, and a roof is an island of its own.
- **Built as needed.** The grid is built 16 × 16 cells at a time, the first time a search looks there. It is never built over the whole world at once, which would be tens of millions of cells on a big world. When a building is bitten or comes down, `Physics` notes the ground it stood on (`take_changed`), and the chunks there are built again.

**The search.** It is A* over the cells, with 8 neighbours, never cutting the corner of a blocked cell. It is used only when the straight line to the goal is not clear. The way found is cut down to its corners: from each corner, on to the furthest cell still in a clear straight line. A straight line is clear when the cells under the body's middle and both its sides, every 0.5 m, are open and join.

- When someone stands against a wall, their own cell is blocked. The search then starts or ends at the nearest open cell within 2 m whose floor is at their height, and still finishes at their feet.
- Before searching, it floods the ground round each end, up to 400 cells. An end on a small island, such as a roof, a walled yard or the inside of a house nobody has shot a hole in, is found out this way, without searching thousands of cells for a way that is not there.

**Another way.** A soldier under orders who has got stuck looks again, for a way that keeps 1 m off the spot ahead of them for 10 s and off the vehicles that stand within 30 m (`NavGrid::keep_off`), as every search does. One who has come into a house by a hole narrower than the grid has room for goes out by where they came in. Whoever has walked for 20 s and is still within 10 m of one spot, or shut in a house under orders, is set down on the nearest open ground within 60 m, if no person is within 200 m to see it.

**For vehicles.** `World::tracks` is the same grid made for driving (`NavGrid::driven`): 2 m cells with 2.2 m clear to every side of their middle, and floors that join within 0.8 m. Fences do not count, since a vehicle drives through them. Trees and walls that break shut a cell only to those that cannot drive through them. A cell in water deeper than 0.6 m or beside a drop of more than 1.5 m is shut, one on rough ground costs more, and one in a ditch 0.9 m deep or more much more. A bridge is joined only at its ends. The ground round each place of the battle is made ready a little at a time in the first minute.

**Across the whole country.** The platoons of a front may have kilometres to go, too far to search on that grid. `director/country.rs` surveys all of it at the start, in cells of 8 m, each with what a metre there costs: a road is cheapest and open ground a little dearer, trees and slopes cost more the thicker and steeper they are, and a house or deep water shuts it. A `Track` is a way over that, with its own fancy for some parts of the country over others, so that no two are the same, and well clear of the enemy's other checkpoints. While the platoon makes ready the track is searched for, and then looked over on the vehicles' grid for the vehicle that gets through the least, both a little each tick. Where that finds no way it is searched for again round the spot. When two platoons go to the same place the second also keeps away from the way the first has got.

**When a bot looks for a way.** It looks when it has none, when its goal has moved more than 2 m, and every 2 s on the way. Fighting needs no way: it walks straight at someone it can see. All the bots together look at no more than 8,000 cells a tick, and building a chunk counts as 4,000, about what it costs. A search over ground not looked at yet builds as many chunks as it has cells left for (one at least) and is cut short there (`NavGrid::cut_short`); the bot goes on the way it had and asks again the next tick, when it gets further. One search stops at 6,000 cells (about an 80 m square). A bot whose turn has not come yet, or whose search found nothing, heads straight for its goal.

## Keeping apart

Bots steer clear of each other, so a squad spreads out instead of piling onto one spot. This is the separation rule of flocking (Reynolds' boids). Each tick, every bot that is alive and on its feet gets a push from every other such bot within 3 m (`SEPARATE`): away from it, from nothing at 3 m up to 1 on top of it, never more than 1 in all (`bots::push`). Two bots on the exact same spot are pushed in opposite directions, along a line worked out from their ids. A bot sitting in a tank is left out.

- **Walking.** The push bends the bot's heading, at 0.8 of the weight of its pull towards the goal (`PUSH_WEIGHT`). That is under 1, so a crowd slows a bot and swings it round the others, but cannot turn it back from its goal. The wall check (`steer`) runs after this, so the bent heading is still kept clear of walls. The push never changes the route or the way found, only the heading each tick.
- **Fighting.** The sideways part of the push, once it is more than 0.3, becomes its strafe at no more than half a walk, whether it is closing in or standing off, and replaces the random sidestep while others are that close. A squad fighting one target fans out sideways instead of lining up behind its leader.
- **Everyone counts**, on any team, but not people. Only bots feel the push.

It does not give bots their own spots round a target, so a squad that all stop at the same stand-off distance will end up on a ring, spaced out by the push but not evenly. Two bots who must both wait on one waypoint will be held apart by the push; the one that cannot get within 1.2 m gives it up as stalled after 3 s and moves on to the next waypoint.

## How it works

**A bot is a `Player` with no connection.** Each tick, the game loop gives every player an `InputFrame` (the movement axes, yaw, pitch, buttons and slot), and every mechanic reads only that. `Bots` (`crates/server/src/mechanics/bots.rs`) runs first and writes the bot's `InputFrame` itself; until it does, that holds what the bot did the tick before, by which the minds that think before it see whether it walks or crouches. Everything after it handles the bot exactly as it would a person: walking and physics, items, seats, damage, kills, scores, respawning, replication and how it is drawn. Clients see a bot as an ordinary soldier.

- `Game::add_bot(home, team, route)` makes the player with no outbox. Snapshots and reliable messages go only to outboxes, so nothing is sent to a bot. It gets the starting hotbar, an outfit colour per team, and `spawns = [home]`, so respawning puts it back at home. Every connected client is sent its `Profiles` entry.
- **Caps.** Up to `MAX_BOTS` (288) bots, on top of `MAX_PLAYERS` (64) people; the police's officers take no place among them. A join counts only the players with a connection, so bots never keep a person out. A squad's bots past the cap are skipped, with a warning.
- `World::bots` holds each bot's mind (`Bot`), keyed by player id: its route and next waypoint, its mode, its target and where it last saw them (or heard something), where its last hit came from, its smoothed yaw and pitch, its aim and trigger state, the corners of its way, and a progress counter for noticing when it is stuck.
- `RAGNAROK_BOTS` adds made-up bots, at the world's spawn points just past the first six that players start at. A made-up route uses `life::open_ground` and checks for a clear straight line between waypoints, so a made-up loop never runs through a wall.
- **Tank crews** (`mechanics/bots/crew.rs`). `Game::add_crew` parks a tank with `vehicles::add_tank`, adds two bots with `Bot::crew` set to it and their seat, and seats them with `vehicles::seat`, which takes a given seat where `BUTTON_USE` takes the first free one. `think` hands a seated crewman to `crew::work`, and sends one on foot to its tank with `crew::board`. `combat::damage_vehicle` sets `Bot::hit_from` for the bots inside. `vehicles::remove_vehicle` takes a scenario's tank away.
- **Scenario squads** come on through `Game::add_bot_as` (`add_bot` with a name) and leave through `Game::remove_bot`. A squad's loadout is kept in `Bot::loadout`, which `Combat` gives back on respawn in place of the standard one ([GAME-MODES.md](GAME-MODES.md#how-scenarios-work)).

### Cost

`full_room_tick_cost` takes `BOTS=n` and `TANKS=n` to add bots and tank crews to its 64 people:

```sh
BOTS=64 cargo test --release -p server -- --ignored --nocapture full_room
```

Thinking, shooting and finding the way are cheap: `Bots` itself stays well under a millisecond a tick with 64 bots. Most of what their minds cost is rays, whether someone is in sight and what is in a driver's way, and most of the rest the bigger snapshots a crowd of soldiers makes ([SERVER-PERFORMANCE.md](SERVER-PERFORMANCE.md)). A tank crew costs little: the gunner casts one ray per enemy in range at each look, and the driver none. A room is paused while no one is connected, so bots cost nothing on an idle server.

`mechanics/bots/tests.rs` steps the real game on a flat world, sometimes with a 10 m wall; `tanks_drive_the_fixture_city`, ignored, lets six crews loose on the committed fixture city for two minutes and prints how far each drove.

## Not done

- There are no doors: bots go into a house only by a hole shot in it, and never upstairs. There is one floor per cell, so the road under a bridge is taken to be the bridge.
- There are no quiet guns, and someone running over grass is heard as far as on a road.
- A tank hung on a steep bank does not get off it. A crew never takes a tank it was not given, and does not mend its own. Outside a battle bots crew nothing but tanks.
- Bots have no name tags over their heads. Editor markers cannot be dragged.
