# Capturing Aion 2 traffic on Windows

> **Mostly superseded:** `a2meter-cli.exe` records game traffic automatically. See [USING.md](USING.md). This manual Wireshark guide is only needed for traffic a2meter doesn't capture.

These captures are what we use to work out the protocol. Everything stays on your PC. Captures may contain session tokens, so never share or commit them (`captures/` is gitignored).

## 1. One-time setup

1. **Wireshark + Npcap.** Download Wireshark from <https://www.wireshark.org/download.html> and run the installer. When it offers to install **Npcap**, keep it ticked. Npcap's default options are fine.
2. **Python 3.13+** (for the marker script). Install it from <https://www.python.org/downloads/> or with `winget install Python.Python.3.14`. Version 3.13 or later is needed for microsecond timestamps.
3. **Marker script.** Copy `tools/marker.py` from this repo to the Windows PC, for example to `C:\a2cap\marker.py`. It has no dependencies.
4. Make a folder for captures, for example `C:\a2cap\captures`.

## 2. Find the game server

Do this once while you're in the game world, then again inside a dungeon and in PvP. Instances may use a different server.

**Get the game's process name.** In Task Manager → **Details**, find the Aion 2 game process and note its **Name** and **PID**.

**Option A: Resource Monitor.**
1. Press Win+R, type `resmon`, then Enter.
2. Open the **Network** tab and tick the Aion 2 process under *Processes with Network Activity*.
3. Under **TCP Connections**, note the **Remote Address** and **Remote Port**. The one that's busy while you fight is the game server.

**Option B: command line.** In an **Administrator** terminal, run:

```
netstat -bno
```

Find the game's exe name in brackets. The connection lines just above it belong to the game.

Alternatively, use PowerShell with the PID from Task Manager:

```powershell
Get-NetTCPConnection -OwningProcess <PID> | Format-Table RemoteAddress,RemotePort,State
Get-NetUDPEndpoint  -OwningProcess <PID> | Format-Table LocalAddress,LocalPort
```

Write the IPs and ports in your notes file (see below). The `streams` tool finds the game flow on its own too, so these notes are just a cross-check.

## 3. Wireshark settings

1. Open Wireshark → **Capture → Options**.
2. **Input:** select your active network adapter (Ethernet or Wi-Fi; it's the one whose traffic graph is moving).
3. **Capture filter.** Use a broad filter so that dungeon or PvP servers on other IPs are still captured:
   ```
   not port 53 and not port 80 and not port 443 and not broadcast and not multicast
   ```
   If step 2 showed the game itself using port 80 or 443, drop that port from the filter.
4. **Output:** set the file to `C:\a2cap\captures\<name>.pcapng` (see the naming rule below) with format **pcapng**. Leave "Create a new file automatically" off. If you forget this step, use **File → Save As** after stopping instead.
5. Optional: under **Options**, turn off "Update list of packets in real time" to save CPU.

To keep captures small and clean, close browsers, Discord and anything streaming before you start.

## 4. File naming

```
YYYYMMDD_HHMM_<scenario>.pcapng
```

Use lowercase, with hyphens inside the scenario name, for example `20261206_1530_scarecrow-single.pcapng`.

Keep these files next to each capture, with the same base name:

| File | What |
|---|---|
| `<name>.pcapng` | the capture |
| `<name>.markers.txt` | written by `marker.py` |
| `<name>.notes.txt` | your notes: what you did, damage numbers, server IPs, reference meter totals |
| `<name>.mp4` (optional) | screen recording (Win+Alt+R with Xbox Game Bar), useful for reading damage numbers later |

## 5. Routine for every capture

1. Get to the point just before the action. **Start capturing at character select if you can.** Then the capture includes the very first bytes of the game connection, which makes framing and encryption much easier to analyze.
2. Start the marker script:
   ```
   cd C:\a2cap
   py marker.py captures\20261206_1530_scarecrow-single
   ```
3. Start the Wireshark capture (blue shark-fin button).
4. Play the scenario and press **F8** at the moments described below. To label the next marker, Alt+Tab to the marker console, type the label and press Enter, then press F8 when it happens. Unlabeled markers are fine. Just keep their order in your notes.
5. Stop Wireshark (red square), then Ctrl+C in the marker console.
6. If a reference meter was running, screenshot its result.
7. Copy everything to the Arch laptop into `a2meter/captures/`.

If F8 is bound in the game, use another key with `--key F9` or `--key ctrl+F8`.

## 6. Capture plan (in this order)

### 0. Login (about 2 minutes) — `login`
Start the capture **before launching the game**, then log in, pick a character and stand in the world for 30 seconds. Press F8 at *character select* and again at *in world*. This shows us the handshake, which tells us whether there's a key exchange (encryption).

### 1. Scarecrow, one skill × 10 — `scarecrow-single`
- Pick a skill that hits **once**: no multi-hit, no damage over time.
- Press F8 **right before each cast**, then cast. Wait about 2 seconds between casts.
- In the notes, write each damage number in order, and whether it was a crit or another hit type. A screen recording makes this much easier.
- This is the most important capture. `find` searches it for those exact numbers.

### 2. Scarecrow, normal rotation (about 1 minute) — `scarecrow-rotation`
F8 at the start and at the end. Write down the total damage if the game or a reference meter shows it.

### 3. Party dungeon with a healer — `dungeon-<name>`
- F8 with labels at each boss pull and each boss kill, for example `boss1 pull` and `boss1 dead`.
- In the notes, list the party members' names and classes, and who the healer is.
- Screenshot the reference meter after each boss, if you use one.

### 4. A fight where someone dies — `death`
Press F8 as close to the death as you can. Note who died and what killed them.

### 5. Short PvP fight — `pvp`
F8 at the start and the end. Note the opponents' classes and who won.

## 7. Notes file template

```
scenario: scarecrow-single
character: <name> / <class> / <level>
server ips: 1.2.3.4:5678 (world), ...
skill: <skill name>
markers / damage:
  1: 1234
  2: 1301 crit
  ...
reference total: ...
anything odd: ...
```
