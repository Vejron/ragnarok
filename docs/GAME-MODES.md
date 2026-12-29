# Game modes

What a world can be played as, beyond everyone against everyone: scenarios told with bots, a battle between two armies, a day at the front between two airfields, the backpack to fight over, food deliveries, vehicle dealers, golf and disc golf, zombies at night, and winter on skis. Each is turned on per world, in its `scenario.json` or `area.json`, and several can run at once. The phone the soldier carries is here too, since deliveries and dealers are played on it.

## Turning a mode on

A world's `worlds/<name>/scenario.json`, next to its `area.json`, holds the scenario and turns on the modes that need no new world. Each key works on its own or alongside the others, and the editor's Scenario panel sets them (`client/src/editor/ScenarioPanel.vue`, checked by `client/src/editor/scenario.ts` as the server checks it). Restart the server after changing it.

| Key | Mode |
|---|---|
| `areas`, `squads`, `triggers`, `restart` | A scenario ([Scenarios](#scenarios)) |
| `"battle": { … }` | [The battle](#the-battle) |
| `"front": { … }` | [The front](#the-front) |
| `"backpack": { "lat", "lon" }` | [The backpack](#the-backpack) |
| `"deliveries": {}` or `{ "jobs": 10 }` | [Deliveries](#deliveries) |
| `"zombies": { … }` | [Zombies](#zombies) |
| `"traffic": { "per_km": 2 }` | Traffic on the roads ([TRAFFIC.md](TRAFFIC.md)) |
| `"emergency": { "patrols": 2, "police": true, "ambulance": true }` | Police and ambulances ([TRAFFIC.md](TRAFFIC.md#emergency-services)) |

The modes that change the world itself are set in `area.json` and need the world generated again: `"theme": "winter"` ([Winter and skiing](#winter-and-skiing)) and `"buses": true` ([TRAFFIC.md](TRAFFIC.md#buses)). Golf, disc golf and the vehicle dealers come with the world wherever OpenStreetMap maps a course or a store.

**Mistakes stop the server.** A name that is not defined, an unknown field or action, a position outside the world, an item that does not exist, or a text over 200 characters stops the server at start-up, with a message saying where. A trigger that silently never fired would be harder to find. No `scenario.json` means no scenario.

## Scenarios

A scenario is a small story told in a world: enemies appear, you get an objective, and you win or lose. It has three parts:

1. **`areas`**: named circles (`lat`, `lon`, `radius` in metres), places where things happen: a meadow to hold, a shed to guard.
2. **`squads`**: named groups of bots ([BOTS.md](BOTS.md)). A squad is not in the game until a trigger spawns it.
3. **`triggers`**: "when this is true, do that". This is where the story is.

A squad is there only once a trigger spawns it; one spawned when the scenario starts, with `respawn`, is there all the time. Positions are real latitude and longitude, so a scenario belongs to one world. The easiest way to get coordinates is the map editor's Scenario mode ([EDITOR.md](EDITOR.md)), where areas, bots, tanks and their routes are placed on the map. Everything must be inside the painted tiles.

A first scenario can be this small:

```json
{
  "areas": { "yard": { "lat": 63.8400, "lon": 20.3150, "radius": 30 } },
  "squads": { "guards": { "team": 2, "bots": [ { "lat": 63.8401, "lon": 20.3151 } ] } },
  "triggers": [
    { "when": { "start": true }, "do": [ { "spawn": "guards" }, { "objective": "Clear the yard" } ] },
    { "when": { "cleared": "guards" }, "do": [ { "win": "The yard is clear" } ] }
  ]
}
```

A fuller one:

```json
{
  "restart": 20,
  "areas": {
    "farm": { "lat": 63.8420, "lon": 20.3440, "radius": 40 },
    "barn": { "lat": 63.8421, "lon": 20.3437, "radius": 8 }
  },
  "squads": {
    "guards": {
      "team": 2, "skill": 0.4,
      "bots": [
        { "lat": 63.8422, "lon": 20.3436 },
        { "lat": 63.8418, "lon": 20.3445, "route": [ { "lat": 63.8418, "lon": 20.3445 } ] }
      ]
    },
    "raiders": {
      "team": 2, "skill": 0.7, "loadout": ["ak5", "shotgun", "bandage"],
      "bots": [
        { "lat": 63.8439, "lon": 20.3440, "route": [ { "lat": 63.8421, "lon": 20.3437 } ] },
        { "lat": 63.8440, "lon": 20.3446, "route": [ { "lat": 63.8421, "lon": 20.3437 } ] }
      ]
    }
  },
  "triggers": [
    { "when": { "start": true }, "do": [ { "spawn": "guards" }, { "objective": "Take the farm" } ] },
    { "when": { "enter": "farm" }, "do": [ { "say": "They have seen you!" } ] },
    { "name": "taken", "when": { "cleared": "guards" }, "wait": 10,
      "do": [ { "objective": "Hold the barn" }, { "say": "Raiders from the north!" }, { "spawn": "raiders" } ] },
    { "name": "waves", "when": { "done": "taken", "cleared": "raiders" }, "wait": 5, "times": 2,
      "do": [ { "say": "More of them!" }, { "spawn": "raiders" } ] },
    { "when": { "done": "waves", "cleared": "raiders" }, "do": [ { "win": "The farm is yours" } ] },
    { "when": { "enter": "barn", "by": "raiders" }, "do": [ { "lose": "The raiders took the barn" } ] },
    { "when": { "after": 900 }, "do": [ { "lose": "Out of time" } ] }
  ]
}
```

This one has you clear two guards off a farm, then hold its barn against three waves of two raiders. The raiders walk 200 m from the north to the barn. You lose if one of them gets there, or after 15 minutes.

### Squads

A squad's bots are each written as `lat`, `lon` and an optional `route` ([BOTS.md](BOTS.md#placing-bots)), and the rest is the squad's:

| Field | Default | Meaning |
|---|---|---|
| `team` | `1` | Bots on the same team ignore and cannot hurt each other. Squads on the same team are on the same side; squads on different teams fight each other as well as you. |
| `skill` | `0.5` | How good a shot its bots are, from 0 (a raw recruit) to 1 (a marksman): reaction time and aim error scale with it. 0.3 is a pushover, 0.8 is not. |
| `temper` | rolled per bot | `{ "courage", "aggression", "patience" }`, each 0 to 1, missing ones 0.5 ([BOTS.md](BOTS.md#nerve-and-temper)). |
| `loadout` | the standard one | Item names, one a slot, up to five: `revolver`, `ak5`, `grenade`, `bandage`, `sniper`, `k98`, `golden egg`, `shotgun`, `fpv drone`. Guns come loaded and stacks full. Bots fight with the guns and the grenades. |
| `respawn` | `false` | Whether its bots come back at home after dying, with the same loadout. A squad that does not respawn leaves the game once its fallen would have got up (3 s). One that does is cleared only while all of its bots are down at once. |
| `tanks` | none | Tanks, each crewed by two of the squad's bots ([BOTS.md](BOTS.md#tank-crews)). A tank is written like a bot, `lat`, `lon` and an optional `route`, which it drives in straight lines between waypoints; with none it drives along the nearest road. Its crew are numbered after the squad's bots, and count towards `cleared` and `enter` with `by` like the rest. |

Each bot is named after its squad: Guards 1, Guards 2 and so on. A bot only searches for its way within about 80 m, so a long route on foot is best given in steps of 60 m or so along the roads.

### Triggers

A trigger fires when all the conditions in its `when` come true together. It fires again only after they have stopped being true and come true again, and only `times` times (default `1`; `0` is no limit). After it fires it waits `wait` seconds (default `0`), then does everything in `do`, in order.

| Condition | True while |
|---|---|
| `"start": true` | Always, so it fires as the scenario starts (and starts again). |
| `"after": s` | `s` seconds or more have passed since the start. |
| `"enter": "area"` | A living person is in the area, on foot or in a vehicle. With `"by": "squad"`, one of that squad's bots is, and people there do not count. |
| `"cleared": "squad"` | The squad has been spawned and none of it is standing. |
| `"done": "trigger"` | The trigger with that `name` has fired all its `times` (or, with no limit, at least once). |

| Action | What it does |
|---|---|
| `"spawn": "squad"` | Adds the squad's bots, each at its home. Spawning it again while some still stand adds more: waves. |
| `"remove": "squad"` | Takes the squad's bots out of the game. |
| `"say": "text"` | Everyone sees the text for 6 s, under the objective. |
| `"objective": "text"` | Everyone sees the text at the top of the screen until the next objective. Someone joining is told the current one. `""` clears it. |
| `"win": "text"`, `"lose": "text"` | Ends it: everyone sees VICTORY or DEFEAT and the text for 8 s, and the objective is cleared. Anything after it in the same `do` is not done. |

After it ends, the scenario waits `restart` seconds (default `20`), clears its bots away and starts again from the top. People are left as they are: their scores, health and where they stand.

An empty room is paused: with no one connected the game loop stops ticking and waits for a join, so `start` triggers fire with the first joiner, `after` counts only time with someone there, and bots cost no CPU on an idle server.

### Patterns that work

- **Intro, then escalation.** Start with `spawn` plus an `objective`. A trigger on `cleared` of the first squad then says something and spawns the next after a `wait`.
- **Waves.** Give one trigger a `name` and `times: 3`. A second trigger on `done` of that name and `cleared` of the squad finishes it.
- **Defend a place.** Make an area, and lose when the enemy gets in: `{ "enter": "shed", "by": "raiders" }`.
- **Time limit.** `{ "after": 900 }` with a `lose`.
- **Testing one part.** Put `"start": true` on the trigger you are working on, or lower `wait` and `after`.

### How scenarios work

`main.rs` reads `scenario.json` into `Game::scenario` (`crates/server/src/scenario.rs`). `Scenario::parse` checks every name once and keeps areas, squads and triggers as indices. `Game::step` ticks it after the mechanics. Squads come on through `Game::add_bot_as` and leave through `Game::remove_bot`; a squad's loadout is kept in `Bot::loadout`, which `Combat` gives back on respawn.

The scenario speaks to clients with one reliable message, `notice` ([NETWORKING.md](NETWORKING.md)): a message, the objective, or the scenario won or lost. `Game::notice` sends it to everyone, and a joiner gets the current objective with the catch-up. The client keeps notices in `client/src/notices.ts` and draws them in `client/src/hud/panels.ts`.

### Not done

- The minimap does not show a scenario's areas or objectives.
- A restart does not reset people, vehicles, items or the world, only the scenario's own squads and tanks.
- There is no script language: triggers are declarative, with no variables or counting beyond `times`.

## The battle

Two armies of bots, Blue and Red unless the world names them, fight along a line of points from one's base to the other's, and people join a side and fight in it. `worlds/holmsund` and `worlds/grubbe` are set up for it:

```sh
RAGNAROK_WORLD=$PWD/worlds/holmsund/world.msgpack cargo run --release -p server
cd client && VITE_WORLD_BASE=/worlds/holmsund/ npm run dev   # in another terminal
```

The page has to load the same world as the server: without `VITE_WORLD_BASE` it takes the one the map editor activated, and is refused.

### Rules

- **The armies.** Sixty-four fighters a side, in five platoons of three vehicles, two AMV mortar carriers, a Bv 206 [ambulance](#the-ambulance), a [Huey](#the-huey) with a squad of four, three Camels, two drone operators and three riflemen on foot, and a Spitfire, a [HIMARS](VEHICLE-KINDS.md#himars) and an [army jeep](VEHICLE-KINDS.md#army-jeep) standing in the base for people. No bot takes any of them, and all three come back in the base, not at the front. Two platoons are two tanks and a Strf 90, one is two tanks and a PBV 302, and two are a Strf 90, a PBV 302 and an RG-32. Every vehicle has a crew of two, and a Strf 90 or PBV 302 carries two riflemen as well. One rifleman of each such pair, one of the Huey's and one of those on foot have a Carl Gustaf; another of the Huey's, another of those on foot and the other of every second pair have a K98 in place of the AK5. Each person takes the place of one bot, who comes back when they leave, so the sides stay even.
- **Open bases.** A base has no trees or bushes in it, and none in a lane 30 m wide and 200 m long from its Spitfire towards the enemy's base, so that planes can take off. Rocks, houses and fences stay.
- **Joining.** The pause screen, and the Quest's menu, has **Your side**. Without a choice you get the side with fewer people. Picking the other side rejoins there.
- **The points** all start as nobody's, and only the next one in line can be taken: the first one the side does not hold, counted from its own base. Where the lines meet that is the enemy's foremost. The side with more living fighters in the circle takes it, in 20 s for one more, down to 8 s for seven or more. Equal numbers freeze it, and left alone it slips back. Aircraft do not count, nor does an ambulance or anyone in it.
- **Winning.** A side that holds every point can take the enemy's base, in 60 s. When the time is out (20 minutes) the side with more points wins, then the one with more kills, and otherwise it is a draw.
- **Coming back.** A person comes back as a ghost, who takes shape only in their own base or at a point their side holds with no enemy in it.
- **Drones.** Everyone's FPV drone comes back: the next is there 30 s after the last one is gone, and its slot in the hotbar counts the seconds.
- **Seats.** A person may take a seat a bot of their side sits in: the bot moves to a free one or gets out. A vehicle with an enemy in it cannot be boarded, and an army's empty vehicle is not shot at by its own side.
- **Afterwards.** The result stands for 20 s. Then the world is built again, undamaged, and everyone rejoins on the side they had. A battle also starts over once everyone has left.

### Ranks

Everyone in a battle, bots as well, starts as a menig and rises through the Swedish army's 21 ranks to general by **merit**. There is so much for each of the enemy's they kill or destroy:

| Bot | Person | RG-32 | PBV 302 | AMV | Camel, Spitfire, Huey | Strf 90, HIMARS | Tank, Pe-2 |
|---|---|---|---|---|---|---|---|
| 1 | 3 | 4 | 5 | 6 | 8 | 8 | 10 |

And so much for what they do for their side:

| For | Merit |
|---|---|
| Being in the circle when their side takes a point | 5 |
| The same for the enemy's base | 10 |
| Being in a place of their side's when an attack on it is beaten off | 3 |
| Helping: taking a quarter of the health of someone or something that another of their side finishes within 20 s | half its worth, rounded down |
| Spotting, for people only: having been alone in having a vehicle in sight that another of their side destroys while it is still marked | 2 |

- **Whose it is.** Merit goes to whoever killed or destroyed it, if they are on the other side and were not aboard. An aircraft that flies into the ground within 20 s of being hit is whoever's hit it last. The crew that goes up with a vehicle counts as well, each by themselves. Those in aircraft and ambulances do not count in a circle.
- **An attack** counts as one once it has got a quarter of the way, or four of the enemy's fighters have been in the circle at once (a squad, or two tanks). It is beaten off when none of them is left there and what they had gained is gone.
- **Healing** is worth 1 for someone brought round who had [passed out](BOTS.md#passing-out) and 1 for every 100 health, to whoever is at the wheel of the [ambulance](#the-ambulance), but not for healing themselves. An ambulance and its crew are worth nothing to whoever destroys them.
- **What the ranks take** rises from 2 for a vicekorpral over 20 for a sergeant and 78 for a fänrik to 300 for a general. In a battle of bots alone the best ends about a förvaltare or a fänrik.
- **What a side has lost** is every one of its soldiers killed and army vehicles destroyed, whatever did it, so a crash counts though it is nobody's doing. FPV drones do not count.
- **Starting over.** A rank is never lost by dying. It starts over with the battle, and for whoever changes sides or joins again. Nothing counts once the battle is over.

### People in it

The bots are many and shoot well, so a battle gives the people in it more of a chance (`crates/server/src/battle/favour.rs`, where the numbers are). It goes for a person, and for a vehicle with a person in it, against bots only: bots fight each other, and people each other, as anywhere. [An air drop](#the-air-drop) on its way is a vehicle with a person in it to them too.

- **Noticed late.** A gunner takes 1 s to notice a person's vehicle within 60 m and up to 4 s at 250 m, half as long again if it is well off where the gun points, and a third of that if it has just fired. Until then the gunner fires at others.
- **Aimed at with patience.** The first two shells, bursts or rockets go past the vehicle and the next close in, with longer between them than at a bot's. No more than two gunners and anti-tank soldiers further off than 30 m fire at it at once, one plane at a time bombs it, and the mortars would rather have someone else. So would the drone operators, and once one of them has sent a drone at a person, no other comes for that person for a minute.
- **Harder to kill.** Bots do 0.7 of the harm to the vehicle, its turret and its parts, 0.38 of it to anyone shut in there, and to a person on foot or in an open vehicle two thirds of a blast's and a quarter of a round's, before [what it goes through](SOLDIER.md#what-a-round-does) is counted. The ammunition does not go off while the hull has more than half its health, so no one shell ends it, and a fire goes out after 6 s. Going up with the vehicle still kills.
- **Mending.** A person's vehicle that has not been hurt for 12 s mends, from nothing to whole in 90 s ([VEHICLES.md](VEHICLES.md#mending)).
- **Enemies marked.** An enemy's vehicle that anyone of your side has in sight is marked for all of it, and for 4 s after (`battle/spotting.rs`). A person sees all round out to 300 m, so whoever fires at you from in sight is marked, even behind you. Hills, buildings, trees and smoke hide them.
- **A platoon follows you.** Push on past the last point your side holds, towards the next and within 450 m of it, and the nearest platoon within 250 m, or the one whose vehicle you are in, goes with you, and you are told so. Whatever its orders were, it sets out without waiting its turn, goes in when you do and does not turn back when it is down to one vehicle. When you have stopped pushing on for 5 s it waits at the last point, and after 20 s, when you die or when you are 600 m away, it goes back to its orders. A person has one platoon at a time.

### The ambulance

Each side has a Bv 206 that heals its soldiers, people and bots alike. A driver and a medic of the side's bots man it, and a person may take the wheel.

- **Beside it.** While it stands still, anyone of its side on foot within 8 m of either of its cars gets back 8 health a second. One who has [passed out](BOTS.md#passing-out) stops bleeding at once, and comes round when they are over 50 health.
- **In it.** Whoever sits in it is healed on the move too, by 15 health a second.
- **Not under fire.** Nobody is healed until they have gone 3 s without being hurt.
- **Left alone.** No bot fires at an ambulance, at anyone in it or at its crew when they are put out of it, and bots do not hear its engine. Shells and bombs meant for others hurt it as they do anything, and people can fire at it as they like.
- **Where it stands.** Beside the road 150 m short of the place being fought over, nearer than the mortars, from when the first platoon is out. It moves up when the front does, and goes back when an enemy's vehicle comes within 100 m.
- **It fetches.** It drives to a soldier within 300 m who has passed out and stands by them until they are whole, 35 s at the most. Many bleed to death before it is there. It does not set out for anyone with an enemy's vehicle within 120 m of them or an enemy on foot within 60 m, and turns back if one comes within half that.
- **They come to it.** A bot on foot with less than 60 of its 150 health, and no enemy in sight, walks to the ambulance if it stands within 250 m, and goes back to its orders when it is whole. No more than four of a side do so at once, and one who is not whole in 100 s gives it up for a minute. The ambulance stays where it is for them. The crews of the vehicles and the drone operators do not go.

### The Huey

Each side has a [Huey](VEHICLE-KINDS.md#huey) with a pilot, a door gunner and four riflemen, all bots.

- **First it brings the squad.** It takes off as the battle starts and lands by the next point its side can take, on its own side's half of the circle. It needs open, level ground with no trees in its way in, and keeps 200 m from the enemy's vehicles and 90 m from their soldiers, so with them near the point it lands further back, behind the place its side holds if need be. The riflemen get out one by one, go for the point and fight on foot from then on. When they fall they come back like anyone else on foot.
- **Then it supports.** It circles 30 m up at 18 m/s, 60 m out from a spot 120 m short of the place its side fights for, and moves on as the front does. It goes round clockwise, so that the gun in its right-hand door is on the fight most of the way, from further off than the 100 m at which the bots' cannons open fire on a helicopter. Hit, it swings out towards its own side until nobody has hit it for 15 s, and comes back. The Strf 90s, the PBV 302s and the Camels are what bring it down, as a rule after about two minutes over the fight.
- **Until it is shot down.** It does not go home to be mended. The next one stands in the base after the usual wait for a vehicle, takes its crew and the squad aboard, those still out in the field as well unless a person is within 60 m of them, and starts over. Only one whose gunner has been killed goes back, for another.
- **With a side's base alone left** the squad holds that on foot, and the Huey circles over it.
- **People in it.** A person can take any seat, a bot's as well. With a person at the stick it goes where they like, and the squad gets out where it lands outside the base.

### On screen

A bar at the top has the clock, the points in their owners' colours with how far the next is taken, and the kills. The minimap and the full map draw the points, your side's vehicles, however far off, and the enemy's that your side has in sight. An ambulance on the maps is a red cross on white, edged in its side's colour. In the view friends have a dot over them, and the enemy's vehicles in sight an arrowhead. Every mark, your own arrow on the map as well, is in the colour of the side it is on, whichever side you are on: blue is Blue and red is Red. On the Quest the bar and the map are on the wrist, and nothing is marked in the view.

Your rank is at the top left with its insignia and a bar for how far the next one is, and a notice says when you are promoted. Under it stands what you have just earned and what for ("+5 Junction taken"), for five seconds. The Quest shows that before your eyes for a moment, but for what is worth only 1, as a bot killed. While Tab is held, and for the 20 s after the battle, a table has what each side has lost, vehicles by kind and men, with how many of them were your doing. The scoreboard has the insignia of everyone's rank by their names. On the Quest the rank and the table are on the wrist.

A flagpole, 8 m tall, stands at every point and in both bases, flying the flag of the side that holds the place. While a held point is being taken its flag comes down the pole for the first half and the taker's goes up for the second. At a point nobody holds the taker's goes up for the whole of it, and until someone starts on it the pole is bare. The armies' vehicles wear their side's emblem on both flanks, a plane on its wings as well, and a jeep on its bonnet alone. It says which army a vehicle belongs to, not who sits in it, and a wreck has none.

### Setting it up

`"battle"` in `scenario.json`. It goes with no squads, triggers, `zombies`, `traffic`, `emergency`, `deliveries` or `backpack`.

```json
{
  "battle": {
    "minutes": 20,
    "sides": ["Holmsund's own", "The fishermen"],
    "army": {
      "platoons": [
        ["tank", "tank", "strf"], ["tank", "tank", "pbv"], ["tank", "tank", "strf"],
        ["strf", "pbv", "rg32"], ["strf", "pbv", "rg32"], ["amv", "amv"]
      ],
      "planes": 3,
      "infantry": 3,
      "drones": 2,
      "ambulances": 1,
      "helicopters": 1
    },
    "blue": { "name": "Holmsund", "lat": 63.704552, "lon": 20.374241, "radius": 85 },
    "points": [ { "name": "Junction", "lat": 63.71026, "lon": 20.394726, "radius": 45 } ],
    "red": { "name": "Fishing village", "lat": 63.703529, "lon": 20.41855, "radius": 85 }
  }
}
```

`points` run from blue's base to red's. `army` and `minutes` may be left out, for the numbers above. `sides` is what blue and red are called, up to 32 characters each, in the news, on the scoreboard and where a side is picked; without it they are Blue and Red. Their colours, flags and emblems are the same whatever they are called. An army has up to eight platoons of one to five vehicles, each a `tank`, `strf`, `pbv`, `rg32` or `amv`, the AMVs in a platoon of their own, `drones` is how many drone operators it has `ambulances` how many ambulances and `helicopters` how many Hueys, 1 of each without the key; the platoons park, and first set out, in the order they are listed. The points want to be on roads, as far apart as each other, and the middle one as far by road from both bases; a base wants open ground for all the vehicles. The editor keeps the key but has no tools for it.

### How the armies fight

`Director` (`crates/server/src/battle/director.rs`) gives each bot a post, with a vehicle and a seat or on foot, and tells it where to go; the platoons are in `director/platoon.rs`, the squads on foot in `director/squad.rs`, the ambulance and the wounded in `director/aid.rs`, and the Huey in `director/lift.rs`. How a crew drives and a pilot flies is in [BOTS.md](BOTS.md#in-a-battle).

- **Platoons.** A platoon makes ready together at the rally, and one at a time they set out, 20 s apart. It drives in a column, 20 m between vehicles, and the first waits for the last. 150 m from where it is going, or 300 m once a gunner sees the enemy, it leaves the road for a line with 27 m between vehicles, and the troops get out and go in behind their carrier. Whoever is furthest along leads the column, and each takes the place in the line nearest where it is, so that nobody crosses in front of another. With the enemy in sight half the platoon stands and fires while the other half drives, turn and turn about. When one vehicle is left it throws smoke towards the enemy, if it is a tank, and goes back, or stays where it stands if it cannot get there, and the platoon makes ready again. What was lost waits for the next platoon to leave, and never drives out alone.
- **Vehicles that go no further.** One with its engine, transmission or a track shot out is left by its troops at once and by its crew after 20 s with no enemy in sight, or at once if its gun is gone too, and one that has got nowhere for a minute, though it may still rock to and fro in what it has stuck in, by all of them, unless a person is in it. It comes back whole with what the side has lost.
- **Squads.** The troops of a carrier, the Huey's four and those who walk from the base, in fours, are each a squad with one place. While their carrier is in the fight that is 8 m behind it. Without one it is in the circle: on the near side of a point to be taken and the far side of one to be held, with the squads 14 m apart. The men stand 5 m from each other, facing the enemy. How they cover each other is in [BOTS.md](BOTS.md#in-a-battle).
- **Mortars.** A platoon of AMVs is a battery. It sets out once another platoon is out, and stands beside the road 240 m short of the place being fought over, or of the point its side defends, 100 m and more behind the others. There it fires over them at whoever its side sees ([BOTS.md](BOTS.md#in-a-battle)), until the front moves. It goes back when nobody is ahead of it or an enemy's vehicle comes within 100 m, and stays in the base when that is all its side has left.
- **Drone operators** stand a little further off the road than the mortars, as far back, and move up when the front does. From there, and on the way when no enemy is known within 150 m, they fly FPV drones at whoever their side sees up to 375 m off, mostly at people on foot ([BOTS.md](BOTS.md#in-a-battle)). The drone can be heard coming and one shot brings it down, running or a roof may save you, and any harm to the operator, who kneels in the open meanwhile, cuts the link. With only the base left they fly from there.
- **Flanks.** The first platoon sent to a point comes at it from the front, the next from one side and the third from the other; which side is first is by chance. They go in together if they are near enough each other. Where water, a steep bank or houses are in the way round, the platoon takes the front instead.
- **Orders.** Most of the platoons go for the next point and the rest hold the last one taken; all of them go on an offensive, and about half against one. A side with only its base left holds that with everyone, and is slow to get its losses back, until its own offensive, when it breaks out. They go by road, on the roads the traffic uses.
- **The rally.** What is lost comes back at the side's foremost point that has no enemy near, or else its base; a crewman comes back by the vehicle, wherever it stands, if no enemy is near it. Soldiers on foot who have come back set out in waves, so an army attacks in strength instead of one by one. Planes come back in the air over the base.
- **Offensives.** Two even armies would stand still at the middle for the whole match, so from a few minutes in they take turns, by chance, to go on the offensive, which everyone is told. The side on the offensive sends everyone, shoots a little better and gets its losses back sooner; the other gets them back later, one place further back, where they make ready until the offensive is over or has moved on. So a point under attack wears down and falls, and the next one is stronger. A point taken keeps an offensive going.

### How it works

- **Server.** `Battle` (`crates/server/src/battle.rs`) is the rules alone: who holds what, the clock and the outcome. `Game::start_battle` puts it in `World::battle` with a `Director`, and `Game::step` runs both. A soldier's side is their team, `TEAM_BLUE` or `TEAM_RED`, so friendly fire and whom a bot shoots at need nothing of their own; an army's vehicle carries `Enlisted`. `ghosts` asks `Battle::may_return`.
- **Wire.** `front` holds the points, the clock, the kills, the outcome, one's own side's vehicles and the enemy's it has in sight, twice a second and when a point changes hands. The side asked for is `side=` when joining ([NETWORKING.md](NETWORKING.md)). An army's vehicle has the `side` component.
- **Client.** The browser's `client/src/front.ts` keeps the last `front`, and `hud/panels.ts` (`frontBar`) and `hud/map.ts` draw it; `game.ts` (`foesMarked`) puts the marks over the enemy's vehicles. The Quest's is in `quest/wrist.rs`, and the side in `quest/menu.rs`.
- **Ranks.** `shared::ranks` has the ranks and what everything is worth. `battle/merit.rs` counts each tick's `Died` and `Damaged`, a vehicle for the side it is `Enlisted` in, and keeps what someone has done in their `Merit`. Who has hurt someone or something lately is kept with whoever was hurt (`Hurt`), `Battle::step` says what came of each place (`Feat`), and `Spotted` has who found a vehicle. `earned` tells a player what they have earned, and what for. For those signed in it all goes into their statistics as well ([ACCOUNTS.md](ACCOUNTS.md)). `toll` tells each player the losses and their own share twice a second, `promoted` tells everyone of a new rank, and `scores` has the ranks for a joiner. `looks::ranks` describes each insignia as strokes on a shoulder slide, after the Armed Forces' own but simplified to read when small, and both clients draw those (`Painter.insignia` in `hud/paint.ts`, `draw_insignia` in `quest/wrist.rs`). A kind added to what an army may have needs a row in `LOSSES`.
- **Healing.** `mechanics/aid.rs` heals whoever is beside or in an ambulance and sends a `Treated` for it, which `merit.rs` counts. Whom bots leave alone is `aid::protected`.
- **Clearing.** `Director::muster` takes the trees out of the bases before anything is parked, and `enlist` those of the lane once the Spitfire stands (`World::clear_trees`), then parks the HIMARS and the jeep at the back of the base, off the roads, where nobody who sets out has to pass them. The world's files keep them: a client hears of them as of any felled tree, in the `destroyed` it is sent on joining ([DESTRUCTION.md](DESTRUCTION.md#regrowth)).
- **Flags.** Once the armies are parked `Battle::plant` finds each pole the open ground nearest the middle of its place that is beside the roads and clear of the vehicles, and of trees that would hide the flag. Poles are not solid. `client_core::flag` works out for both clients which flag is up, how far, and how its eight strips ripple in the wind; `render/flags.ts` and `quest/colours.rs` draw it, from 250 m off as one flat piece.
- **Emblems.** `looks::emblems` says where on each kind they are. They are discs laid on both sides of the model, on its turret or wing where that is what moves, and on the jeep's bonnet, by `presenters/emblems.ts` and `quest/colours.rs`. A kind added to what an army may have needs a row there.
- **The model.** `tools/vehicles/build_battle.py` cuts the flags and emblems out of `tools/vehicles/battle/flags.jpeg` into one picture of 1024 × 768 and puts it in `battle.glb` with the pole.

### Trying the balance

`a_battle_of_the_armies_alone`, ignored, plays a whole battle with no people in it, many times faster than real time, and prints when the points changed hands, who won, what each side lost, how the vehicles drove and the squads kept together, what came of the grenades, what the ambulances and the Hueys did, the ranks reached and what a tick took. `SEED` and `MINUTES` set which and how long:

```sh
SEED=1 RAGNAROK_WORLD=$PWD/worlds/holmsund/world.msgpack cargo test --release -p server -- --ignored --nocapture a_battle_of_the_armies_alone
```

### Not done

People cannot give the bots orders or choose what is in an army, and what they have earned over their battles ([ACCOUNTS.md](ACCOUNTS.md)) unlocks nothing. The ambulance does not heal the crews of other vehicles where they sit, nor mend vehicles. Since bots leave everyone in it alone, a person can drive healthy friends up to the front in it unshot; they are fired at like anyone once they get out.

## The front

A day at the front between two armies, each with an airfield for its home and six checkpoints out by the border between them. There is no line to fight along, as there is in [the battle](#the-battle): all day the staff of each side sends out attacks, bombers, mortars and teams with drones wherever it likes, and calls them out to its own side, so that people can go along or be ready. `worlds/grubbe-front` is set up for it:

```sh
RAGNAROK_WORLD=$PWD/worlds/grubbe-front/world.msgpack cargo run --release -p server
cd client && VITE_WORLD_BASE=/worlds/grubbe-front/ npm run dev   # in another terminal
```

It is a battle with other rules and orders. Picking a side, seats, ghosts, people's drones, [the ranks](#ranks), [what favours people](#people-in-it), [the ambulance](#the-ambulance) and the 20 s after the end are as they are there.

### The rules of a front

- **The checkpoints.** Each side starts with its own, circles of 45 m about 500 m from the border. Any of the enemy's can be taken at any time, whichever others are held, by the side with more living fighters in the circle and as fast as a point of a battle.
- **The airfield** can be taken once the enemy has four of the checkpoints its side started with, and only for as long as it has. Taking it, in 60 s, wins the day.
- **Nightfall.** The match is 40 minutes and one day long: it starts at dawn and is over as the night falls, so the light says how much is left of it. Then the side with more checkpoints wins, then the one with more kills, and otherwise it is a draw.
- **Coming back.** What falls comes back at the airfield, a bot after 25 s by the barracks and a vehicle after 60 s in the car park, and has the whole way out again. A crew that outlived its vehicle far out comes back with it, if no person is within 200 m to see them go. People come on by the headquarters, out of the way of the planes, and a person's ghost can take shape anywhere at the airfield, or at a checkpoint their side holds with no enemy in it.

### What each side has

About 130 fighters and 40 vehicles, and the squad that waits for [the air drop](#the-air-drop).

- **At the airfield** the main force: two platoons of two tanks and a troop carrier (a Strf 90 or a PBV 302), one of a Strf 90, a PBV 302 and an RG-32, one of a tank and a Strf 90, a battery of two AMV mortar carriers and two [ambulances](#the-ambulance). On the apron stand four Camels, two Pe-2s and a Huey with a team of four, two of them with drones, and in the car park by the start of the strips a [transport plane](VEHICLE-KINDS.md#transport-plane). Four guards stand about, one with a sniper rifle and one with a K98. A Spitfire, a HIMARS and an army jeep are there for people, and no bot takes them.
- **At each checkpoint** a PBV 302, an RG-32 and four to six soldiers, with a Carl Gustaf, marksman's rifles, rifles (a K98 among them where there are five) and a shotgun between them. One or two of a side's checkpoints have a tank too.
- **Officers**, in their side's coat with a peaked cap in place of the helmet. They are worth a good deal to whoever kills them, and do not come back:

| Officer | Where | Merit |
|---|---|---|
| The general | Outside the headquarters, with two guards | 25 |
| The colonel | On rounds of the airfield | 15 |
| Two majors | Each at one of the checkpoints | 10 |

When a general falls everyone is told, and that side starts nothing new for 3 minutes: it only helps its own and wins back what it has lost. The same goes for the colonel who takes over.

### The airfield

Two strips of 380 m lie side by side, one to take off from and one to land on, with a taxiway, an apron with a stand for each aircraft and a car park at either end of it. Behind a service road are two hangars, a tower, the headquarters, four barracks and a mess. A windsock stands between the strips, and lamps are lit along them by night. How one is laid out in a world is in [WORLD.md](WORLD.md#airfields).

- **Bombs come from here.** An aircraft that stands on the apron is mended and has its bombs hung again, all of it within 25 s, whoever flies it. In a world with airfields bombs come from nowhere else, so a bomber has to get home to drop more.
- **The bots fly from here too.** They taxi out, take off, do what they were sent to and come home to land when their bombs are gone, when they are badly hit or after 4½ minutes ([BOTS.md](BOTS.md#pilots-of-an-airfield)). One that is shot down stands on its stand again after a minute.
- **Blasts leave no holes** where aircraft roll.

### The air drop

Once in a battle each side can have a squad dropped by parachute near whoever calls for it: a Strf 90 and a PBV 302, each with its driver and gunner inside, and four riflemen. The side's transport plane stands loaded at the airfield until then, with a bot for its pilot.

- **Calling it.** **Air drop** on the phone's [Map app](#the-map), and a second tap to confirm; on the Quest it is in the menu. The first of a side to call has it. It takes about a minute and a half from the call until both vehicles stand on the ground, by how far it is from the airfield.
- **Where it comes down.** On the nearest open, level and dry ground within 250 m of whoever called, at least 20 m from anyone of their side on foot. If they move on it is looked for again, until the plane is on its last run. When there is no such ground the call is turned down and can be made again from somewhere else, and so it is while the plane is not on its stand or not whole.
- **What is seen of it.** The side is told, the place is marked on the maps with a ring and a parachute, and the time until it is down counts under the bar. The plane comes in 85 m over the ground, opens its ramp, and lets the Strf 90, the PBV 302 and then the riflemen go ([how they come down](VEHICLES.md#dropped-by-parachute)). It flies home and lands afterwards.
- **After it** the squad holds the ground where it came down for 3 minutes. It goes with whoever pushes on from there, as [any platoon does](#people-in-it), and after that the staff sends it about with the others. What falls of it does not come back.
- **Shooting it down.** A transport that is lost after the call takes what is still in it along, and the drop is used up. One that is lost before anyone called stands on its stand again after a minute, as other aircraft do. The bots of the other side go as easy on it, and on the vehicles until they stand, as on [a person's vehicle](#people-in-it), so it mostly takes a person to stop a drop: what hangs under the canopies can be shot at for some 13 s.
- **Going along.** There are two seats for people in it, and those of the riflemen once they have jumped. Nobody but a bot flies it.
- **A side with no people on it** drops its squad by itself once 8 minutes have gone, 130 m behind the first checkpoint it attacks from then on.

### What the staffs do

Each side has at most one of each of these going, or two attacks in the last 6 minutes, when everything goes forward.

| What | How often | Who, and where |
|---|---|---|
| An attack | Every 150–250 s, in the last 6 minutes every 50–90 s | One or two platoons, on the checkpoint that is near and weakly held, with a good deal of chance in it, or on the airfield once it is open. In three out of five a Camel covers them |
| A counterattack | 50–140 s after a checkpoint is lost | Up to two platoons |
| Help | When a place of its own is really attacked | The nearest platoon, or all of them for the airfield |
| The mortars | Every 370–500 s | Both AMVs, with a platoon round them. They stand 240 m from a checkpoint and shell it for 170 s, whether anyone is seen there or not, then go on to one more within 800 m |
| A team with drones | Every 260–400 s | The Huey sets them down 270 m from a checkpoint, keeps 550 m back while they harry it, and fetches them after 200 s |
| A raid | Every 200–320 s | The Pe-2s with up to two Camels, on a checkpoint, and the second and every third after it on the enemy's airfield. Seven times out of ten the enemy sends up fighters |

- **An attack waits for you.** It is called out 45 s before it sets out, a counterattack 15 s, and where to climb aboard with it.
- **After it** those who took a checkpoint hold it for up to 4½ minutes, or until a garrison is there. Then they wait near by for more, as long as two of their vehicles are left, or go home to their car park.
- **Garrisons.** Whoever falls drives out again as soon as the vehicle is crewed, without waiting for the others, so a checkpoint that has been raided is weak for some minutes. A garrison that has lost its checkpoint mans one its side has taken.
- **The ambulances.** One goes along on the attacks and stands behind them. The other goes round the checkpoints: to the one where most of its side lie who have lost a leg, for as long as there are any but no more than 4 minutes, then to the next.
- **Across country.** The platoons need not follow the roads. Each has a way of its own, round houses, woods, steep slopes and the enemy's other checkpoints, and two on the same errand come from different sides. So an attack may come from anywhere.

### What is called out

Only your own side hears it, one thing at a time and at least 10 s apart, the enemy first:

- **What your side sets out to do**, on its colour: an attack, a counterattack or help with where to climb aboard, the bombers, the mortars and the drone team, each with where they go.
- **What the enemy is up to**, on red: a checkpoint that is under attack, once one of your side has seen it, by four of the enemy within 110 m of its edge; and bombers on their way to your airfield, for which the siren there sounds.

### What is on screen

As in [a battle](#on-screen), and besides:

- **The bar** at the top has all the places, with a gap at the border. A ring blinks round one the enemy is on its way to. The attack that is about to set out counts down under the bar.
- **An air drop** that is on its way counts down there too, and its place is marked on the maps ([The air drop](#the-air-drop)).
- **The maps** have an arrow from wherever those with an order are to the place they are for: heavy for platoons, and dashed until they set out, thin for what is flown or fired there. The same rings blink on them.
- **On the Quest** both are on the wrist, with the bar in two rows, a side in each, and an arrow is faint rather than dashed until its platoon sets out. What is called out is read before your eyes.

### Setting up a front

The world needs two airfields, in its `area.json` ([WORLD.md](WORLD.md#airfields)). Then `"front"` in `scenario.json`, which goes with none of the other modes there:

```json
{
  "front": {
    "minutes": 40,
    "day": [0.25, 0.78],
    "sides": ["Grubbes demokratiska front", "Backens frihetskämpar"],
    "army": {
      "platoons": [["tank", "tank", "strf"], ["tank", "tank", "pbv"], ["amv", "amv"]],
      "planes": 0, "drones": 0, "infantry": 4, "ambulances": 2, "helicopters": 1
    },
    "blue": {
      "airfield": 1,
      "name": "Grubbe airfield",
      "checkpoints": [ { "name": "The lay-by", "lat": 63.843271, "lon": 20.177170, "radius": 45 } ]
    },
    "red": { "airfield": 0, "name": "Umedalen airfield", "checkpoints": [ … ] }
  }
}
```

- **`day`** is the part of a day it lasts from and to, 0 and 1 being midnight and 0.5 noon. The sky's clock goes at the pace that takes, 40 minutes if `minutes` is left out.
- **`airfield`** is the side's, by its number among the `airfields` of `area.json`, from 0. What has to be held to take it is its middle, between the apron and the barracks.
- **`checkpoints`**, four to eight a side, want to be beside a road, on ground open and level enough for three vehicles, and about as far from the border on both sides.
- **`army`** is the main force and is written as a battle's. The garrisons and the officers come besides, and so do the aircraft, since the airfields have stands for them: `planes` has to be 0. `infantry` is how many guards an airfield has.

### How a front works

- **Rules.** `Battle` holds both: a front has a `Sector` for each place, and `Battle::step_front` takes them. The places are numbered from blue's airfield over blue's checkpoints and red's to red's airfield.
- **The staff** (`director/staff.rs`) is what a front has instead of a battle's orders. Each thing it has going is an `Operation`, with who is on it and how far it has come, and its `Desk` says when the next is due. The platoons, squads, helicopter and ambulance do what they are told by the same code as in a battle.
- **What a side has** is `director/front.rs`, the garrisons `director/garrison.rs` and the aircraft `director/wings.rs`, whose pilots are `bots/airfield.rs`. An officer is a soldier with a `Commander`, sent to the clients as `KIND_COMMANDER`.
- **The air drop** is `director/airdrop.rs`: how far each side's has come (`State`), the ground it goes to (`Zone`) and the squad, a platoon like the others that is out of the game until it is dropped. The pilot flies `Task::Drops` (`bots/airfield.rs`), and `mechanics/airdrop.rs` opens the ramp and lets the load go. A client's `phone` calls it (`PHONE_AIRDROP`), and `front` tells how far it has come (`DROP_*`), where to and the seconds left.
- **The country** (`director/country.rs`) is a grid of 8 m over the whole of it, made at the start, with how hard each cell is to drive over: by how steep it is, its trees, houses and water, and whether a road crosses it. A way is searched for over that and looked over on the grid of [the vehicles](BOTS.md#finding-the-way), both a little each tick, and searched for again round what that finds in the way.
- **Resting.** Many of the 270 bots stand guard or wait where nobody is, so they rest until something comes near ([BOTS.md](BOTS.md#resting)). That is what lets a front have so many.
- **What is told** is `director/calls.rs`: `notice` for what is called out, and in `front` the side's own `orders`, each place's `alarm` and `next`, the attack about to set out ([NETWORKING.md](NETWORKING.md)).
- **The airfield** is one table, `shared::airfield`, in a frame of its own (`Field`). The importer lays the ground and the buildings by it, the pilots taxi by it, the staff parks by it, and both clients draw its paint, lamps and windsock from `fittings` (`render/airfields.ts`, `quest/airfields.rs`). `mechanics/apron.rs` sees to the aircraft.
- **The day** is `shared::day::Day`, which `welcome` tells the clients.

### Trying a front's balance

`a_battle_of_the_armies_alone` plays a front as it does [a battle](#trying-the-balance), and also prints what the staffs did, how the flights went and where vehicles stuck:

```sh
SEED=1 RAGNAROK_WORLD=$PWD/worlds/grubbe-front/world.msgpack cargo test --release -p server -- --ignored --nocapture a_battle_of_the_armies_alone
```

### Not done in a front

People cannot give orders. An airfield cannot be placed in the editor, only written in `area.json`, and its windsock always shows the same wind.

## The backpack

One **Intinor Compact Backpack**, a piece of technological marvel full of valuable electronics and priceless code, for everyone to fight over. There is no round and no end: whoever holds it scores, and everyone else wants it. A top-level `"backpack": { "lat": …, "lon": … }` in `scenario.json` turns it on and says where it starts. It has nothing to do with the triggers and is not reset when the scenario starts again.

### Rules

- **Taking it.** A soldier on foot who walks onto it (within 1.5 m) takes it. No key is needed. Someone in a vehicle cannot pick it up, but a carrier who gets into one keeps it.
- **Carrying it.** The carrier heals 5 health a second, and walks and runs twice as fast on foot. They score a point (a second) for each second they hold it: the scoreboard's **Backpack** column, as m:ss.
- **Losing it.** It falls where the carrier dies, or where they were when they left the game: on the floor under them, indoors too. If there is nowhere to put it (off the world), it goes back to its start. Lying untouched for 60 s away from its start, it goes back too.
- **Being found.** Its six 5G modems give it away. Everyone's minimap, the carrier's included, shows an orange circle with the backpack somewhere inside it, not at its middle. It is 150 m across while it lies about or has just changed hands, and narrows to 20 m over 5 minutes in one carrier's hands. When the backpack nears the circle's edge, a new circle is drawn around it. A circle off the small map shows as an orange pip on its edge, pointing the way.
- **Bots** do not go for it, but they shoot its carrier like anyone else.

### Tuning

Every number is a `BACKPACK_*` constant in `crates/shared/src/consts.rs`: `BACKPACK_SPEED` (2), `BACKPACK_REGEN` (5 hp/s), `BACKPACK_WIDE` and `BACKPACK_NARROW` (150 and 20 m across), `BACKPACK_NARROW_SECONDS` (300), `BACKPACK_REACH` (1.5 m) and `BACKPACK_RETURN_SECONDS` (60). How far off the middle a new circle may be (0.6 of its radius) and how near the edge it is redrawn (0.9) are `OFFSET` and `EDGE` in `crates/server/src/mechanics/backpack.rs`.

### How it works

- **Server.** The `Backpack` mechanic (`crates/server/src/mechanics/backpack.rs`) keeps `World::backpack`, which is `None` without the mode. Lying, the backpack is an entity with `Lying` and `Transform`. Carried, it is a `Carry` component on the carrier, which `Movement` reads for the speed. The mechanic heals and scores the carrier, drops the backpack on a `Died` or on leaving, and draws the circle. Where a carried thing falls and who walks onto it is shared with the deliveries' parcels (`mechanics/carry.rs`). The circle's middle is the backpack's place plus a random offset, so the server never sends where the backpack is. Players near it see it in the snapshot like anything else in range.
- **Wire.** The `backpack` message carries the circle, the carrier and their held seconds. It goes to everyone once a second and whenever the circle moves or the backpack changes hands, and to a joiner. The `carry` component marks the carrier, and `Score` carries `held`.
- **Client.** `BackpackTracker` (`client/src/backpack.ts`) keeps the circle and says when the backpack changes hands. The carrier's own prediction multiplies its speed by `BACKPACK_SPEED` while their `carry` is set, so the speed is predicted, not corrected. The minimap draws the circle (`circleOnSmall` in `client/src/sim/minimap.ts`). `entities/presenters/backpacks.ts` and `render/backpack.ts` draw the backpack lying about, and the soldier's figure wears it.

## Deliveries

A phone full of food orders, for any world with shops and houses. Take one, fetch the bag at the restaurant's door, and run, drive or fly it to the customer's house before it goes cold. Whoever hands it in is paid, and that need not be who took the order: kill a courier, grab their bag and deliver it yourself.

Tick **Delivery jobs** under Streets in the editor's Scenario panel, or put `"deliveries": {}` in `scenario.json`; `{ "jobs": 10 }` sets how many orders the board holds at once (6 without it). A world without a shop, or with fewer than two houses, stops the server at start-up with the counts named.

### Rules

- **The phone.** The orders are the Deliveries app on [the phone](#the-phone): T brings it up there.
- **The board.** Every order is a parcel from a shop (`BUILDING_SHOP`: restaurants, cafés, shops) to a house (a plain house, villa, block of flats, farmhouse or cabin) 150 to 1500 m away, picked at random. The phone lists them nearest restaurant first, with how far the restaurant is, how long the trip is, the pay and the time allowed. The world names no shops or houses, so the client makes up a restaurant and a household for each order from its number, the same for everyone.
- **Taking one.** Tap an order's price to take it off the board. A new one takes its place. You can have one order at a time: one to fetch or a bag on your back. Until you fetch it you can give it back (Cancel), and it goes back on the board.
- **Fetching.** Walk to the restaurant's door (within 3 m, on foot) and the bag goes on your back: a teal cube with a white band. The clock starts.
- **Delivering.** Walk to the house's door with it, on foot. You are paid `20 kr + 60 kr a kilometre` of the shop-to-house distance. That is the full pay within the order's par time, 60 s plus the distance at 5 m/s. After that the pay falls steadily, down to a quarter of it once as long again has gone by, and stays there.
- **Robbing.** A courier who dies drops the bag where they fall, as the backpack falls. Anyone on foot without a bag walks onto it to take it, and can deliver it for the pay. The courier's phone shows the order as lost, pointing at where the bag lies, or at the customer's house once someone has picked it up, which is where the robber is heading. A courier who leaves the game drops their bag the same way, and an order they had not fetched goes back on the board.
- **Spoiling.** A bag left lying for 2 minutes spoils, and the order is over.
- **Finding the way.** The minimap and the phone's map show a teal pin at the restaurant, the house or the lost bag. Off the map, a pip on its edge points the way. A line under the objective says where to go, how far it is, the pay now and the clock.
- **Cash.** The scoreboard (Tab) gets a **Cash** column. Every delivery tells everyone who delivered it and what they earned. A player's cash starts at `STARTING_CASH` (1000), which the [dealers](#vehicle-dealers) take.
- **Bots** do not deliver, but they shoot couriers like anyone else.

### Tuning

Every number is a `DELIVERY_*` constant in `crates/shared/src/consts.rs`: `DELIVERY_BASE` (20) and `DELIVERY_PER_KM` (60), `DELIVERY_PAR_GRACE` (60 s) and `DELIVERY_PAR_SPEED` (5 m/s), `DELIVERY_FLOOR` (0.25), `DELIVERY_MIN_DISTANCE` and `DELIVERY_MAX_DISTANCE` (150 and 1500 m), `DELIVERY_REACH` and `DELIVERY_REACH_Y` (3 and 2.5 m), `DELIVERY_SPOIL_SECONDS` (120) and `DELIVERY_JOBS` (6).

### How it works

- **Server.** The `Deliveries` mechanic (`crates/server/src/mechanics/deliveries.rs`) keeps `World::deliveries`, which is `None` without the mode.
  - `DeliveryState::from_map` collects every shop's and house's door at start-up: the middle of the first door (not a gate) among the building's openings (`shared::windows::openings_of`, the openings both clients draw), on its sill.
  - Each `Job` has its two doors, its pay and par time, its courier and where its parcel is (`Whereabouts`: at the shop, carried, or lying).
  - Carried, a parcel is a `Parcel` component on the carrier. Lying, it is an entity with `LyingParcel` and `Transform`, replicated as `KIND_PARCEL`.
  - Taps on the phone come as `Command::Phone` and go to `deliveries::act`.
- **Wire.**
  - `phone` (from the client) is a tap: `PHONE_ACCEPT` or `PHONE_CANCEL` and the job. It goes down the client's signalling stream, so it is never lost.
  - `jobs` is one player's phone: the board and their own jobs (`JOB_FETCH`, `JOB_CARRY` or `JOB_LOST`, where to go, the pay now and the clock). It is sent to everyone when the board changes, to a player when their own jobs change, once a second while they have one, and to a joiner.
  - `delivered` goes to everyone: who handed in which job, whose it was, the pay and their cash in all. It is sent before the phones, so a job gone from a phone is known to be delivered, not spoiled.
  - `Score` carries `cash`, and the `carry` component's `CARRY_PARCEL` bit puts the bag on a soldier's back.
- **Client.**
  - `DeliveryTracker` (`client/src/deliveries.ts`) keeps the phone, names the shops and households, and says what changed.
  - The Deliveries app (`client/src/phone/jobsapp.ts`) is the board on the phone. Its taps go to `game.phone`.
  - `hud/map.ts` draws the pin (`MapMarks.target`), and `hud/panels.ts` draws the job's line (`deliveryLine`) and the Cash column.
  - `render/parcel.ts` builds the bag, worn and lying (`entities/presenters/parcels.ts`, with the backpack's bob and ring).

### Not done

Real street addresses and restaurant names from OpenStreetMap (`addr:street`, `addr:housenumber`, `name`), a fence for stolen bags, a share for whoever escorts a courier, bots that deliver, and achievements.

## The phone

The soldier carries a phone, held in both hands in front of the eyes when raised. Its screen has three apps:

- **Map:** the world's map, from tiles sharp down to the paving stones.
- **Deliveries:** the board of food orders ([Deliveries](#deliveries)).
- **Dealer:** the vehicles a dealer sells and what they cost ([Vehicle dealers](#vehicle-dealers)).

### Using it

- **M** brings it up on the Map, **T** on the Deliveries. The same key again puts it away, and the other key switches app. **E** by a dealer's carport, with nothing else to hand, brings it up on the Dealer app. The tabs along the bottom of the screen switch app too.
- While it is up the mouse is free, as holding Alt is in some games. WASD, run, jump and crouch still work, so you can walk while you read. Nothing fires, because both hands are on the phone.
- **Click on the screen** to tap. **Drag** pans the map or scrolls the list, and **the wheel** over the screen zooms the map or scrolls the list. The map's **+** and **−** zoom, and **◎** makes the map follow you again after a drag.
- **Click off the phone** to put it away and take the mouse back. **Esc** puts it away and pauses.
- It is used on foot or from a passenger's seat, alive. Taking a driver's or gunner's seat, or dying, puts it away.
- On a touch screen the **PHONE** chip brings it up on the Map, and a tap on the screen is a tap on the phone.
- The view goes first person while it is up. Other players see nothing different.

### The map

- The Map app and the minimap draw the importer's map tiles (`maptiles/`, [WORLD.md](WORLD.md#map-tiles)): each fetches the few squares it shows, at the level its zoom needs (`client/src/hud/maptiles.ts`).
- The map opens on about 800 m across. Its zoom runs from about 8 km to 130 m across, in ten steps of about 1.6 times.
- It shows what the minimap does: your arrow, the blips, the backpack's circle, the delivery pin (with a pip on the edge when off the screen), the dealers and your golf ball or disc, and in [a battle](#on-screen) its places by name with your side's orders. It also has a scale bar, north, and along the top the line of the delivery in hand. At [the front](#the-air-drop) the button that calls the air drop is at the bottom right.

### How it works

- **The model.** `HeldPhoneView` (`client/src/render/heldphone.ts`) is a dark slab in two gloved hands: `held` meshes in a group that follows the camera ([RENDERING.md](RENDERING.md)).
  - It is built at life size and drawn 2.6 times as large and as far off. That is the same picture, but kept beyond the camera's near plane of 0.25 m, which a phone at reading distance is not.
  - The screen is a 540 × 1080 canvas texture, unlit, because a screen lights itself.
- **Redrawing.** The screen is redrawn when something changed: an app, a tap, a pan or zoom, or a map tile arriving. It is redrawn every frame during a drag, and otherwise every `heldPhoneMs` (125 ms, or 250 ms on low quality), so the marks move. With the phone down it costs nothing; up and redrawn every frame it costs under a tenth of a millisecond of GPU.
- **The screen.** `PhoneScreen` (`client/src/phone/screen.ts`) draws the status bar, the app in front and the tabs. Each draw returns the places a tap lands (`Region`). A press and release within 14 px is a tap on the region under it; more is a drag. The apps are `MapApp` (`phone/mapapp.ts`), `JobsApp` (`phone/jobsapp.ts`) and the Dealer app (`phone/dealerapp.ts`).
- **Tapping.** Each frame, `HeldPhoneView.follow` projects the screen's four corners onto the page. `PhonePointer` (`phone/pointer.ts`) turns a pointer on the page into the screen's own pixels by the inverse of the projective map those corners make (`phone/homography.ts`), and hands it to `PhoneScreen`. With the phone up, a click on the canvas does not take the pointer lock.
- **Input.** `InputController.phone` is the app shown, or null. `togglePhone(app)` is M and T, `putPhoneAway()` is a click off it, and `dropPhone()` is dying or a seat that cannot use it. With the phone up, `locked` stays true, so the game neither pauses nor stops reading the keys.

## Vehicle dealers

Some stores sell vehicles. A dealer is an OpenStreetMap store, those with the biggest car parks chosen first. The importer gives it a carport of the game's own against the store's wall that faces the car park, or against its front where it has no car park. A soldier standing at the carport opens the phone's **Dealer** app and pays for a vehicle from their cash. The vehicle stands ready under the carport's roof, facing out onto the car park; a helicopter is set down on the car park in front of the carport instead. There are about one or two dealers to a square kilometre in town, fewer in the country, and none where there are no stores.

### Buying

- Stand within `DEALER_REACH` (25 m) of a carport's mouth, on foot. The hint reads **E: buy a vehicle** when nothing else is in reach (`client/src/prompt.ts`). **E** then brings the phone up on the Dealer app.
- A player joins with `STARTING_CASH` (1000), enough for a car or even a helicopter before their first delivery. Bots, civilians and the police have none.
- The app lists everything a dealer sells, `DEALER_KINDS`, with its price, `DEALER_PRICES`. The prices are set against what deliveries pay (about 20 to 110 each):

  | Price | Vehicles |
  |---|---|
  | 20–80 | snowracer, golf cart, EPA tractor, snowmobile |
  | 120–200 | the period saloons and estates, Transporter |
  | 250–450 | jeep, roadster, sports car, police car, ambulance, bus |
  | 400–700 | RG-32, Pak, mortar, Pbv |
  | 900–1000 | AMV, air ambulance, helicopter |
  | 1200–1500 | Strf 90, T-55, Strv |

- A price button is grey away from a dealer and when the cash falls short. Away from a dealer, the app says how far the nearest is. The map and the minimap mark each dealer with a white car on blue.
- A dealer sells no planes, no walkers (the walker, the hen and Tupp), no boats or submarine, and not the Titan. Drones and missiles are not for sale either.
- Tapping a price sends `Phone { action: PHONE_ORDER, job: kind }`. When the server takes the order, it sends `Ordered` to everyone: the buyer's cash goes down on the scoreboard, the buyer is told that the vehicle is ready, and that carport's roller door rolls up for a few seconds.
- There is no limit for each player. An order is refused, and nothing is paid, when the buyer is dead, seated, on a lift, or not within reach of a dealer; the kind is not sold, or the cash is short; the world already has `MAX_VEHICLES`; another vehicle still stands within 7 m of where the new one would go; or the new one would not fit there (`Physics::car_fits`). A carport holds one vehicle at a time, so drive the last one out first.
- A bought vehicle is like any other while it lasts, but it is `Bought`. Once it has burnt out or fallen out of the world, it is gone for good, not put back as new as a placed vehicle is at its home (`mechanics::vehicles`).

### Selling

- Drive a vehicle forwards in under a carport and up to its roller door. The door rolls up as you come under the roof. When the vehicle's nose is within `DEALER_SELL_REACH` (1 m) of the door, heading for it within 45° (`shared::dealer::driven_in`), the dealer takes it. Backed in, nose out, it is not taken, so a vehicle just bought, which stands facing out, is never sold straight back.
- The dealer buys only kinds it sells. It pays the driver the price over `DEALER_RESALE_DIVISOR` (a sixth), times the share of its health left (`resale`). A car at half its health fetches a twelfth.
- Only from a player the police are not after: a driver with wanted stars is told "The dealer won't buy from someone the police are after", once each time they drive in, and keeps the vehicle. Lose the stars first, at a car wash ([VEHICLES.md](VEHICLES.md)) or by hiding.
- Only a person at the wheel sells. A bot driving in sells nothing.
- Everyone aboard is set down at once. Then the vehicle goes: one placed in the world goes back to its home, as new, so the world keeps its vehicles; one `Bought` is gone for good; one taken from the traffic (`Abandoned`) or from a bus line (`Strayed`) is taken away, as it would be once left empty anyway (the traffic and the bus lines already replaced it when it was taken).
- The server sends `Sold` to everyone: the seller's cash goes up on the scoreboard, they are told what they got, and that carport's door rolls up.
- The `Dealers` mechanic (`crates/server/src/mechanics/dealers.rs`) looks at every vehicle each tick; `order` there makes the checks, takes the payment and stands the new vehicle.

### The carport

- Every carport has the same layout in its own frame (`crates/shared/src/dealer.rs`, `Dealer { at, yaw, base }` in `Manifest::dealers`): X runs across its mouth, and +Z points out of the mouth onto the car park. It fills `DEALER_PORT` (8 m clear across, 14 m deep) from the store's wall to its mouth, with `DEALER_PORT_HEIGHT` (5 m) clear under its roof: room for the bus and a tank with its gun. `port` and `heli_spot` say where a bought vehicle stands.
- **What is solid** (`shared::dealer::structure`): a concrete floor, three steel posts down each side, and a flat roof. The server and the client's physics stand colliders of these from the start, as they do a fuel station's (`sim`'s `add_dealers`). The client draws the same parts through the WASM's `dealerParts`, so what is seen is what is hit.
- **What is only drawn** (`client/src/render/dealers.ts`): a blue fascia round the roof; a sign on the roof's front edge with the dealer's name, "NORD BIL", an invented chain like the fuel stations' NORD; lamps under the roof, lit by night; white lines down the floor; and a ribbed roller door in the store's wall, over a dark doorway, which rolls up when a vehicle is bought or sold there.

### Where the dealers come from

`crates/osm-import/src/dealer.rs` chooses them after the world is assembled:

1. **Car parks.** Every surface `amenity=parking` of OpenStreetMap: not underground, multi-storey or on a roof (`assemble::is_surface_parking`, the same test that paves them as asphalt). Each is its outer ring.
2. **Stores.** Every building of the finished tiles whose kind is `BUILDING_SHOP`.
3. **A site for each store** (`site`):
   - A store's score is the area of car park within 30 m of it: across the service road that often runs between a store and its car park.
   - The carport faces the biggest of those car parks when they come to at least `DEALER_MIN_PARKING` (800 m²). A store with less faces the road it stands by. A store by neither takes its longest wall.
   - It needs a wall facing that way, within 60°, at least as long as the carport is wide. The carport's back is set against that wall, opposite the car park's middle (or the middle of the wall), and kept back from the wall's ends.
   - The site is refused when the carport, or 8 m of apron in front of its mouth, covers more than 1 m² of another building or more than a sliver of its own store; when it stands on a main road or any road 6 m wide or more (narrower service roads are a car park's own aisles and drives); within 35 m of a fuel station; or with a corner, its middle or its apron in the water. The next best wall is tried before giving up.
   - The import prints how many stores there were, how many could have a carport, and why the others could not.
4. **Choosing** (`choose`). The sites with the most car park come first, so a store with a big car park wins over its neighbours, and one with none is only chosen where nothing better is near. No dealer stands within `DEALER_APART` (700 m) of one already chosen.
5. **Laying** (`lay`). The ground under each carport is levelled to the middle height of the ground there and eased back into the slope round it, as a fuel station's lot is (`fuel::level`), and paved (`fuel::pave`). The trees on the carport and its apron are taken out. The dealers go into `Manifest::dealers`.

No building is taken out of the tiles: a store whose carport would need a neighbour gone is passed over, so nothing is renumbered after the tiles are built. The synthetic city has one dealer, a store and its car park in block `SYNTHETIC_DEALER`, so the fixture world and SOLO have one.

## Golf

Any world with a golf course in OpenStreetMap can be played. The importer lays out the course: fairways, greens, tees, bunkers, and a flag in every cup. The server keeps a ball waiting on every tee. Pick up a club and play.

### Playing

- **Clubs.** There are two: the **Driver** (`ITEM_DRIVER`) and the **Putter** (`ITEM_PUTTER`). They are hotbar items like any other: lay them out in the editor (`area.json` `items`, beside hole 1's tee is a good place), or start with them in a loadout.
- **The golf cart** (`KIND_GOLF_CART`) seats two side by side, the driver on the left. It is electric and slow, topping out at 12 m/s, and too slow to skim water, so it sinks and wades. Its tuning is `crates/shared/src/vehicles/golf_cart.rs`, and its model is `build_golf_cart` in `tools/vehicles/build_car.py`.
- **Swinging.** Stand still with a club and you take your stance over the ball: side-on, with the target (where you aim) on your left and the ball by your right foot. A swing takes three clicks on the meter over the hotbar:
  1. **Press fire and hold it.** The power fills the bar, reaching a full swing in 1.2 s. Held on, it runs into the red **overswing**, up to 110%, and lets go by itself at the top.
  2. **Let go** to set the power. The club is at the top of the backswing.
  3. **A marker runs back across the bar** to the line near its left end (a full bar in 0.9 s), and the club starts down. **Press fire again on the line.** The zones around the line say what you get:
     - **White** (±1 frame) is pure: dead straight.
     - **Green** is a draw (early) or a fade (late): a gentle curve left or right.
     - **Amber** is a hook (early) or a slice (late): a hard curve, fully bent 7 frames off.
     - **Red** (more than 9 frames off, or never pressed) is a mishit, topped. It leaves low, with 40% of the power, and curves hard: smothered left if early, right if never pressed or late.
  - **Curving on purpose.** Click a little before the line to draw the ball round something on the left, or a little after to fade it right.
  - **Overswinging.** It goes further, but any curve is doubled and the ball sprays a little off line by chance.
  - **The putter.** A putt has no flight to curve in, so mistiming it pulls the putt left or pushes it right instead, by up to 0.1 rad.
  - Letting go strikes the nearest ball within 1.6 m of your feet that is not behind you, and sends it the way you aim. After a strike the meter rests for 1 s.
- **The driver** sends the ball at up to 70 m/s, 12° up. With aim held it pitches it high (43°), so it stops soon after it lands. **The putter** rolls it along the ground at up to 6 m/s.
- **The ball** flies, bounces and rolls. It rolls fastest on a green, then on a fairway or tee, slowly in the rough, and hardly at all in a bunker. It stops where the slope cannot carry it on. In open water it is gone.
- **The ball camera.** After a drive, the view leaves you once the follow-through is done. It follows the ball from behind and a little above, until the ball has lain still for 1.5 s, and then eases back to you. To come back sooner, move or start another swing (`client/src/render/ballcam.ts`).
- **Finding your ball.** The ball you last struck is a white dot on the minimap and the phone's map, kept on the map's edge when it is beyond it, until it is holed or lost.
- **Holing out.** A ball rolling slowly over the cup drops in. Everyone is told who holed it and, for a ball played from that hole's tee, in how many strokes against the par where OSM has one: *"Ada holed out on 7 in 2 strokes (par 3): a birdie"*. Strokes are counted on the ball. Whoever hits someone else's ball starts their own count, of no hole.
- **Balls.** A tee with no ball near it gets a new one every 2 s. A struck ball lasts 5 minutes after its last stroke. At most 32 are out at once.

### The course

`osm-import` takes `golf=*` ways and `golf=pin` nodes from the world's one OpenStreetMap read (`crates/osm-import/src/osm_golf.rs`; [WORLD.md](WORLD.md#openstreetmap)).

- **Surfaces.** `golf=fairway`, `driving_range`, `green`, `tee` and `bunker` become the covers `COVER_GOLF_FAIRWAY`, `COVER_GOLF_GREEN`, `COVER_GOLF_TEE` and `COVER_GOLF_BUNKER`. They are painted over the park and kept clear of trees, rocks and bushes. An orienteering map does not cut them away.
- **Holes.** Each `golf=hole` line is played from where it starts to a cup on the green it ends on (or the nearest green within 40 m). The cup is at the green's `golf=pin` if it has one, else in the green's middle. Holes take their `ref` and `par`. Holes without a `ref` take the lowest free numbers, so their numbering is OSM's order, not the course's.
- **Flags.** Each cup gets a flagstick, `TREE_FLAG`, which is never solid.
- **`golf.json`.** The holes (tee and cup) and the surfaces' outlines, in world metres, are written beside `world.msgpack`. The server reads it at start for the cups, the tees and how the ball rolls. Holes outside the world's tiles are left out. `scripts/deploy.sh` ships it with the world.

### Tuning

The numbers are `GOLF_*` constants in `crates/shared/src/consts.rs`. Run `UPDATE_PARITY=1 cargo test -p shared` after changing the meter. They cover the ball (its gravity, half the game's, which is twice the earth's; its bounce and skid; the rolling friction per surface), the clubs (each club's speed and loft, and the reach), the meter in input frames (the charge, the overswing, the marker's return, and the pure, curve and miss windows; the mishit's power, how hard spin bends a ball, `GOLF_SPIN`, and the putter's pull), and the cup (its radius and drop speed). The tee and strike details (`TEE_EVERY`, `REACH_ANGLE`, `SPRAY`, `START_LINE`, `TOPPED`) are in `crates/server/src/mechanics/golf.rs`. The animation's timing is in `client/src/render/golfclub.ts`.

### How it works

- **The meter.** `shared::golf::Meter` is a small state machine (idle, charging, returning, resting) stepped once per input frame, and its `Strike` holds power, curve and mishit. The server steps it in `Hands::golf`, only on a frame with a new `seq`; the client steps its mirror (`client/src/sim/golf.ts`) on each frame it sends. So the bar on screen is exactly what the server scores, whatever the latency, and a frame the jitter buffer repeats for a late one (fire stripped) cannot let go of a swing. `parity.spec.ts` replays the server's sample swings (`golfMeter` in `tables.generated.json`) through the mirror. Changing the held item, dying or getting in a seat resets it.
- **Server.** A ball is a projectile, `PROJECTILE_GOLF_BALL`, with `Rolls` (`step_rolling` in `projectiles.rs`) and a `Card` (the hole it was set on and its strokes). `Combat`'s item use steps the meter and calls `golf::swing` with the strike. A curved drive gets a `Spin`: in the air it pulls the ball sideways in proportion to its speed, and it is spent on the ground. The `Golf` mechanic lays balls on tees and holes them out.
- **Wire.** Nothing of the meter is sent. A swing is a shot event of `WEAPON_GOLF` at the club head, and a ball dropping in is `WEAPON_CUP`. A holed ball is announced as a `Notice` of `NOTICE_SAY`.
- **Animation.** The character model has a `golf_swing` clip (`tools/character/build_character.py`), shared by every stance. It runs from the address, through the backswing to the top (phase 0.4), impact (0.56) and the finish (0.75, held to 0.86), and back to the address. Both arms are reached onto the grip, and the right hand is laid along the shaft, its +Z towards the face; the client hangs the club on that hand as it is (`render/golfclub.ts`). Standing still with a club plays the address. Charging scrubs the backswing by the power, and the marker running back brings the club a little way down. The strike plays the rest: on the local meter's strike for the local player, and on `WEAPON_GOLF` for anyone else, whose backswing is not sent and is played quickly first. `Blender -b -P tools/character/build_character.py -- --preview DIR --only golf` renders the swing face on and down the line.

## Disc golf

Any world with a disc golf course in OpenStreetMap can be played. Umeå has Bräntbergets Diskgolfbana: 18 holes in the forest, half a kilometre from the spawns, with a pair of discs beside hole 1's tee. The importer stands a basket where each is mapped and marks every tee. Pick up a disc, throw from a tee, and play it from where it lies until it is in the chains.

### Playing

- **Discs.** There are two: the **Driver disc** (`ITEM_DISC_DRIVER`, orange) and the **Putter disc** (`ITEM_DISC_PUTTER`, blue). They are hotbar items like any other. A disc is never used up: the one in your hand is the one you throw, every time.
- **Throwing.** A throw is made on golf's swing meter ([Golf](#golf) has the three clicks in full):
  1. **Press fire and hold it** for the power; you turn side-on and reach back. A full throw takes 1.2 s; held on, it runs into the red, up to 110%, and lets go by itself.
  2. **Let go** to set the power.
  3. **Press fire again as the marker crosses the line.** That is the release:
     - **White** is pure: the disc leaves flat.
     - **Early** it leaves tilted to the left, a **hyzer**, and bends left all the way. **Late** it leaves tilted to the right, an **anhyzer**, and bends right.
     - **Red** (far off, or never pressed) is a mishit, an early release or a griplock: the disc wobbles, with 40% of the power, and drops short.
  - **Aim held** throws it high: over something, at the cost of distance.
  - **Overswinging** goes further, doubles any bend, and sprays the disc a little off line by chance.
- **The arc.** With a disc in hand a ribbon shows where a full, pure throw would fly from where you stand, with a ring where it would come to lie. It is the server's own flight, run in the browser, so trees and slopes are in it. Your throw differs from it by your power and your release.
- **How a disc flies.** It is a wing: the faster it goes the more of its weight the air carries, so it flies flat and far, then drops as it slows. The **driver** leaves at up to 24 m/s and goes about 90 m; thrown hard it turns a little right, and it always fades left at the end, so a pure drive lands some 4 m left of its line. The **putter** leaves at up to 14 m/s, goes about 24 m and flies all but straight. A disc skids a little where it lands and lies still. Off a tree or a wall it drops. In open water it is gone.
- **Where it lies.** The disc stays where it lands, and your next throw is made from there: stand within 2 m of it and throw, with either disc. Throws are counted from the tee until it is in a basket. A throw made anywhere else is a new disc: your old one is taken away, and a hole starts if you stand within 3 m of a tee (otherwise it is a practice throw). You have one disc out at a time.
- **Hitting someone.** A disc that hits someone hurts them by how hard it was going: 35, a revolver round's, at a driver's full speed, and in proportion below, so a putt stings. At 15 m/s or more it also knocks them off their feet ([SOLDIER.md](SOLDIER.md)). The disc drops where it hit them, and hits nobody else on that throw. Your own side is spared, as from any weapon, and you cannot hit yourself.
- **The trees.** Nothing is cleared for the course. The trees within 12 m of a hole's line are solid, so a disc meets their trunks (up to where the crown starts) and the forest is in play.
- **The basket.** A disc into the chains at up to 18 m/s drops into the tray, and one landing in the tray is in all the same. Everyone is told who holed out and, for a disc played from that hole's tee, in how many throws against the par: *"Ada holed out on 7 in 2 throws (par 3): a birdie"*; one throw is *an ace*. Faster than that, the disc goes through the chains, loses most of its speed and falls, and cannot be caught again on that throw. A disc in a basket is taken out after 10 s.
- **The chains** swing and ring when a disc meets them. They are ropes of Rapier's soft bodies, simulated in the browser for the four baskets nearest you, and only for show: the server decides the catch, so every player sees the same result.
- **The disc camera.** After a drive the view follows the disc, closer in than it follows a golf ball. Move, or start another throw, to come back sooner.
- **Finding your disc.** The disc you last threw is a dot of its own colour on the minimap and the phone's map, kept on the map's edge when it is beyond it.
- **Tees.** A grey pad lies on every tee, turned towards its basket, with a marked post at its back corner.

### The course

`osm-import` takes `disc_golf=hole` ways and `disc_golf=tee`, `disc_golf=basket` and `leisure=disc_golf_course` nodes from the world's one OpenStreetMap read (`crates/osm-import/src/osm_disc_golf.rs`).

- **Holes.** A hole's line runs from a tee to a basket. Each end is the tee or basket mapped within 10 m of it, or a tee or basket of its own where none is. A course often has a long and a short tee, or two baskets, for one hole, each drawn as its own line: lines that share a tee or a basket are one hole, with every tee and basket of theirs.
- **Numbers and par.** A hole keeps the `ref` and `par` mapped on any of its lines. Holes with no `ref` are numbered as they would be walked: from the course's node to the nearest tee, from that hole's basket to the nearest tee left, and so on (with no course node, from the tee furthest from any basket). A hole with no `par` is a par 3.
- **Baskets.** Each stands in its tile as a tree of kind `TREE_BASKET`: solid, as wide as its tray and up to the tray's floor, and never felled. Anything growing within 1.2 m of a basket or 1.5 m of a tee is taken out. `disc_golf=fairway` and `out_of_bounds` are not read.
- **The manifest.** The holes are `Manifest::disc_golf`: `[number, par, tees, baskets]` each, in centimetres. The server counts throws by them, and the client lays the tee pads from them. Holes with no tee or no basket on the world's tiles are left out.

### How it works

- **Flight** is `crates/shared/src/disc_golf.rs`: `release` (the throw out of the hand), `step` (lift by the square of the speed along the ground, drag, the turn and the fade, the skid and the rest, and falling off what it meets), `path` (the whole flight, for the arc) and `chains_meet` (a step through the drum between a basket's tray and its band). The world is a ray cast handed in, so the server steps discs with it (`projectiles::Glides`, `step_gliding`) and the client's WASM draws the arc with it (`ClientSim::discPath`).
- **The mechanic** is `crates/server/src/mechanics/disc_golf.rs`. `throw` is called by `Combat`'s item use when the meter strikes, as `golf::swing` is, on the same meter (`Hands::golf`). The disc is a projectile (`PROJECTILE_DISC_DRIVER`, `PROJECTILE_DISC_PUTTER`) with a `Card`: its hole, its throws, where it was a tick ago, and whether the chains have let it through. `DiscGolf::on_tick` sees who each disc hit on its way (`life::first_hurtbox_hit` along the tick's step, then `damage_entity` as `WEAPON_DISC` and `Physics::knock_down`) and catches discs, and a leaver's disc goes with them.
- **Shot events.** `WEAPON_DISC`: `shooter` threw, from `x, y, z`, along `yaw` and `dip`. `WEAPON_BASKET`: a disc met the chains whose middle is at `x, y, z`, flying along `yaw` and `dip`, caught or not.
- **The client.** `render/disc.ts` builds the disc and works out its tilt from how its velocity turns (nothing but its place and velocity is replicated). `render/baskets.ts` draws baskets and tees. `sim/chains.ts` chooses which baskets' chains are simulated and what strikes them; `crates/sim/src/chains.rs` is their physics, a small Rapier world of its own; `render/chains.ts` draws the links, writing them only in a frame where something moved.
- **Animation.** The character model has a `disc_throw` clip: a backhand, side-on with the right shoulder to the target, on the golf swing's phases, so the client scrubs it the same way: the reach back by the power, the pull to the release on the strike. The disc hangs on the right hand and leaves it at the release. Another player's throw is played from the top, on `WEAPON_DISC`.
- **Tuning.** The numbers are the `DISC_*` and `BASKET_*` constants in `crates/shared/src/consts.rs`. The flight's are measured by the tests in `crates/shared/src/disc_golf/tests.rs` (how far a drive and a putt go, how far a hyzer bends), which print what they measure with `--nocapture`.

## Zombies

At night, hordes of zombies rise in a world's zombie areas and shamble after the living. A zombie is a soldier's body with empty hands and no mind but hunger. What a round does to one goes by where it lands, as for a soldier ([SOLDIER.md](SOLDIER.md#body-parts)). None passes out.

### Setting it up

A `zombies` block in `scenario.json` turns them on. It names the scenario's areas they rise in:

```json
{
  "areas": { "woods": { "lat": 63.6572512, "lon": 20.1312598, "radius": 80 } },
  "zombies": { "areas": ["woods"], "max": 30, "horde": 6, "every": 45, "day": false }
}
```

| Field | Default | What |
|---|---|---|
| `areas` | (required) | The areas they rise in, by name. Each horde rises in one of them, picked at random. |
| `max` | 30 | The most zombies up at once. `MAX_ZOMBIES` (96) caps every room whatever this says. |
| `horde` | 6 | How many rise together. |
| `every` | 45 | Seconds between hordes. |
| `day` | false | Whether they rise by day as well. Without it, those still up at dawn fall where they stand, a couple per tick. |

The editor's Scenario panel has a **Zombies** section: a switch, the areas they rise in, the most up at once, the horde size, seconds between hordes, and whether they rise by day too. Zombie areas are drawn on the map in green with a dashed edge. Renaming an area renames it for the zombies, and an area they use cannot be removed.

"Night" is the clock the sky and the bots run on (`bots::senses::darkness`, darker than 0.5). A horde rises at a spot in the area on open ground and at least 35 m from anyone living. Its zombies come up within 4 m of that spot. When no spot is clear, that horde is skipped.

### Rising from the grave

A horde does not come up all at once. Its first zombie comes up straight away, and the rest one by one over the next `ZOMBIE_RISE_STAGGER` (10 s), each at a random moment of its own (`crates/server/src/scenario/horde.rs` keeps the graves still to open in `Progress::graves`). Graves still to open count towards `max`, and at dawn or when the scenario ends they are filled in.

Each zombie then takes `ZOMBIE_RISE_TICKS` (6 s) to climb out (`Zombie::rising`). Meanwhile it stands where it is: it smells, hears and claws at nothing, and does not walk. It can be shot all the same, and one hurt while climbing still turns on whoever hurt it once it is out. Its body is a soldier's standing capsule from the start, so a shot at the air where its chest will be hits it.

The snapshot shows it in `STANCE_RISE` for as long as it climbs. The client plays `zombie_rise` over the same 6 s from when it first sees that stance, and drops into the zombie's own clips when the stance ends. The clip carries the body down into the ground and the ground hides what is still buried: the right hand punches up through the soil and claws at the air, then the left, the head breaks the surface, it plants both hands and hauls itself out, slips back, heaves again, gets a knee up onto the ground and stands, shaking with the effort the whole way. No contact shadow or splashes are drawn while it climbs.

### How a zombie behaves

`crates/server/src/mechanics/zombies.rs`. A zombie is a `Player` with a `Zombie` mind, on `TEAM_ZOMBIES`. Like a bot, its input is written each tick, so walking, falling, wounds, knockdown and ragdolls need nothing new.

- **Smell.** About four times a second it picks the nearest living soldier on foot within `ZOMBIE_SMELL_RANGE` (80 m). It needs no line of sight. Someone in a vehicle is out of its reach and of no interest.
- **Walking.** It walks the way `navigation` finds, as bots do (`bots::follow`), and keeps apart from the rest of its horde (`bots::push`). To a goal further off than `SEARCH_WITHIN` (60 m) it looks for no way and heads straight for it, round what is in front of it: a search reaches about 40 m, so one for a blast heard 150 m off would find nothing at full cost, for every zombie that heard it (`horde_tick_cost` in `zombies/tests.rs` measures a horde drawn to blasts). Each zombie has a shambling pace of its own (`ZOMBIE_PACE`). Within `ZOMBIE_LUNGE` (5 m) it lunges at full walking pace. One in `ZOMBIE_RUNNER_ONE_IN` (8) runs.
- **Claw.** Within `ZOMBIE_CLAW_REACH` (1.4 m), facing its prey, it reaches back for `ZOMBIE_CLAW_WINDUP` ticks and then strikes for `ZOMBIE_CLAW_DAMAGE` (22). The blow only lands if the prey is still within reach plus 0.4 m, so stepping back as it winds up is not quite enough. After the blow it recovers for `ZOMBIE_CLAW_RECOVER` ticks.
- **Noise.** With nobody to smell, it goes to the nearest gunshot or blast it heard (the same `Noise` the bots and deer hear).
- **Being hurt.** A zombie that is hurt turns on whoever hurt it.
- **Its own side.** Zombies never hurt each other. Bots are on another team, so bots and zombies fight.

The scenario (`scenario/horde.rs`) keeps a list of its zombies. A dead one lies as long as any body does, and then it leaves, as a squad member that does not respawn leaves. When the scenario starts again, they are all removed.

### On the wire

- `kind` is `KIND_ZOMBIE` instead of `KIND_SOLDIER` for a zombie on foot. Everything else about it is a soldier's: `struck`, stance and so on.
- Bit 7 of `flags`, the rooster's crowing bit, is `FLAG_CLAWING` for a zombie: it is set from the start of the wind-up to the blow.
- A claw's harm is `WEAPON_CLAW`.
- A zombie's profile is on team `TEAM_ZOMBIES` (255) and marked as a bot. The client keeps zombies off the scoreboard and leaves their deaths out of the kill feed. Their kills are shown.

### On the client

- **Look.** `Soldiers` (`entities/presenters/people.ts`) draws a zombie with the soldier's model, in rags (`looks::figure`'s zombie rags), the skin and boots tinted grey-green. A zombie keeps its rags whatever colour its profile names.
- **Clips.** `tools/character/build_character.py` makes four:
  - `zombie_idle`: the animation library's `Zombie_Idle_Loop` ([PEOPLE.md](PEOPLE.md)), deeply hunched and swaying, arms hanging.
  - `zombie_walk`: the library's `Zombie_Walk_Fwd_Loop`, a hunched lurch with the arms dangling. Zombies walk at 1.7 to 3 m/s, so it plays two to three and a half times over its own pace (`ZOMBIE_WALK_SPEED`).
  - `zombie_claw`: the right arm up and back, then raked down across the front.
  - `zombie_rise`: once, out of the grave. Its preview shots draw the ground as a slab (`--only zombie_rise`).

  The gait (`client_core::figure::gait`, `zombie_targets`) gives them the weight the stance's idle, walk and run clips would have had. The claw plays out once over `ZOMBIE_CLAW_TIME` each time the flag comes on. Crawling, falling, dying and getting up are the soldier's own clips.
- **Sound.** `ZombieVoices` (`client/src/zombievoices.ts`) makes each zombie groan every 4 to 11 seconds, each at a pitch of its own, and growl as each claw starts. `VehicleSounds.groan` and `claw` synthesise them (a wavering sawtooth through an "uh" formant, with a breathy rasp), placed in the world like every other sound ([AUDIO.md](AUDIO.md)).

### Not done

- Zombies do not climb, break doors or go after people in vehicles.
- A client that first sees a zombie halfway out of the ground plays the climb from the start, and it snaps up when the server says it is out. No soil is thrown up as it climbs.

## Winter and skiing

A world is a winter one when its `area.json` says `"theme": "winter"`. In the map editor's World panel that is the **Snow world** switch, with **Groom forest paths** under it (`groomed_paths`). Save, then generate the world again to apply it. Turning the switch off writes no theme at all. The importer copies the theme into `Manifest::theme`, so the client and server both know.

### The world

- **Snow** is drawn in the shader (`MAT_SNOW`): what faces up turns white, so steep ground and walls stay bare. It covers terrain and buildings. Trees have their own version in `render/trees.ts`, broken into clumps by noise.
- **Ice** is not a sim feature. `osm_import::winter::freeze` raises the ground to 3 cm under the water surface, so the lake is flat ground to physics, and the client still draws the surface, in its frozen colours (`freezeWater` in `render/water.ts`).
- **Open water.** `"open_water": true` in `area.json` (the editor's **Open water** box under the snow switch) skips the freeze: the lakes and the sea stay water, with waves, so boats and submarines sail and soldiers swim. It is carried in `Manifest::open_water`; `Manifest::frozen()` (and `frozen()` in `client/src/world.ts`) is what the physics' `Waters` and the client's ice and calm read, not the theme alone.
- **Ski tracks** are `Tile::ski`: `piste:type=nordic` ways and `route=ski` relations, from the world's one OpenStreetMap read (`crates/osm-import/src/osm_ski.rs`). `"groomed_paths": true` in `area.json` grooms forest paths and tracks too, for places OSM maps few ski tracks.
- `render/season.ts` holds the one flag everything picks colours by. Both the main thread and the tile worker set it before the first tile.
- **Sound.** Everything off the ploughed roads is heard as snow, and frozen water as ice ([AUDIO.md](AUDIO.md#the-ground)).

### Skiing

Skis are a switch, like the headlamp, and not an item: K (`BUTTON_SKIS`) puts them on or takes them off, nearly still (`SKI_CLIP_SPEED`), in a winter world only. `Movement` does it, so the key does nothing elsewhere. They stay on when you change weapon. Worn skis replicate through `carry`, a mask of `CARRY_*`.

**Guns and poles.** A gun in hand (`items::fills_hands`: guns, launchers, the flare gun) leaves no hand for the poles, so they are stowed and only the legs push: a skate kick at `SKI_KICK_POWER`, a third of the poles, with nothing added by run. The herringbone still climbs. X slings what is in hand (the input's `slot` is `SLOT_NONE`) and the poles come back; X again or picking a slot brings it back. The tick's `armed` goes through `step_character` beside `speed_scale`, from the same hotbar lookup on both sides.

On skis, all speed is in `Character::knock`, so ragdolls launch at the skier's speed. `ski_step` (`crates/shared/src/ski.rs`) adds gravity along the slope, friction (lower on a track), drag and the push of the poles, and turns the velocity towards the skis as far as they grip. The constants are `SKI_*` in `consts.rs`.

| Input | On skis |
|---|---|
| K | Skis on or off |
| X | Sling the gun or take it back: poles or gun |
| W | Push with the poles; with a gun in hand a weak skate kick |
| Shift + W | Pole hard: a strong extra push that fades away at `SKI_BOOST_TOP` (43 km/h), for stamina. Nothing extra with a gun in hand |
| S | Snowplough: brakes, and holds a tighter turn |
| Crouch | Tuck: half the drag, no pushing; it pays only once the speed is up |
| A / D | Turn the skis 45° from the look |
| Aim | Coast straight, no steering, no push |
| Jump | A smaller jump |

**Climbing.** Steeper than 12° along the skis a push turns into a herringbone (the Swedish *saxning*): each step gets the skier up at a steady pace, slower the steeper it is, up to 30° at a walk and 42° with run held, which costs stamina. Past that, or winded, nothing holds and they slip back. On screen the skis splay into a V and lie on the hill, while the body stays up over them.

**Falls** are found inside the sim step, so they are predicted, and do no damage unless the slope is met [as hard as a fall from over 6 m](SOLDIER.md#hitting-the-ground): skis too far across the direction of travel for 0.2 s at speed (speed × angle over `SKI_EDGE`), a landing harder than `SKI_LANDING`, a landing with the skis over 30° off the direction of travel (`bad_landing`), or being stopped short by something.

**In the air.** A skier leaves the ground when it falls away faster than the legs can follow (`over_crest`): the climb rate at their speed drops by `SKI_CREST_DROP` over a look `SKI_CREST_LOOK` ahead, felt by a second ray from `SKI_CREST_SPEED` up. So a bump throws the fast and not the slow, with the climb it gave them, and a jump on the way up a crest adds to it. Gravity on a skier in the air is the lighter `SKI_AIR_GRAVITY`, and drag still acts, less in a tuck.

**Grooves.** A track has two (`SKI_GROOVE_OFFSET` either side of its centre line), and they hold skis: while both where the skis point and how they are going lie within 28° of one, the velocity follows it, round its bends too, a pull draws the skier on to its line, no edge can catch, and it is the fastest going there is. Looking further off or strafing lifts them out, and crossing at an angle never drops them in. Being in a groove is worked out each tick from position and velocity, so there is nothing to send. While aiming, only how they are going counts.

The slope comes from a ray straight down, as `terrain_below` does it. It is nudged off the skier (`SKI_RAY_NUDGE` in `crates/sim`), because one exactly on a ground grid line can miss the heightfield.

### On screen

Clips `ski_*` (poles) and, per stance, `armed_*` (the stance's grip on the same legs, chest kept up so the gun stays level) are baked in `tools/character/build_character.py`, and the gait (`client_core::figure::gait`) picks them from speed, slope and crouch, so nothing extra is sent. With a gun the legs and skis go the way of travel and the torso carries the gun to the look, up to `SKI_TWIST`; past that the legs turn too. Other players' poles or gun follow from the held item, which is already sent.

Skis and poles are meshes under the foot and hand bones (`render/skigear.ts`), the skis turned each frame to lie flat. A pole keeps its tip on the snow through the push, the hand coming down over it tipping it back, then swings back off the snow and round to the plant (`poleLift` in `render/character.ts`). Grooves and spray are in `render/skitracks.ts`, client only. Snowfall has its own particle pool (`render/snowfall.ts`).

### The headlamp

L switches it, for every soldier in every world: the server keeps it (`Player::lamp`) and shows it in `carry` (`CARRY_LAMP`). The browser's `Headlamp` (`render/headlamp.ts`) takes the lamp's place and direction off the head bone each frame, so it goes with every nod, stride and tumble. It is a spot light through `PointLights`, like a car's headlights, so it lights what it falls on and casts no shadows. It does little by day and comes up at dusk (`nightAt`). Riders wear it but do not cast its light.
