# a2meter

A passive combat meter for **Aion 2** (global servers) on Windows. It reads the game's network traffic, never the game itself, and keeps everything on your PC.

> Unofficial fan project, not affiliated with or endorsed by NCSOFT. Third-party tools may be against the game's terms of service; use it at your own risk.

![a2meter: the overlay ranking a party by DPS, hit-type breakdown, and local-only data (sample data)](docs/media/a2meter.webp)

## Features

- **Live meter:** DPS, total damage and fight time; party ranking with damage share.
- **Hit rates:** critical, back attack, perfect, double damage, block, parry, evade.
- **Healing:** effective healing and HPS (overheal shown separately), and who healed whom.
- **Support:** buffs each player gave to other party members.
- **Deaths:** who died, who killed them, and the last hits they took.
- **Damage vs one target:** see a fight against just the boss or any single enemy.
- **Fight history:** every fight saved locally; filter, delete, or compare two fights side by side.
- **Party aware:** your real party from the game, summon and pet damage credited to their owner.
- **Overlay:** damage, healing and damage taken per player, ranked by the column you click (tank and healer at a glance); transparent, always on top, click-through, adjustable opacity; switch to the full window with a hotkey.
- **Start / Pause:** count only the fights you care about, e.g. a boss.
- **NPC and boss names:** the game only sends NPC codes; names for dungeon bosses and many named NPCs ship with the app (from [MetaBot.GG](https://metabot.gg/en/aion-2/dungeons)), and you can name any other target once and it sticks.
- **Boss fights only:** optionally count only boss fights (the ☆ button on the overlay); hits on other NPCs are ignored.

## Privacy and safety

- **Passive only.** It captures packets with Npcap, filtered to the game's own server connections, and only reads them. It never reads or writes game memory, injects anything, or sends, changes or replays packets.
- **No network access.** No uploads, telemetry, rankings, character lookup or update checks. The app makes no connections at all.
- **Your data stays local:** settings and NPC names in `%APPDATA%\io.github.jameslunaa.a2meter`, fight history in `history.sqlite` there, and (only if you turn it on) raw recordings in `recordings\` next to the exe.
- Raw recordings contain your game session's traffic, which may include login tokens. Don't post them publicly.

## Install

1. Install [Npcap](https://npcap.com) with the default options (a2meter doesn't bundle it).
2. Download from the [latest release](https://github.com/JamesLunaa/a2meter/releases/latest):
   - `a2meter.exe`: the app (overlay + window)
   - `a2meter-cli.exe` (optional): a console version, handy for troubleshooting
3. Optional: check the download against `SHA256SUMS.txt` from the same release. In PowerShell: `Get-FileHash .\a2meter.exe` and compare the hash.
4. Put the exe in its own folder (e.g. `C:\a2meter\`) and run it. The exes aren't code-signed, so Windows SmartScreen may warn: *More info → Run anyway*.

Releases are built by GitHub Actions from the tagged source ([release workflow](.github/workflows/ci.yml)); what changed is in the [changelog](CHANGELOG.md). Development builds of every commit are under [Actions](https://github.com/JamesLunaa/a2meter/actions) (artifact `a2meter-windows`, needs a GitHub login).

To update, replace the exe; settings and fight history are kept in `%APPDATA%`.

Start it before or after the game; it waits for `AION2.exe` and follows its connection.

## Usage

| Hotkey (default) | Does |
|---|---|
| Ctrl+Shift+M | switch between overlay and window |
| Ctrl+Shift+L | lock the overlay (clicks go through to the game) |
| Ctrl+Shift+R | end the current fight now |
| Ctrl+Shift+P | start / pause counting |

Hotkeys, the fight timeout, overlay opacity and size, history retention and more are in Settings. Details, including how fights are split and what to do when something looks wrong: [docs/USING.md](docs/USING.md).

## Status

Damage, hit types and self-healing match a reference meter exactly on a solo test. Party features (party list, buffs given, summons) work on recorded dungeon runs, but per-player party numbers haven't been compared side by side with a reference meter yet (see the [changelog](CHANGELOG.md)). [docs/PROTOCOL.md](docs/PROTOCOL.md) marks each protocol fact as confirmed or unverified.

## Building from source

Requirements: Rust (stable, edition 2024), Node.js (current LTS), and for the analysis tools Python 3.14 with [uv](https://docs.astral.sh/uv/).

```sh
npm ci --prefix app
npm run build --prefix app        # the app embeds app/dist
cargo test                        # all crates
cargo build --release -p a2cli    # a2meter-cli
cd app && npx tauri build --no-bundle   # a2meter.exe
```

- **Windows:** needs the [Npcap SDK](https://npcap.com/#download); set `LIBPCAP_LIBDIR` to its `Lib\x64` folder. `wpcap.dll` is delay-loaded from `System32\Npcap` at run time. See [.github/workflows/ci.yml](.github/workflows/ci.yml), which builds the Windows artifact.
- **Linux (development):** needs `libpcap`, `webkit2gtk-4.1` and `librsvg`. The app can replay a recording instead of capturing: `A2METER_REPLAY=recording.pcap npx tauri dev` (in `app/`), or `cargo run -p a2cli -- replay recording.pcap`.

### Layout

| Path | What |
|---|---|
| `crates/a2proto` | protocol: framing, LZ4 envelopes, message decoders |
| `crates/a2combat` | combat engine: fights, rates, healing, deaths, party, per-target stats |
| `crates/a2capture` | packet capture (Npcap/libpcap), TCP reassembly, recording replay |
| `crates/a2service` | capture + engine on a background thread, publishing snapshots |
| `crates/a2store` | fight history in SQLite |
| `crates/a2cli` | `a2meter-cli` |
| `app/` | desktop app: Tauri 2 (`src-tauri/`) + Vue 3 (`src/`) |
| `tools/a2tools` | Python protocol analysis CLI (`uv run a2 --help`), see [docs/ANALYSIS.md](docs/ANALYSIS.md) |
| `data/npc-names.json` | NPC names and bosses that ship with the meter; rebuild with `uv run a2 npc-names` (add `--merge a2meter-npc-names.json` for names exported from the app) |

## License

Copyright 2026 Jose Cynon Luna. Licensed under the [Apache License 2.0](LICENSE).

`data/npc-names.json` is not covered by that license: the NPC names are the game's own text, collected by [MetaBot.GG](https://metabot.gg/en/aion-2) from the AION 2 global client (each entry links the page it came from).
