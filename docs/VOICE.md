# Voice chat

Everyone who sets the same voice channel code hears everyone else on it, all the time, anywhere on the map, at full volume. There is no distance falloff and no limit on who is in range. This replaces the proximity voice that connected you to the players within about 100 m and placed each voice where they stood.

## Using it

- **The code.** On the settings page (`/settings.html`), under your name and colour, type a 4-character code of letters and digits (e.g. `AB12`). It is stored upper case with the rest of the profile. Leave it empty for no voice. It is read when the game connects, so a change takes effect the next time you join.
- **The microphone** is a toggle: V turns it on and off, or TALK on a touch screen. The first time it is turned on, the browser asks for the microphone. It stays on through death and respawn. Others on the channel are heard whether or not your own microphone is on.
- **The HUD** shows a pill while you are on a channel: `voice AB12 · mic off · V · 2 others`, green while the microphone is on.

## How it works

- The code goes on the session URL with the rest of the profile (`voice=AB12`; `Profile::voice` in `crates/server/src/profile.rs`, `parseVoiceCode` in `client/src/profile.ts`). Anything other than exactly four ASCII letters or digits is dropped, which means no voice.
- The server keeps each player's channel (`Game::voices`). When a player joins with a code, `join_voice` sends an `rtc` of kind `RTC_JOIN` (3) with an empty payload to them for each player already on that code, and to each of those players for the newcomer. It goes on the reliable stream with `send_reliable`, since a lost introduction would leave a pair deaf to each other for good. A client cannot send `RTC_JOIN`: the session drops any `rtc` of kind above `RTC_ICE`.
- The server relays offers, answers and ICE candidates only between two players on the same code, so nobody off the channel can open a connection to you.
- Each pair on a channel holds one WebRTC connection (a full mesh). The lower entity id offers. A handshake that is not up within 12 s is torn down and tried again. The client keeps its channel mates from `RTC_JOIN` until their `leave`, and forgets them all on a fresh `welcome`, after which the server introduces the channel again.
- Each remote voice plays through a plain gain node straight to the speakers, bypassing the world's bus and its muffle (AUDIO.md).

## Limits

- A full mesh sends your microphone once per channel mate, so upload grows with the channel. Opus voice is about 30–50 kbit/s per connection, which is fine for a squad but not for a whole server on one code.
- ICE uses STUN, plus TURN from `VITE_ICE_SERVERS` when set. Two players behind strict NATs with no TURN server cannot hear each other.
