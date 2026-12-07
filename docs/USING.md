# Running a2meter on Windows

## One-time
1. **Npcap** must be installed. If another meter or Wireshark works on your PC, it already is. Otherwise get it from <https://npcap.com> and install with default options.
2. Download a2meter from the [latest release](https://github.com/JamesLunaa/a2meter/releases/latest) and put it in its own folder, e.g. `C:\a2meter\`:
   - `a2meter.exe`: the meter (overlay + window)
   - `a2meter-cli.exe` (optional): the same meter in a console, for troubleshooting
3. The exes aren't code-signed, so Windows SmartScreen may warn: **More info → Run anyway**.

## Using the meter (`a2meter.exe`)
- Start it before or after Aion 2. It waits for the game, then follows its connection.
- **Window tabs:** Live (running fight, click a player for hit types and heals given), Fights (saved history), Deaths (this session), Settings.
- **Fights:** every finished fight is saved to `history.sqlite` in `%APPDATA%\io.github.jameslunaa.a2meter`, so it survives restarts and exe updates. Filter by target or period, delete single fights, or tick two fights and press Compare to see them side by side. Settings can delete fights older than N days or the whole history.
- **NPC names:** the game doesn't send NPC names, so targets show as "NPC <mob code>". Click ✎ next to a target to name it once; the name applies to every fight against that NPC, live and saved, and is kept in `npc_names.json` in the settings folder.
- **Party:** your party (from the game) is always listed, even members who haven't done anything yet. Other players hitting the same target are dimmed. Summon and pet damage counts for their owner. The player detail shows **buffs given** to other party members.
- **Overlay:** a small always-on-top panel. Drag it by its top bar; resize from the edges. ◐ opens an opacity slider (or scroll over ◐); it's saved automatically. Each player shows damage, healing (effective, overheal excluded) and damage taken; DPS/DMG switches between per-second and totals. Click a column header to rank by it, e.g. Taken to see your tank or Heal for your healer; the bar behind a row is its share of that column. The main window's table ranks by any column header you click, too.

| Hotkey (default) | Does |
|---|---|
| Ctrl+Shift+M | switch between overlay and window |
| Ctrl+Shift+L | lock the overlay (clicks go through to the game) / unlock |
| Ctrl+Shift+R | end the current fight now |
| Ctrl+Shift+P | start / pause counting fights |

**How fights are split:** a fight starts with the first hit and ends when its main target (the enemy that took the most damage, usually the boss) dies or leaves combat, or after the fight timeout without combat. Switching to adds keeps the same fight (their damage counts too, the label stays on the boss); use **Damage vs** in the fight header to see the numbers against just the boss, or any single target (time = first to last hit on it; healing, damage taken and deaths stay fight-wide). While the boss is still in combat, e.g. an untargetable phase, the fight is kept open for up to 60 s of quiet. Your deaths are listed with who killed you and the last hits; the fight continues while your party fights. Leaving the zone ends the fight. Other players' fights nearby that you and your party take no part in aren't recorded.

**Boss fights only:** the ☆ button on the overlay (or Settings) counts only fights against bosses: hits on other NPCs are ignored, and their hits on you count only during a boss fight. Bosses come from the names list that ships with the app, else any NPC with at least 4M HP. If one is wrong, open its fight and click ☆/★ next to its name. To get names you gave and boss marks into the shipped list, use Settings → NPC names → Export and send the file (`a2meter-npc-names.json` in Downloads).

**Start / Pause:** ⏸ Pause (window header, overlay bar or Ctrl+Shift+P) ends the running fight and stops counting; ▶ Start resumes. While paused the meter keeps reading the game quietly, so names, your party and NPCs are still right when you start again (e.g. just before a boss). Settings can start the app paused.

Hotkeys, overlay opacity and size, fight timeout and "start in overlay mode" are in Settings.

It only reads traffic (receive-only, filtered to the game servers) and never connects anywhere.

## Recordings
Recording is **off by default**. With "Save raw game traffic" turned on in Settings (or `a2meter-cli --record`), each session is recorded in the `recordings` folder next to the exe:
- `a2meter_<date>_<time>.pcap`: the raw game traffic, for checking numbers later (`a2meter-cli replay <file>`)

With `--record`, the console version also writes `a2meter_<date>_<time>.encounters.json` (what it computed) when you stop it with Ctrl+C.

Recordings can grow large and contain your session's traffic, which may include login tokens: delete old ones, and **don't attach them to public issues**. Turn recording off again when you're done checking.

## If something's wrong
- **"Npcap is not installed"**: install Npcap (step 1).
- **"can't open capture"**: Npcap was installed with "restrict to administrators". Right-click the exe → **Run as administrator**.
- **Stuck on "Waiting for Aion 2"** while the game runs: the game's process name may have changed; please open an issue.
- **Wrong network adapter**: run `a2meter-cli devices` in a terminal and put part of the right adapter's name in Settings → Network adapter.
- **A hotkey doesn't work**: another program may use it. Pick another in Settings.
