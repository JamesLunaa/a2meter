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
| `0x4136` | NPC spawn (mob id, code, HP) | unverified |
| `0x4236` | NPC left view / despawn | unverified |
| `0x3336` | own character identity (actor id, nickname, server, class) | confirmed |
| `0x4536` | other player identity (actor id, nickname) | unverified |
| `0x0092`, `0x0D92`, `0x0297`, `0x0B97` | party member list / profiles / summaries | unverified (layouts not yet read) |
| `0x2A38`, `0x2B38` | buffs (live buff state) | unverified (not needed for v1) |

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

## Names
- `0x4536` other player: actor id (varint), two more varints, then within the next 10 bytes a marker byte `0x07` or `0x37`, followed by a nickname (varint length 1–72 + UTF-8). The marker has to be found by scanning, so this layout is only partly understood. *(unverified)*
- `0x3336` own character: actor id (varint), then a marker `0x07`/`0x0F`/`0x37` within 10 bytes, nickname as above, then server id (u16) and class (u32). Scanned the same way. *(unverified)*

## Regions
KR/TW and global (WW) servers differ mainly in skill-code numbering; a few opcodes are region-specific. Everything above is the shared layout. **Target region: global (WW).** For `0x0438`/`0x0538` the field layout is the same; v1 doesn't need skill codes (no per-skill breakdown, and heals are detected from HP changes). *(unverified)*

## Open questions
- Whether any region-specific opcode outside the v1 set matters on global servers.
- Party list layouts (`0x0092` family). For v1 the party can be inferred from damage sources plus names.
- How summons/pets map to their owner.
- Meaning of the unknown fields; none are needed for v1.
