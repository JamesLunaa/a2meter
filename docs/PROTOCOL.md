# Aion 2 protocol notes

Status tags:

- **confirmed**: checked against recorded traffic and known values (on-screen numbers or reference totals)
- **likely**: consistent with the data, but not proven
- **guess**: a hypothesis to test
- **unverified**: believed correct and implemented, but not yet checked against a recording. Each becomes **confirmed** once a2meter's totals match a reference meter side by side, or a raw recording checks out.

Notation: `varint` = unsigned LEB128 (7 bits per byte, low bits first, high bit = continue), at most 32 bits unless noted as `varint64`. `u16`/`u32`/`i32`/`i64` are **little-endian** fixed-width integers. `bools` are packed: a byte is read when the first bool is needed, then its bits are used from bit 0 upward for the following bools. `string` = varint byte length + UTF-8 bytes (may end in a NUL).

## Capture
- Transport: plain TCP between the game client (`AION2.exe`) and the game server. *(confirmed)*
- The game's connections are found from the Windows TCP table (connections owned by the `AION2.exe` process); the capture filter is limited to those servers. *(confirmed)*
- TCP reassembly: ordinary sequence-number ordering; after ~3 s waiting for a lost segment, skip the gap and resynchronize. *(unverified)*

## Encryption / compression
- **Not encrypted.** *(confirmed)*
- **LZ4 compressed envelopes** carry batches of normal messages (see below). *(confirmed)*

## Framing
Each message (both directions):

| Field | Type | Notes |
|---|---|---|
| length | varint | **value = number of bytes after the length field + 4** (equivalently: total size = value + varint bytes − 4). 0 is invalid; max total size 65535 |
| flag byte | u8, optional | present when the byte after the length is `0xF0`–`0xFE`, **unless** that byte and the next form `F8 4E` (which is an opcode) |
| opcode | 2 bytes, **big-endian** | written below as `0xHHLL` = bytes `HH LL` |
| body | — | per opcode |

*(confirmed)*. Note: our `a2 frames` tool does not try the "−4" adjustment yet.

### Compressed envelope (opcode bytes `FF FF`)
`[length][flag?][FF FF][u32 uncompressed size][raw LZ4 block]`. The decompressed buffer holds one or more complete messages, each framed exactly as above (including the −4 rule). Uncompressed size ≤ 2 MB. *(confirmed)*

## Opcodes (server → client)
| Opcode | Meaning | Status |
|---|---|---|
| `0x0438` | damage / healing / avoidance event (direct hits) | confirmed |
| `0x0538` | periodic effect tick (damage over time, heal over time) | unverified |
| `0x008D` | resource points for an actor (HP, max HP, MP, SP, rage) | confirmed |
| `0x048D` | death: dead actor + killer | unverified |
| `0x218D` | combat start/end toggle for a target (+ optional enrage time) | confirmed |
| `0x4136` | NPC spawn: actor id, mob code, HP, owner (summons) | unverified |
| `0x4236` | NPC left view / despawn | unverified |
| `0x3336` | own character identity (actor id, nickname, server, class) | confirmed |
| `0x4536` | other player identity (actor id, nickname) | unverified |
| `0x0092` | party list (up to 6 members) | unverified |
| `0x0D92` | one party member added | unverified |
| `0x0297`, `0x0B97` | party summaries (not used) | — |
| `0x2A38` | effects (buffs/debuffs) on a target: full list | unverified |
| `0x2B38` | one effect on a target changed | unverified |

## Damage: `0x0438`
Body fields in order. `F` is the u16 field-presence mask.

| # | Field | Type | Present when |
|---|---|---|---|
| 1 | target id | varint | always |
| 2 | `F` field mask | u16 | always (bits 14–15 must be 0) |
| 3 | source (attacker/healer) id | varint | always |
| 4 | skill code | u32 | always |
| 5 | skill action uid | u8 | always |
| 6 | (unknown) | u32 | `F & 0x0001` |
| 7 | **hit type** | u8 | always (`3` = **critical**; `1` with no damage = avoided) |
| 8 | 6 special bools (bits 0–5), restoration HP (varint64), 1 bool (bit 6), **position** (u8) | mixed | `F & 0x0002` |
| 9 | skill effect id | u32 | always |
| 10 | sequence | u32 | always |
| 11 | (unknown) | varint | always |
| 12 | **damage amount** (the whole hit, additional hits included) | varint64 | `F & 0x0004` |
| 13 | (unknown) | u32 | `F & 0x0008` |
| 14 | 1 bool → special bit 7 | bool | `F & 0x0010` |
| 15 | additional hits ("multi-hit"): count + count × varint64; **not** extra damage | | `F & 0x0020` |
| 16 | count + count × 4 bytes | | `F & 0x0040` |
| 17 | (unknown) | u8 | `F & 0x0080` |
| 18 | count + count × 4 bytes | | `F & 0x0100` |
| 19 | loop value | u16 | always |
| 20 | drain heal amount | varint64 | `F & 0x0200` |
| 21 | regeneration heal amount | varint64 | `F & 0x0400` |
| 22 | (unknown) | u32 | `F & 0x0800` |
| 23 | (unknown) | bool | `F & 0x1000` |
| 24 | (unknown) | u32 | `F & 0x2000` |

The body must be consumed exactly; otherwise reject the message. *(unverified)*

Bool packing matters here: the 7th bool in field 8 is bit 6 of the **same** byte as the first six, even though a varint is read in between. The field-14 bool continues from that byte too (bit 7) when field 8 is present; otherwise it reads a fresh byte. *(unverified)*

### Hit types and special bits
| Meter stat | Rule |
|---|---|
| critical | hit type == 3 *(confirmed)* |
| back attack | position == 1 (front == 2) *(front confirmed, back unverified)* |
| block | special bit `0x01` (a parry also counts as a block: bits `0x01 | 0x02`) |
| parry | special bit `0x02` |
| perfect | special bit `0x04` *(confirmed)* |
| double damage ("crush") | special bit `0x08` *(confirmed)* |
| perfect block | special bit `0x40` |
| evade / miss | no damage field (`F & 4 == 0`), hit type == 1, and none of special bits `0x01`, `0x02`, `0x10`. A message with no damage, hit type ≠ 1 and none of those bits carries nothing for the meter. |
| multi-hit | field 15 (additional hits) present *(confirmed)* |

Rows without a tag are *(unverified)*.

**Check, 2026-12-06** (solo, training dummy, 146 hits): the sum of field 12 matched the reference meter's total exactly (2,029,228), as did crits (104), perfects (54), double damage (10), multi-hits (93) and front hits (146). The dummy's HP drops track field 12 alone, so the additional hits are a breakdown of the main amount, not extra damage. Self heals (amounts on events from self to self, credited through HP) matched exactly (23,096).

### Heals in `0x0438`
Whether an event restores HP could be decided from its **skill effect id**, but that needs a list of heal effects. **Our approach:** don't depend on such a list. Credit a heal to its source when the target's HP (from `0x008D`) rises right after the event, capped at the actual HP gained. That also gives **effective** healing (no overheal). The drain/regeneration fields (20, 21) and restoration HP (field 8) are extra heal amounts to verify. *(our design; field meanings unverified)*

## Periodic ticks: `0x0538`
| # | Field | Type | Present when |
|---|---|---|---|
| 1 | target id | varint | always |
| 2 | `M` mode mask | u8 | always (bit 7 must be 0) |
| 3 | source id | varint | always |
| 4 | (switch value) | varint | always |
| 5 | effect id | u32 | always |
| 6 | remaining amount | varint64 | `M & 0x01` |
| 7 | **tick amount** | varint64 | `M & 0x02` |
| 8 | count + count × 4 bytes | | `M & 0x04` |
| 9 | skill code | u32 | `M & 0x08` |
| 10 | real source id (summons) | varint | `M & 0x10` (used as attacker when `M == 0x30`) |
| 11 | (unknown) | u32 | `M & 0x20` |
| 12 | reflection skill id | u32 | `M & 0x40` |

- It's a damage tick when `M == 1` or `M & 0x02`. The amount is field 7 if present, else field 6.
- `M == 0x30` or `M == 0x38` are attempts with no amount.
- Ticks whose source is the target itself are skipped unless they are heals.

*(unverified)*

## Resource points (HP): `0x008D`
| Field | Type | Notes |
|---|---|---|
| actor id | varint | |
| mask | u8 | only bits 0–1 allowed |
| small resources | varint count + count × (`u8 kind`, `i32 value`) | if `mask & 1`. Kinds: 1 = MP, 2 = rage, 3 = SP, 8 = max MP, 9 = max rage, 10 = max SP |
| big resources | varint count + count × (`u8 kind`, `i64 value`) | if `mask & 2`. Kinds: **0 = HP**, **7 = max HP** |

Body consumed exactly. This is the HP source for effective healing and for "HP hit 0" deaths. *(unverified)*

## Death: `0x048D`
| Field | Type |
|---|---|
| dead actor id | varint |
| (unknown) | u32 |
| **killer id** | varint |
| server id | u16 |
| name | string |
| (string) | string |
| (unknown) | u16, varint, u32, u8, u8 |

Body consumed exactly. "What killed them" = the killer id, resolved to a name, plus the last `0x0438`/`0x0538` hit on the dead actor. *(unverified)*

## Combat toggle: `0x218D`
`target id (varint)`, `mask (u8, only bit 0)`, `state (u8, bit 0 clear = combat end)`, then `enrage time (i64 unix ms)` if `mask & 1`. Useful for boss fight start/end. *(unverified)*

## NPC spawn: `0x4136`
Global layout (KR/TW use a u32 mask instead of u16).

| # | Field | Type | Present when |
|---|---|---|---|
| 1 | actor id | varint | always |
| 2 | `S` mask | u16 | always (bits 17+ must be 0) |
| 3 | descriptor (below) — holds the **mob code** | | always |
| 4 | state (below) — holds **HP** and **max HP** | | always |
| 5 | effects: count + count × effect (same layout as in `0x2A38`) | | always |
| 6 | u8 | | `S & 0x01` |
| 7 | u8 | | `S & 0x02` |
| 8 | u8 | | `S & 0x04` |
| 9 | bool | | `S & 0x08` |
| 10 | **owner actor id** (summons, pets) | u32 | `S & 0x10` |
| 11 | another descriptor | | `S & 0x20` |
| 12 | i64, string, u16, u8, i32, i64, u16, string | | `S & 0x40` |
| 13 | count + count × 6 bytes | | always |
| 14 | i32 | | always |
| 15 | i64 | | `S & 0x80` |
| 16 | i32 | | `S & 0x100` |
| 17 | stagger state (below) | | `S & 0x200` |
| 18 | 9 bytes | | `S & 0x400` |
| 19 | i64 | | `S & 0x800` |
| 20 | u32 | | `S & 0x1000` |
| 21 | u32 | | `S & 0x2000` |
| 22 | count + count × 4 bytes | | always |
| 23 | enrage time, unix ms | i64 | `S & 0x4000` |
| 24 | u32 | | `S & 0x8000` |
| 25 | i64 | | `S & 0x10000` |

Valid when the body is consumed exactly, the mob code is 2,000,000–2,999,999, 0 ≤ HP ≤ max HP, and the owner isn't the actor itself.

**Descriptor:** flags (u8, bits 5–7 must be 0); string if `& 1`; **mob code** (i32); u8 if `& 2`; u8 if `& 4`; 5 bytes if `& 8`; u8 if `& 0x10`.

**State:** flags `T` (u16); 18 bytes; 12 bytes if `T & 1`; 4 if `& 2`; 2 if `& 4`; 12 if `& 8`; 12 if `& 0x10`; u32 if `& 0x20`; u8; **HP** (varint64); **max HP** (varint64); six i32 (MP, max MP, AP, max AP, SP, max SP); 28 bytes; then u8 if `T & 0x40`, u32 if `& 0x80`, u8 if `& 0x100`, u8 if `& 0x200`, varint if `& 0x400`, u32 if `& 0x800`, u32 if `& 0x1000`, u8 if `& 0x2000`, u32 if `& 0x4000`, u32 if `& 0x8000`.

**Stagger state:** flags (u8, bits 6–7 must be 0); state (u8, ≤ 4); i32 if `& 1`; i32 if `& 2`; i32 if `& 4`; i64 if `& 8`; i64 if `& 0x10`; bool; i64 if `& 0x20`; bool.

The spawn carries no name. Mob codes are stable across spawns (the actor id is per spawn), so a2meter labels NPCs by mob code and lets the user name them (stored locally). *(our design)*

*(unverified)*

## NPC despawn: `0x4236`
actor id (varint); flags (u8, only bit 0); reason (u8); u32 if `flags & 1`. *(unverified)*

## Effects (buffs/debuffs): `0x2A38`, `0x2B38`
- `0x2A38`: target id (varint), count (varint), then count × effect. All effects currently on the target.
- `0x2B38`: target id (varint), one effect, then a bool.

**Effect:** flags (u8, bits 5–7 must be 0); instance id (varint); effect code (i32); duration ms (i64); expires at, unix ms (i64); **caster id** (varint) if `& 1`; level (u8); source skill (u32) if `& 2`; **removing** (bool); varint if `& 4`; i32 if `& 8`; 12 bytes if `& 0x10`.

Bools are packed across effects (see "Notation"). "Buffs given" counts new effect instances a player casts on another party member. *(unverified)*

## Party list: `0x0092`, `0x0D92`
`0x0092`: flags `P` (u8, bits 5–7 must be 0); i64; i64; u32; 4 bytes; then

- if `P & 1`: flags (u8, only bit 0); u32; u32 if that flag; u32
- if `P & 2`: count × (flags u8 (only bit 0); u8; u32; string; u32 if flag)
- if `P & 4`: count × (17 bytes; bool)
- if `P & 8`: count × (u8; varint; string; u32; string; i64; u32; 4 bytes)
- **members**: count (≤ 6) × member
- if `P & 0x10`: count × (flags u8 (only bit 0); u8; string; u32; 12 bytes; i64; i64; count × 8 bytes if flag)
- u8

`0x0D92`: a single member, nothing else.

**Member:** flags `M` (u8, bits 3–7 must be 0); **slot** (u8, 1–6); **actor id** (i32; 0 when the member isn't nearby); **server id** (u16); u16; string; member id (i64); **nickname** (string); **class** (i32); **HP** (varint64); **max HP** (varint64); 24 bytes; i64; u32; 12 bytes; **online** (bool); string if `M & 1`; u32 if `M & 2`; 12 bytes; bool; bool; if `M & 4`: count × (flags u8 (only bit 0); u32; u8; varint if flag); i64; u8.

*(unverified)*

## Names
- `0x4536` other player: actor id (varint), two more varints, then within the next 10 bytes a marker byte `0x07` or `0x37`, followed by a nickname (varint length 1–72 + UTF-8). The marker has to be found by scanning, so this layout is only partly understood. *(unverified)*
- `0x3336` own character: actor id (varint), then a marker `0x07`/`0x0F`/`0x37` within 10 bytes, nickname as above, then server id (u16) and class (u32). Scanned the same way. *(unverified)*

## Regions
KR/TW and global (WW) servers differ mainly in skill-code numbering; a few opcodes are region-specific. Everything above is the shared layout. **Target region: global (WW).** For `0x0438`/`0x0538` the field layout is the same; v1 doesn't need skill codes (no per-skill breakdown, and heals are detected from HP changes). *(unverified)*

**Skill classes (global):** class skills have 8-digit codes whose first two digits name the class (e.g. 16130004 → 16): each player's class skills share them, and different classes in a party use different ones. 7-digit and shorter codes are common skills (potions, items). *(likely, from recordings)*

**Summons without a spawn:** some summons act without any `0x4136` naming their owner (seen: a party member's three summons, each using that member's class skills, never acting on themselves). The meter credits such an actor to the one party member of its skill class. *(likely)*

## Open questions
- Whether any region-specific opcode outside the v1 set matters on global servers.
- Party member removal: no dedicated message is known; a new `0x0092` list replaces the old one.
- Summons are linked to their owner by the spawn's owner field and, for ticks, the tick's real source (field 10). Other summon kinds may need more.
- Meaning of the unknown fields; none are needed for v1.
