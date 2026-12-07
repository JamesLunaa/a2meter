# Changelog

## [0.1.3] - 2026-12-07

### Added
- Overlay: Heal and Taken columns next to damage (Heal follows the DPS/DMG switch: HPS or total). Click a column header to rank players by it; the bar behind a row shows its share of that column. The overlay opens a little wider (resize it if yours was saved narrower).
- Main window: click any column header of the player table to rank by it.

### Fixed
- Summons the game doesn't announce with an owner showed as separate rows like `#27665`; they now count for the party member whose class skills they use (when only one party member has that class).
- Fights of other players nearby that you and your party took no part in are no longer shown or saved.

### Verification status
- The character-switch fix from 0.1.2 is confirmed in a live session (two characters, dungeons on servers the meter hadn't seen before).

## [0.1.2] - 2026-12-07

### Added
- Boss and NPC names ship with the app (dungeon bosses and many named NPCs, from MetaBot.GG).
- Boss fights only: the ☆ button on the overlay (or Settings) counts only fights against bosses; hits on other NPCs are ignored. Bosses come from the names list, else NPCs with at least 4M HP; mark one as a boss or not with ☆/★ in the fight header.
- Settings → NPC names → Export saves your NPC names and boss marks to a file, so they can be added to the shipped list.
- Console version: `--boss-only`.
- Overlay: switch between DPS and total damage per player (the DPS/DMG button in the overlay bar, or Settings → Overlay).

### Fixed
- Your character showed as a number (e.g. `#11877`) after switching characters and entering a dungeon on a game server the meter hadn't seen yet. The capture now also lets through the game servers' networks and ports, so a new server's first packets (which name your character) aren't missed.
- If your character's name is still missed, a party list naming you under an id that is fighting now marks that id as you.

### Verification status
- Boss names and boss-only mode were checked on recordings of dungeon runs. World bosses aren't in the shipped list yet (they count as bosses by HP; name them once from the fight header).
- The character-switch fix is not yet confirmed in a live game session.

## [0.1.1] - 2026-12-06

### Changed
- Saving raw game traffic is now off by default (Settings → Capture, or `a2meter-cli --record`). Recordings grow large and may contain session tokens. Existing settings are kept.
- The app no longer creates an empty `recordings` folder when recording is off.

## [0.1.0] - 2026-12-06

First public release. Windows only, global (WW) servers.

### Added
- Live meter: DPS, total damage and fight time; party ranking with damage share.
- Hit rates: critical, back attack, perfect, double damage, block, parry, evade.
- Effective healing and HPS (overheal shown separately), who healed whom.
- Buffs given to other party members.
- Deaths with the killer and the last hits taken.
- "Damage vs" picker: a fight against just the boss or any single enemy.
- Fight history saved locally (SQLite): filter, delete, compare two fights.
- Party from the game's party list; summon and pet damage credited to their owner.
- NPC labels by mob code, nameable once from the fight header.
- Overlay: transparent, always on top, click-through, adjustable opacity; hotkey to switch to the full window.
- Start / Pause counting (button, overlay, Ctrl+Shift+P), optional start paused.
- Optional raw traffic recording for checking numbers, and a console version (`a2meter-cli.exe`).

### Verification status
- Solo (training dummy): total damage, crits, perfects, double damage, multi-hits and self-healing match a reference meter exactly.
- Party dungeon runs: fights, party, summons, deaths and buffs given were checked on recordings, and damage on each boss adds up to the boss's HP. **Per-player party numbers have not yet been compared side by side with a reference meter.**
- Not yet checked on real data: back attack, block, parry and evade rates; PvP.

### Known limitations
- The game doesn't send NPC names: targets show as "NPC <code>" until you name them.
- The exes aren't code-signed, so SmartScreen may warn on first start.
- Npcap must be installed separately.
