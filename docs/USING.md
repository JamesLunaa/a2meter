# Running a2meter on Windows

## One-time
1. **Npcap** must be installed. If another meter or Wireshark works on your PC, it already is. Otherwise get it from <https://npcap.com> and install with default options.
2. Download `a2meter-cli.exe`: on GitHub, open **Actions** → latest **ci** run → **Artifacts** → `a2meter-cli-windows` (a zip with the exe). Put it in its own folder, e.g. `C:\a2meter\`.
3. The exe isn't code-signed, so Windows SmartScreen may warn: **More info → Run anyway**.

## Each session
1. Double-click `a2meter-cli.exe`. It waits for Aion 2, then shows the current fight and refreshes every second.
2. Play normally. To compare, keep your usual meter running too and screenshot its result at the end of a fight.
3. When done, click the a2meter window and press **Ctrl+C**. It prints every fight, then **Enter** closes it.

It only reads traffic (receive-only, filtered to the game servers) and never connects anywhere.

## Sending results back
Everything is in the `recordings` folder next to the exe:
- `a2meter_<date>_<time>.pcap`: the raw game traffic of the session
- `a2meter_<date>_<time>.encounters.json`: what a2meter computed

Copy both (plus the reference screenshots) into `captures/` on the Arch laptop. They stay out of git.

## If something's wrong
- **"Npcap is not installed"**: install Npcap (step 1).
- **"can't open capture"**: Npcap was installed with "restrict to administrators". Right-click the exe → **Run as administrator**.
- **Stuck on "Waiting for AION2.exe"** while the game runs: tell me. The process name may differ.
- **Wrong network adapter**: run `a2meter-cli devices` in a terminal and pass part of the right adapter's name: `a2meter-cli live --device "Wi-Fi"`.
