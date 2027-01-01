# Changelog

## Unreleased

- At Acre, Jerusalem and Beirut no tent stands in a trebuchet or a mangonel any more: it is narrower
  there, or its stores lie beside the engine. Where men can walk has not changed.
- A shield guards a side, no longer everything before its bearer: 75° round from where it is held. Wind
  up, see where he puts it, pull the mouse to the other side and let go. It follows more slowly than a
  blade, a blow it stops drives it 60° aside, and it is seen to hang there. Your own shield has to be
  held toward the blow as well. Bots strike beside shields too.
- Fights are slower everywhere: a blow takes half as long again and bots wait longer between two. The
  hints under the crosshair are larger, stay longer and stand clear of the foe, and say on which side
  he is open while you wind up.
- Pulling the weapon up or down no longer tilts the view.
- The screen shows how to fight, in the browser and on the desktop, in duels and in conquest. Over
  the heads of the foes near you stand marks: a red ring with the side a blow comes from, gold when
  the guard has to be up; gold arrows over a foe who is open and in reach; a blue arc for the side he guards;
  orange for an archer who aims at you or a rider who comes at you. Arrows round the crosshair point
  at dangers you do not see. Under the crosshair stands the one thing to do next with its key, such
  as **Guard left**, **Strike back** or **Open right**, and an arrow there says which
  way to pull the weapon. In the browser your friends have blue dots now, as on the desktop.
  **Combat hints** in the options turns the marks and the advice off on the desktop, **H** hides them
  with the rest in the browser.
- The desktop game draws the camps, the market and the fields with modelled pieces instead of
  shapes built in code: striped tents that open, lashed palisades, carts, racks, stalls, braziers
  with embers, standing wheat, date palms, dry stone walls. The trebuchet and the mangonel are
  built like the real ones and work: the arm throws, the sling lets go, the weight swings and the
  windlass winds it down again, in the browser as well. The far hills are worn into spurs and
  gullies instead of straight pleats.
- City walls, towers and keeps on the desktop are laid in courses of varying height that never
  repeat, on a battered foot of large blocks, with dressed corners, ledges, loops, windows, breast
  walls on corbels and merlons. Gates have a pointed arch, a raised portcullis and a box
  machicolation, besieged walls carry timber hoardings, and a breach shows the rubble core.
- Camel archers ride a modelled dromedary on the desktop, with a saddle before the hump, a striped
  blanket, bags, halter and reins, in four coats. It ambles, paces, canters and gallops at the
  speed it goes, its rider sways with it, and it goes down on its side when it is killed. Riders
  who set off together no longer ride in step.
- One combat: the greybox had rules, weapons, bots, archers and horses of its own beside the
  battles'. It now is a small battle, with a slider for every rule, and the battles have what was
  only tried there: a slash held longer lands harder, one let go can still be led round a little,
  blows and guards cost breath, a guard without breath breaks, a parry makes the next blow quick,
  and blades that meet stop each other. The wire version is 6.
- Soldiers keep room about them, more to a foe than to a friend, and their arms and weapons make
  way for each other.
- Nobody hangs in the air for good any more. At the edge of the battlefield, where the ground
  falls away outward, a man was put back into the slope on every step and never stood again
  whatever he pressed; he now stops at the edge like at a wall, and whoever is pushed over it comes
  back at a walk. A falling man slides down to the ground in a narrow corner between two crates, two
  walls or a wall and a man, also when he presses against one side, and he slides off another man's
  head. A fall or a leap that something stops loses its speed, so nobody is flung away afterwards.
  Whoever is put back onto the field from far outside or from under the ground stands there at rest,
  his horse too. A few places still hold a man or a rider until he moves on, in the battles for a
  second or two: a gap between two things that is narrower than he is, the very edge of a rock, the
  very middle of another's head, and a rider who stands at a wall or a rock. A man stands there and
  can leap, but a leap alone mostly sets him down where he was; walking or riding on takes him away,
  off a rider not in every direction, and there he leaps as he walks.
- The browser draws soldiers between the battle's steps, so they move evenly on any screen. Knees
  no longer snap as a leg stretches.
- Riders whose horse falls lie on the ground and get up in the battles as well.
- The dedicated server names the variable it cannot use, refuses half a certificate, and listens on
  one address with `CRUSADER_BIND`. `docs/configuration.md` lists every variable.
- `CRUSADER_EV` and `CRUSADER_TONEMAP` stop the game when they cannot be used; they were ignored.
- Soldiers no longer stop dead walking uphill along a wall, a trunk or a rock.
- Crates, barrels and weapon racks no longer stand so near a wall that soldiers catch between.
- Replaced the Ranger figures with the game's own: a new skeleton and eleven classes with
  their own armour, clothes, arms and heraldry, posed around the blade the simulation
  strikes with. Both clients draw them. Blows reach as far as the weapons shown.
- Gave every figure arms that move as arms can: the weapon leads, fists stay on the haft, and
  elbows, wrists and trunk settle where they are at ease. Blows twist the body, and the dead
  fall as active ragdolls with soft joint limits, dropping what they held. Riders are thrown
  from a falling horse, men bowled over by one, and both get up again.
- Bodies move by recorded motion: walking, jogging, running, sidesteps, steps back, stances,
  footwork and body of every cut and thrust, and getting up off the ground come from motion
  capture and a CC0 animation library, blended by speed and by the side the blade comes from.
  Feet stay where they stand, and the hands still go where the weapon is steered.
- Trunk and arms are joints with the range, speed and inertia of real ones, from the collarbone
  to the weapon's slant in the fist. The sword is where the arm has brought it, and strikes
  there; no arm can fold through the body or wring its wrist. An empty hand stays near the
  body and hangs relaxed.
- Hands grip: every finger closes on the haft and the thumb comes round it over the forefinger,
  however the weapon lies in the fist. Arms no longer pass through each other or the blade
  through the free arm, an arm that has got itself into a knot unwinds, and chest and hips turn
  no further in a blow than a spine allows.
- The greybox has a slash viewer (`greybox.html?study`): turn a slash to any side round the
  circle and see it from four sides at once, in slow motion, with every weapon.
- Every part of the circle has a slash of its own: overhead, and falling, level and rising
  forehands and backhands, each with the backswing, way of the hand, elbow, body and footwork
  of a swordsman's recorded strokes. Within its sector a slash still goes at any angle, and he
  puts his weight into it.
- Stabs have strokes of their own, with the hips and shoulders of a recorded punch and a long
  step into them: from the hip, or from over the shoulder when the mouse goes up before the
  click. A high one is stopped by a high guard, a low one by a low guard.
- Every kind of weapon goes through a slash its own way: axes and maces hang back behind the hand
  and then come round, sabres and great swords carry on far past the foe, daggers and staves
  move short and quick. Spears stab however they are held, in the greybox as in the battles, and
  harder when charged.
- Nothing of a man goes through anything else of him. Head, trunk, legs, arms, shield and weapon,
  crossguard and axe head included, are solid, as thick as the models are drawn, and the arms move under conditions no pull overrules;
  riders keep clear of their horse as well. A shield is strapped to its forearm and goes, turns
  and stops blows where that arm holds it. Every stroke was fitted to these shapes, two-handed
  ones apart. A test plays every weapon, shield, stroke, guard and ride, and fails when anything
  touches, a joint leaves its range or an arm flicks (`--example clear` in `crusader-cues`).
- Arms no longer shake. In the battles every slash, stab, guard and stance is worked out beforehand
  as one smooth movement within the joints' ranges, and played; the arms used to look for their
  way anew every frame. Between two movements they pass over with the speed they had, a stopped
  blow recoils the way it came, and the weapon is within a hand's breadth of the one that strikes.
- Attack angles have limits (`docs/attacks.md`): nobody cuts upward between his own feet
  (160–200°), riders strike from no lower than 100°, and from one angle to the next a blow
  changes little by little instead of by strokes.
- Coats, robes and cloaks are cloth. Each garment was cut roomy and fell once on its wearer in
  a simulation, which gives it its folds; in the fight it swings, opens at its slits, drapes
  over the saddle and settles on the ground. Mail collars lie on the shoulders.
- Rebuilt the browser's battlefields: camps, palisades, stone towns, vegetation, ground,
  sky and effects. First person shows your own arms and weapon.
- Replaced every sound with layered CC0 recordings and gave the browser a spatial mixer.
- Added a combat greybox (`greybox.html`): duels and armies of up to sixty a side, with bots or
  between them, drawn as soldiers or as stick figures, in slow motion and with every number of the
  rules on a slider.

- Battles are fought with those slashes too: hold and pull the mouse to any side round the circle
  to wind up there, let go to strike, click to stab. A wound blow can still be led round to
  another side, and blows go up and down with the look. A guard without a shield covers an
  eighth of the circle to each side; arcs round the crosshair show your blow, your guard and
  where it has to go. Soldiers strike from everywhere as well, riders from the saddle upward.
  The browser and the desktop pose every blow from the simulation's own.

- Added a WebGL 2 / WebAssembly client on GitHub Pages with 24-a-side conquest
  and configurable single-life sandbox rounds. Both use the Rust battle simulation.
  Watch the AI, slow down attacks, switch cameras or take over a fighter.

- Retuned reinforcement reserves for 20–30 minute battles. Added a 30-minute
  countdown, proportional scoring at time and overtime for complete ties.
- Added a synchronized day and night cycle with fixed lighting choices.
- Earn larger detachments by taking banners and defeating enemies. The map shows
  your troops in green. Multiplayer requires wire version 5 on both ends.

- Added distant ridges, moving daylight clouds, terrain variation, woven clothing and
  tensioned tent roofs. Retuned sunlight and haze and pulled the mounted camera back.
- Added ambient occlusion and bloom to Medium and High graphics. Use `--quality`
  to select a graphics preset for captures and benchmarks.
- Rebuilt palm crowns and faded allies who block the third-person camera.
- Added a scalable combat HUD with reinforcement and capture progress, equipment gauges,
  a compass and a tactical map. Hold M to inspect objectives.
- Added keyboard and mouse rebinding, conflict swaps and separate aiming sensitivity.
  The HUD and training lessons follow the saved controls.
- Preserved quick taps between simulation ticks and cleared held controls on deployment,
  pause and focus loss.

## 0.4.0-beta.2 — Siege battles

- Extended the campaign and multiplayer rotation with Jaffa and Beirut.
- Added camel archers, spear bracing against charges and manual and automatic siege fire controlled
  by the siege camp. The map and HUD warn of incoming stones.
- Added loading briefings and a deployment lobby with live rosters and camp-only spawns
  for riders. Solo battles now wait for the first deployment.
- Softened repetitive terrain seams and varied grass coverage.
- Clients and servers must both speak wire version 3.

## 0.4.0-beta.1 — first beta

- Added timed directional parries, counterattack feedback, interrupts for aiming and reloading,
  and ammunition supply at uncontested friendly banners. Short frames retain kick and weapon
  switch presses until the next local simulation tick.
- Added directional hit feedback, a soft wounded vignette, movement and fatigue in the reticle,
  reload progress, clearer casualty reports, and local banner strength and capture state.
  World markers use the camera’s actual galloping field of view.
- Added wrapped headgear, bronze helmet trim, cloth moving in different wind phases, warmer
  low sunlight and glTF normal and metallic-roughness maps.
- Reduced distant mesh detail, reused animation and cloth buffers, and cut repeated work in
  bot targeting, spatial queries and movement. The benchmark reports GPU timestamps where available.
- Multiplayer now requires wire version 2 for parry events. Update clients and hosts together.

## 0.3.0 — alpha

Play alone or with others, and learn the game properly first.

### New

- **Main menu** by way of play: Tutorial, Campaign, Skirmish, Local network, Online, Options.
- **Tutorial** (was the training ground's five lessons): ten lessons. To the melee lessons
  (closing in, the four blows, the kick, blocking, a bout) come running and jumping, the
  crossbow or bow at range, riding at the gallop, the couched lance or arrows from the saddle,
  and orders to four men. Lessons that need it re-arm you (crossbowman or archer, Templar or
  horse archer) and move the straw man; the panel counts progress; N skips a lesson. A test
  plays the whole tutorial through for both sides.
- **Networked battles** on the owner's game-server, server-authoritative over WebTransport:
  - the battle as a hosted match (`crusader-server`): people take soldiers from bots, deploy
    and change sides when they choose, give orders to the bots around them, and keep their
    side through a rotation of fields; a decided battle gives way to the next after 15 s;
  - a compact wire format (`crusader_sim::wire`): inputs with press counters that survive a
    lost datagram, and 20 Hz snapshots of the whole battle with its events (blows, deaths,
    captures) for effects and sounds, names and the fallen twice a second;
  - clients mirror the battle and draw between snapshots, and resume a lost connection with the
    same soldier within 30 s;
  - **Local network**: host from the game (a server on a thread with a fresh self-signed
    certificate) and join it, or join games found by broadcast;
  - **Online**: a saved list of servers by address, each asked for its field, people and ping;
  - a **dedicated server** binary configured by environment, with a self-signed or a CA-signed
    certificate;
  - the **server query**: one padded UDP datagram each way (no amplification), publishing the
    certificate hash that clients pin for self-signed hosts.
- **Your name** for networked battles, kept with the options.
- **Cities rebuilt**: Acre and Jerusalem as blocks of terraced one- and two-storey houses
  facing their streets, around courtyards with palms and olives; lanes at least 3.2 m wide and
  main streets of 6.4 m to the gates, the breach and the market. The sandstone kit's arches,
  doors and windows now show (its texture recoloured to limestone and lime wash, tinted per
  stone and per house), flat roofs with parapets, small domes and roof rooms, a great lead dome
  on an octagonal drum in Jerusalem and a citadel tower with a two-domed hall in Acre, a market
  of striped stalls, jars, sacks, crates and carts. About 110 houses and 20 domes a city.
- **Painted cloth and shields**: banners with folds and sag, painted for who holds them (white
  with a red cross; green with a gold border and rosette; plain linen when neutral), camp
  standards on crossbars; kite shields with Templar arms or one of ten simple knightly arms,
  Saracen round shields in seven painted patterns with an iron boss.
- **The open country**: grain fields and walled orchards by villages, farmsteads and cities,
  ruins, olive groves, patchier thickets, camp stores and palisades, trebuchets and a new
  mangonel in the siege camps.
- **Clearer skies**: less haze and a lower exposure on every field.
- Tests: the wire format round trip and a mirror following a host; people joining a hosted
  match, deploying, moving and leaving; the field rotation; and a whole game over loopback
  WebTransport (host, query, pinned certificate, join, deploy, walk, mirror).

### Upstream

- game-audio: kira's Vorbis and PCM codecs, with a decoding test
  ([game-audio#22](https://github.com/moritzbrantner/game-audio/pull/22)).

## 0.2.0 — alpha

The proof of concept becomes a game you can sit down and play through.

### New

- **Main menu** with Campaign, Battle, Training ground, Options and Quit; the version in the
  corner; a notice when asset-tooling's soldiers, horses and houses are missing.
- **Campaign**: the six battles from Montgisard (1177) to Arsuf (1191) in historical order, for
  the Cross or the Sultan, each with a briefing for your side and its own hour. A victory
  marches on and a defeat leaves the battle to be fought again; the armies grow and the enemy
  hardens as the war goes on. The end screen says what the result means for the campaign.
  Progress, kills and falls are saved the moment a battle is decided.
- **Training ground**: five lessons in your camp at Montgisard (close with a straw man, strike
  from all four sides, kick, block four of a sparring partner's blows, win a bout), with a
  panel saying what to do, a checklist of the sides struck and a marker over whoever the lesson
  is about. Nobody dies and the battle never ends while you train.
- **Options**, from the menu and the pause screen: master and effects volume (game-audio's
  buses), mouse sensitivity, inverted mouse, field of view, graphics quality (grass density and
  reach, sun shadow distance) and a frame counter.
- **Saved settings** through the owner's `settings-core`: every option and the last menu
  choices (`options.json`, user scope) and the campaign (`campaign.json`, save scope),
  versioned, validated, written atomically; an unreadable file is set aside, not overwritten.
- **Crash log**: a panic also writes `crash.log` with a backtrace beside the settings and says
  where. A missing GPU says what is needed.

### Fixed

- **Night looked like late dusk**: the distance fog kept its daytime sand colour, and fog is
  blended after exposure, so the night sky glowed orange. The fog now follows the hour (warm
  and dim at sunrise and sunset, dark moonlit blue at night), and the sun's glow in the fog is
  off at night.
- **Burning houses barely showed**: they now burn with additive flames over the roof, a column
  of black smoke that climbs over the walls and can be seen across the city, and a stronger
  firelight.
- **Night braziers by the banners blew out the ground around them**: softened.
- **Screenshots never showed particles**: offscreen captures now step the GPU particles every
  simulated frame, as the window does.
- **One frame a second in the window**: not a bug in the game; the compositor throttles a window
  on a hidden or blanked screen. Documented, with the in-game frame counter to check.
- **game-audio could not decode any clip** (kira's `ogg`/`wav` containers without the `vorbis`/
  `pcm` codecs): still worked around here by enabling the codecs; a fix with a regression test
  is ready for game-audio itself.

## 0.1.0 — proof of concept

Conquest battles on six generated fields of the Levant with directional melee, shields that
splinter, bows and crossbows, cavalry with couched lances, orders, ten classes and the hour of
the day.
