# Analyzing captures (on Arch)

Put each capture set in `captures/`: `<name>.pcapng`, `<name>.markers.txt`, `<name>.notes.txt`. All commands run from the repo root with `uv run a2 <command> --help` for options.

## Workflow

### 1. Find the game flow
```
uv run a2 streams captures/<name>.pcapng
```
★ marks likely game flows. There may be more than one (world, dungeon instance, PvP). Note the flow number `N`.

### 2. Plain, compressed or encrypted?
```
uv run a2 entropy captures/<name>.pcapng --flow N
uv run a2 decompress captures/<name>.pcapng --flow N
```
- **PLAIN / MIXED**: go on.
- **COMPRESSED**: note the codec and offset in `docs/PROTOCOL.md`. Later tools will need a decompress step first.
- **LIKELY ENCRYPTED**: stop. Per project rules, decide with the user before anything else.
- Use the `login` capture for this: it contains the start of the connection.

### 3. Find known values (the main tool)
Use the damage numbers from `<name>.notes.txt` (the `scarecrow-single` capture):
```
uv run a2 find captures/<name>.pcapng --flow N --value 1234 --value 1301 --value 1288
```
The summary shows which encoding matched every value and at which packet offset. A real damage field should:
- match all values in one encoding
- sit at the same offset in the same kind of message
- appear shortly after each marker

### 4. Work out the framing
```
uv run a2 frames captures/<name>.pcapng --flow N
```
A clean scheme has ~100% coverage and a high pkt-aligned share. Record it in `docs/PROTOCOL.md`.

### 5. Look around markers
```
uv run a2 near-marker captures/<name>.pcapng --marker all --window 500ms   # opcodes near every marker
uv run a2 near-marker captures/<name>.pcapng --marker 3 --window 500ms     # details for one
```
Opcodes seen near every marker but rarely elsewhere are the candidates. `--framing packet` treats each packet as a message, if no framing is known yet.

### 6. Compare messages of one opcode
```
uv run a2 diff captures/<name>.pcapng                                         # opcode table
uv run a2 diff captures/<name>.pcapng --opcode 2104 --field 8:u32le --marker all
```
`~~` marks bytes that change. `--field OFFSET:TYPE` decodes a field on every row; check it against the notes.

### 7. Raw view
```
uv run a2 dump captures/<name>.pcapng --flow N --start 12.0 --end 13.5
```

## Recording findings
Write every finding in `docs/PROTOCOL.md` with **confirmed**, **likely** or **guess**, plus the capture and marker it came from.
