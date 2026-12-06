"""Capture marker hotkey for Windows.

Press a global hotkey (F8 by default) during a capture to write a timestamp
to `<capture>.markers.txt`. Timestamps come from `time.time()`, the same
system clock Npcap uses for packet timestamps, so markers line up with packets.

Usage (Windows, Python 3.13+, standard library only):

    py marker.py captures\\20261206_1530_scarecrow-single
    py marker.py captures\\20261206_1530_scarecrow-single.pcapng --key ctrl+F8

While it runs:
    - Press the hotkey (works while the game has focus) to write a marker.
    - Type a label in this console and press Enter. The next marker gets it.
    - Ctrl+C to quit.

File format: one marker per line, `<unix seconds with microseconds>\\t<label>`.
Lines starting with `#` are comments.
"""

import argparse
import sys
import threading
import time
from pathlib import Path

CAPTURE_SUFFIXES = (".pcapng", ".pcap")
MODIFIERS = {"alt": 0x0001, "ctrl": 0x0002, "shift": 0x0004}
MOD_NOREPEAT = 0x4000
VK_F1 = 0x70
WM_HOTKEY = 0x0312
PM_REMOVE = 0x0001
QS_ALLINPUT = 0x04FF
HOTKEY_ID = 1


def markers_path(capture: str) -> Path:
    """`captures/x.pcapng` or `captures/x` -> `captures/x.markers.txt`."""
    path = Path(capture)
    if path.suffix.lower() in CAPTURE_SUFFIXES:
        path = path.with_suffix("")
    return path.with_name(path.name + ".markers.txt")


def parse_hotkey(spec: str) -> tuple[int, int]:
    """Parse `F8` or `ctrl+shift+F8` into (RegisterHotKey modifiers, virtual key)."""
    *mod_names, key = spec.lower().replace(" ", "").split("+")
    mods = MOD_NOREPEAT
    for name in mod_names:
        if name not in MODIFIERS:
            raise ValueError(f"unknown modifier {name!r} (use ctrl, alt, shift)")
        mods |= MODIFIERS[name]
    if key.startswith("f") and key[1:].isdigit() and 1 <= int(key[1:]) <= 24:
        return mods, VK_F1 + int(key[1:]) - 1
    raise ValueError(f"unsupported key {key!r} (use F1-F24)")


def format_marker(ts: float, label: str) -> str:
    label = " ".join(label.split())
    return f"{ts:.6f}\t{label}\n"


class MarkerFile:
    def __init__(self, path: Path):
        self.path = path
        self.count = 0
        self.pending_label = ""
        self.lock = threading.Lock()
        if path.exists():
            with path.open(encoding="utf-8") as f:
                self.count = sum(1 for line in f if line.strip() and not line.startswith("#"))
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open("w", encoding="utf-8") as f:
                f.write(f"# a2meter markers for {path.name.removesuffix('.markers.txt')}\n")
                f.write("# format: <unix_time_seconds>\\t<label>\n")

    def set_label(self, label: str) -> None:
        with self.lock:
            self.pending_label = label

    def write(self, ts: float) -> tuple[int, str]:
        with self.lock:
            label, self.pending_label = self.pending_label, ""
            self.count += 1
            with self.path.open("a", encoding="utf-8") as f:
                f.write(format_marker(ts, label))
            return self.count, label


def read_labels(markers: MarkerFile) -> None:
    while True:
        try:
            line = input()
        except (EOFError, KeyboardInterrupt):
            return
        if line.strip():
            markers.set_label(line.strip())
            print(f"  next marker label: {line.strip()!r}")


def beep() -> None:
    import winsound

    threading.Thread(target=winsound.Beep, args=(1200, 60), daemon=True).start()


def run(markers: MarkerFile, hotkey: str, quiet: bool) -> int:
    import ctypes
    from ctypes import wintypes

    user32 = ctypes.WinDLL("user32", use_last_error=True)
    mods, vk = parse_hotkey(hotkey)
    if not user32.RegisterHotKey(None, HOTKEY_ID, mods, vk):
        print(f"Could not register {hotkey}: another program is using it. Try --key F9.", file=sys.stderr)
        return 1

    print(f"Writing markers to {markers.path}")
    print(f"Press {hotkey} to mark. Type a label + Enter to label the next marker. Ctrl+C to quit.")
    threading.Thread(target=read_labels, args=(markers,), daemon=True).start()

    msg = wintypes.MSG()
    try:
        while True:
            # Short timeout so Ctrl+C is handled promptly.
            user32.MsgWaitForMultipleObjects(0, None, False, 200, QS_ALLINPUT)
            while user32.PeekMessageW(ctypes.byref(msg), None, 0, 0, PM_REMOVE):
                if msg.message == WM_HOTKEY and msg.wParam == HOTKEY_ID:
                    ts = time.time()
                    n, label = markers.write(ts)
                    clock = time.strftime("%H:%M:%S", time.localtime(ts)) + f".{int(ts % 1 * 1000):03d}"
                    print(f"#{n} {clock} {label}")
                    if not quiet:
                        beep()
    except KeyboardInterrupt:
        pass
    finally:
        user32.UnregisterHotKey(None, HOTKEY_ID)
    print(f"Done. {markers.count} markers in {markers.path}")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Write capture markers on a global hotkey.")
    parser.add_argument("capture", help="capture file name, with or without .pcapng")
    parser.add_argument("--key", default="F8", help="hotkey, e.g. F8 or ctrl+F8 (default F8)")
    parser.add_argument("--quiet", action="store_true", help="no beep on marker")
    args = parser.parse_args(argv)

    if sys.platform != "win32":
        print("marker.py only runs on Windows.", file=sys.stderr)
        return 1
    if sys.version_info < (3, 13):
        print("Warning: Python < 3.13 on Windows has ~16 ms clock resolution. Use 3.13+.", file=sys.stderr)
    try:
        parse_hotkey(args.key)
    except ValueError as e:
        parser.error(str(e))
    return run(MarkerFile(markers_path(args.capture)), args.key, args.quiet)


if __name__ == "__main__":
    raise SystemExit(main())
