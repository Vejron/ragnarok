# Accounts and statistics

Anyone can play without signing in. A player who signs in with Google on the settings page has their
statistics kept from match to match:

- kills, by what was killed: players, bots, police, medics, civilians, zombies and animals;
- vehicles destroyed, by kind;
- trees felled;
- kills by weapon;
- deaths, headshots, road kills;
- the longest run of kills in one life;
- time played;
- their battles ([GAME-MODES.md](GAME-MODES.md#the-battle)): how many, how many won, all the merit they
  have earned and the most in one, which the highest rank shown follows from, points taken and assists.

Signed-in players keep the name they choose in Settings. Their Google name and address are never
stored or shown.

## What it costs

Nothing while the game runs:

- **Nothing on the wire.** No message or replicated component carries statistics. The game page does
  not load Google's script and never asks for statistics; it only adds the session token to the URL
  it joins with.
- **Google is asked once, at sign-in.** The server checks Google's ID token against Google's
  published keys, which it fetches and keeps for as long as Google's answer allows, and answers with
  a session token of its own.
- **Joining checks one HMAC.** The session (`Transport::handle` in `crates/server/src/session.rs`)
  checks the token and reads the player's statistics file, both in the session's own task, before
  the game hears of the player.
- **Counting reads events that already exist.** The `Statistics` mechanic
  (`crates/server/src/mechanics/stats.rs`) reads the tick's `Died` and `Damaged` events, and does
  nothing more for an event unless the killer or victim has an `Account` component. In a room of
  anonymous players and bots, each event costs one component check.
- **Saving is done by a task of its own.** A player's statistics are handed to the writer every
  5 minutes (`SAVE_EVERY`) while they have changed, and when the player leaves. The writer is a tokio
  task that writes the file; the game loop only puts them on a channel.

## Sign-in

`crates/server/src/accounts.rs` serves the routes, and the settings page's `AccountCard.vue` is the
client side.

1. `GET /auth/config` tells the settings page the OAuth client id (`RAGNAROK_GOOGLE_CLIENT_ID`). When
   no id is set, sign-in is off and the Account card is hidden.
2. Google's button gives the page an ID token. The page `POST`s it to `/auth/google` as
   `{ "credential": … }`. The server checks the token's RS256 signature against Google's keys, its
   audience (our client id), its issuer (`accounts.google.com`) and its expiry.
3. The server answers `{ "token": "<account>.<expires>.<hmac>" }`:
   - the account is the hex SHA-256 of Google's `sub`;
   - the token expires 90 days after it is issued, given in Unix seconds;
   - the HMAC is HMAC-SHA256, with the secret kept in `<data>/secret`, which the server makes on its
     first start.
4. The page stores the token in the profile (`ragnarok.profile` in local storage). The game sends it
   as `account=` on `/transport` ([NETWORKING.md](NETWORKING.md)). A token that does not check out
   lets the player in unsigned. If the settings page gets a 401 for a token, it forgets it, and the
   player signs in again.
5. `GET /stats` with `Authorization: Bearer <token>` answers the statistics: for a player in the
   game now, as they stand there; otherwise, from their file.

In development the server's plain HTTP port (8699) serves these routes, and Vite proxies `/auth` and
`/stats` to it. Google allows `http://localhost` as a JavaScript origin.

## Store

Each account has one JSON file, `<data>/stats/<account>.json`:

- `<data>` is `RAGNAROK_DATA`, by default `data/` in development and `/data` in the container.
- A file is written beside the old one and then renamed over it, so it is always whole.
- The counts are kept under names, never numbers: what was killed (`player`, `bot`, …), the vehicle
  kind's `VehicleDef::name`, and the weapon's name (`weapon_name` in `mechanics/stats.rs`).
- A count that a file does not have is none. A new one can therefore be added to `Stats` without anyone
  losing the others: unlike the game's other files, these cannot be made again.

Deleting the data directory forgets every account and signs everyone out.

## What is counted, and what is not

- **A kill is a `Died` event that credits a signed-in killer.** Killing yourself is credited to
  nobody. What the victim counts as depends on its mind:

  | The victim has | It counts as |
  |---|---|
  | `Officer` | police (checked first, because officers also carry a `Bot` mind) |
  | `Medic` | medic |
  | `Civilian` or `BusDriver` | civilian |
  | `Zombie` | zombie |
  | `Bot` | bot |
  | `Player` and none of the above | player |
  | anything else (deer, stags, hens) | animal |

- **A vehicle destroyed** is a `Damaged` event with `killed` set: the vehicle's last health taken. It
  goes to the attacker, if they are signed in and were not riding in that vehicle. That event fires
  once, whatever destroyed the vehicle: rounds, shells, armour hits, a ram, or the burn-down after
  it. A drone shot down counts as its kind.
- **A tree felled** goes to whoever brought it down: the shooter of a round, or the owner of a blast;
  the driver of a vehicle that drove it down; the pilot of a Titan that punched or stepped on it.
  Events do not say who felled a tree, so `combat::damage_object` is told, and counts it the moment
  the tree falls (`stats::credit`).
- **A battle** counts for everyone signed in who is on a side as it ends, and as won for those of the
  side that won. Leaving before the end leaves it out, but not the merit earned in it. The merit, the
  points taken (the enemy's base among them) and the assists are counted by `battle/merit.rs` as they
  are earned. An assist counts even where it is worth no merit, as with a bot another finishes.
- **The Quest app has no sign-in,** so nothing is counted there.
- **Traffic drivers are not counted.** Civilians and crews who drive the traffic and the emergency
  cars are taken away with a destroyed car, without a `Died` event. They count only as part of the
  vehicle.
- **Two tabs on the same account** each add to the statistics they read when they joined, so the
  last one to save can overwrite the other's counts. This is rare, and it was accepted.
