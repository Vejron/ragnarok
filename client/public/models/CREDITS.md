# Models

Every model in this folder is built by a script in `tools/` (Blender, headless) and is our own, except:

- `deer.glb`, `stag.glb`: "Deer" and "Stag" by Quaternius, from his Ultimate Animated Animals — https://poly.pizza/m/T6Cs7tmMHJ and https://poly.pizza/m/tQdzbZ1Cmw — rescaled, turned and cut down to the clips the game plays by `tools/npc/import_deer.py`.

- `player.glb`'s people: crash-test dummies made in code (`tools/character/dummy.py`), moved by the game's own clips and by clips from Quaternius' Universal Animation Library 1 and 2, the free Standard tier (https://quaternius.itch.io/universal-animation-library, https://quaternius.itch.io/universal-animation-library-2), CC0, and by Mixamo's motion capture (https://www.mixamo.com, Adobe; the Rifle 8-Way Locomotion and Locomotion packs and Unarmed Run Back), retargeted onto the dummies and baked into the file as Adobe's terms allow for use in a game (`tools/character/build_character.py`, `tools/character/mixamo.py`, PEOPLE.md in docs/).

- `gun_*.glb` and the same guns in `player.glb`'s hands: the assault rifle, sniper rifle, pump shotgun, revolver and scope from Quaternius' Ultimate Gun Pack (https://quaternius.com/packs/ultimategun.html), CC0, fitted to the hand by `tools/character/guns.py` from the files in `tools/character/guns/`.

- `strv122.glb`: built by `tools/vehicles/build_strv122.py`, its outlines traced from "Stridsvagn 122B+ (War Thunder)" (https://sketchfab.com/3d-models/stridsvagn-122b-war-thunder-c3d0b95cb14441188690b0d6b74d2431) by KojfDiscord (https://sketchfab.com/KojfDiscord), licensed under CC-BY-4.0 (http://creativecommons.org/licenses/by/4.0/). None of its meshes or textures are in the file.
- `strf.glb`: built by `tools/vehicles/build_strf.py`, its outlines traced from "Stridsfordon 9040C (War Thunder)" (https://sketchfab.com/3d-models/stridsfordon-9040c-war-thunder-52e8cf1e08b54088b74ed92bebff48a9) by KojfDiscord (https://sketchfab.com/KojfDiscord), licensed under CC-BY-4.0 (http://creativecommons.org/licenses/by/4.0/). None of its meshes or textures are in the file.
- `heli.glb`: built by `tools/vehicles/build_heli.py` from "MD-500 Defender Helicopter" (https://sketchfab.com/3d-models/md-500-defender-helicopter-da5daae0fe354269895b58c2ed72e2b8) by Duane's Mind (https://sketchfab.com/duanesmind), licensed under CC-BY-4.0 (http://creativecommons.org/licenses/by/4.0/). Its meshes and its two pictures are in the file, the meshes split into the parts the game moves.
- `technical.glb`: built by `tools/vehicles/build_car.py` (`build_technical`) from "Russian DShK technical" (https://sketchfab.com/3d-models/russian-dshk-technical-a59bb08a4e0f4cfeb2f90ef21cbb15d4) by 42manako (https://sketchfab.com/42manako), licensed under CC-BY-NC-4.0 (http://creativecommons.org/licenses/by-nc/4.0/). Its meshes and pictures are in the file, without the load in its bed, its undercarriage and the slogans painted on it, and split into the parts the game moves.
- `spitfire.glb`: built by `tools/vehicles/build_spitfire.py` from "Spitfire P7370" (https://sketchfab.com/3d-models/spitfire-p7370-59c1b44c30234a41a81acb799dfa252e) by Ramhat (https://sketchfab.com/Ramhat), licensed under CC-BY-NC-SA-4.0 (http://creativecommons.org/licenses/by-nc-sa/4.0/). Its mesh and its picture are in the file, the mesh split into the parts the game moves, with a cockpit, a bomb rack and bombs of ours, and the picture halved with its rings and fin flash painted over. The changed file is under the same licence.
- `battle.glb`: built by `tools/vehicles/build_battle.py`, its flags and emblems cut from the sheet `tools/vehicles/battle/flags.jpeg`.

All but Mixamo's clips, the battle's flags and emblems and the sources of the Strv 122, the Strf 90, the helicopter, the technical and the Spitfire are CC0 1.0 (public domain); no attribution is required for those, it is given as a courtesy. The first three sources are CC-BY-4.0, which requires the credits above; the technical's is CC-BY-NC-4.0, which requires the credit and allows no commercial use; the Spitfire's is CC-BY-NC-SA-4.0, which requires the credit, allows no commercial use and has any changed copy, `spitfire.glb` among them, shared under the same licence.

## Shaders

- The trees' bark (`pineBark` and `birchBark` in `client/src/render/trees.ts`, `pine_bark` and `birch_bark` in `crates/vkengine/src/shaders/world.wgsl`) is ported from the bark and birch bark of Acurati's Procedural Materials (https://github.com/fresolina/unity-starter-kit/tree/main/packages/procedural-materials, `ProceduralMaterialsBarkSurface.hlsl`, `ProceduralMaterialsBirchBarkSurface.hlsl` and the noise and shapes they use), under the MIT licence:

  > MIT License
  >
  > Copyright (c) 2026 Acurati
  >
  > Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:
  >
  > The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.
  >
  > THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
