# Models

Every model in this folder is built by a script in `tools/` (Blender, headless) and is our own, except:

- `deer.glb`, `stag.glb`: "Deer" and "Stag" by Quaternius, from his Ultimate Animated Animals — https://poly.pizza/m/T6Cs7tmMHJ and https://poly.pizza/m/tQdzbZ1Cmw — rescaled, turned and cut down to the clips the game plays by `tools/npc/import_deer.py`.

- `player.glb`'s people: crash-test dummies made in code (`tools/character/dummy.py`), moved by the game's own clips and by clips from Quaternius' Universal Animation Library 1 and 2, the free Standard tier (https://quaternius.itch.io/universal-animation-library, https://quaternius.itch.io/universal-animation-library-2), CC0, and by Mixamo's motion capture (https://www.mixamo.com, Adobe; the Rifle 8-Way Locomotion and Locomotion packs and Unarmed Run Back), retargeted onto the dummies and baked into the file as Adobe's terms allow for use in a game (`tools/character/build_character.py`, `tools/character/mixamo.py`, PEOPLE.md in docs/).

- `gun_*.glb` and the same guns in `player.glb`'s hands: the assault rifle, sniper rifle, pump shotgun, revolver and scope from Quaternius' Ultimate Gun Pack (https://quaternius.com/packs/ultimategun.html), CC0, fitted to the hand by `tools/character/guns.py` from the files in `tools/character/guns/`.

All but Mixamo's clips are CC0 1.0 (public domain); no attribution is required, it is given as a courtesy.
