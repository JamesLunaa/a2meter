"""Build `data/npc-names.json` (mob code → name, boss) from MetaBot.GG's AION 2 pages.

MetaBot.GG reads its data from the AION 2 global client; its terms allow reuse with a link
to the page the data came from, so every entry keeps its source page. Pages are fetched
politely (one request per second) and cached, so re-runs only fetch what's missing.

Names you gave in the app (Settings → NPC names → Export) can be merged in with `--merge`;
they win over the fetched ones.
"""

import html
import json
import re
import sys
import time
import urllib.request
from dataclasses import dataclass
from pathlib import Path

SITE = "https://metabot.gg"
SITEMAP = f"{SITE}/sitemaps/aion-2-en.xml"
INDEX_PAGES = ("/en/aion-2/bosses", "/en/aion-2/monsters")
USER_AGENT = "a2meter-npc-names/1 (personal combat meter; one request per second)"
DELAY_S = 1.0

# <img ... src="/web/aion2/npcs/2300810.webp" ... alt="Tiere – AION 2 portrait">
# (the src may be URL-encoded inside /api/image?src=...)
PORTRAIT = re.compile(
    r'<img\b[^>]*?npcs(?:/|%2F)(\d{7})\.webp[^>]*?\balt="([^"]*?) – AION 2 portrait"'
)
# boss headings in a dungeon's boss guide and walkthrough
BOSS_NAME = re.compile(r'(?:bossH"><a\b[^>]*>|wBossName"[^>]*>)([^<]+)</a>')
# a walkthrough boss in the page's embedded data, keyed by its code (some bosses have
# artwork portraits, so their code appears only here):
# ["$","div","2300812",{"className":"..._wBossRow",...,"alt":"Vakron – AION 2 portrait"
BOSS_ROW = re.compile(
    r'"div","(\d{7})",\{"className":"[^"]*wBossRow"(?:(?!wBossRow).){0,600}?'
    r'"alt":"([^"]*?) – AION 2 portrait"',
    re.S,
)


@dataclass
class Npc:
    name: str | None
    boss: bool
    source: str


def parse_page(text: str, source: str, *, all_bosses: bool = False) -> dict[int, Npc]:
    """Mob codes and names on one page. On a dungeon page, every code whose name is one of
    the page's bosses is a boss (harder difficulties use other codes for the same boss)."""
    bosses = {html.unescape(n).strip() for n in BOSS_NAME.findall(text)}
    found: dict[int, Npc] = {}
    for code, name in BOSS_ROW.findall(text.replace('\\"', '"')):
        name = html.unescape(name).strip()
        if name:
            found.setdefault(int(code), Npc(name, True, source))
            bosses.add(name)
    for code, name in PORTRAIT.findall(text):
        name = html.unescape(name).strip()
        if name and int(code) not in found:
            found[int(code)] = Npc(name, all_bosses or name in bosses, source)
    return found


def merge(into: dict[int, Npc], new: dict[int, Npc]) -> None:
    for code, npc in new.items():
        old = into.get(code)
        if old is None:
            into[code] = npc
        elif npc.boss and not old.boss:
            old.boss = True


def page_paths(sitemap: str) -> list[str]:
    locs = re.findall(r"<loc>([^<]+)</loc>", sitemap)
    dungeons = sorted(
        loc.removeprefix(SITE) for loc in locs if "/en/aion-2/dungeons/" in loc
    )
    return [*INDEX_PAGES, *dungeons]


class Fetcher:
    def __init__(self, cache: Path):
        self.cache = cache
        self.last = 0.0

    def get(self, path: str) -> str:
        file = self.cache / (path.strip("/").replace("/", "_") + ".html")
        if file.exists():
            return file.read_text(encoding="utf-8")
        wait = self.last + DELAY_S - time.monotonic()
        if wait > 0:
            time.sleep(wait)
        req = urllib.request.Request(SITE + path, headers={"User-Agent": USER_AGENT})
        with urllib.request.urlopen(req, timeout=30) as resp:
            text = resp.read().decode("utf-8", errors="replace")
        self.last = time.monotonic()
        self.cache.mkdir(parents=True, exist_ok=True)
        file.write_text(text, encoding="utf-8")
        return text


def load(path: Path) -> dict[int, Npc]:
    """Reads this tool's output."""
    data = json.loads(path.read_text(encoding="utf-8"))
    return {
        int(code): Npc(e.get("name"), bool(e.get("boss", False)), e.get("source", "user"))
        for code, e in data["npcs"].items()
    }


def apply_user(npcs: dict[int, Npc], path: Path) -> int:
    """Applies the app's export (`{"npcs": {code: {"name"?, "boss"?}}}`): given fields win.
    Returns how many entries it had."""
    data = json.loads(path.read_text(encoding="utf-8"))
    for code, e in data["npcs"].items():
        npc = npcs.setdefault(int(code), Npc(None, False, "user"))
        if e.get("name"):
            npc.name = e["name"]
            npc.source = "user"
        if "boss" in e:
            npc.boss = bool(e["boss"])
    return len(data["npcs"])


def dump(npcs: dict[int, Npc]) -> str:
    """One entry per line, sorted by code, so diffs stay readable."""
    lines = [
        f"  {json.dumps(str(code))}: "
        + json.dumps({"name": n.name, "boss": n.boss, "source": n.source}, ensure_ascii=False)
        for code, n in sorted(npcs.items())
    ]
    return (
        "{\n"
        '"about": "AION 2 NPC names by mob code. Fetched from MetaBot.GG (https://metabot.gg/en/aion-2), '
        'which reads the AION 2 global client; each entry links its source page. Names are the game\'s '
        'own text. Entries with source \\"user\\" were named in a2meter.",\n'
        '"npcs": {\n' + ",\n".join(lines) + "\n}\n}\n"
    )


def run(args) -> int:
    npcs: dict[int, Npc] = {}
    if not args.no_fetch:
        fetch = Fetcher(Path(args.cache))
        paths = page_paths(fetch.get("/sitemaps/aion-2-en.xml"))
        for i, path in enumerate(paths, 1):
            try:
                text = fetch.get(path)
            except OSError as e:
                print(f"  {path}: {e}", file=sys.stderr)
                continue
            merge(npcs, parse_page(text, SITE + path, all_bosses=path == "/en/aion-2/bosses"))
            print(f"\r{i}/{len(paths)} pages, {len(npcs)} NPCs", end="", file=sys.stderr)
        print(file=sys.stderr)
    out = Path(args.out)
    if args.no_fetch and out.exists():
        npcs = load(out)
    for extra in args.merge:
        print(f"merged {apply_user(npcs, Path(extra))} entries from {extra}")
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(dump(npcs), encoding="utf-8")
    bosses = sum(n.boss for n in npcs.values())
    print(f"wrote {out}: {len(npcs)} NPCs, {bosses} bosses")
    return 0


def add_parser(sub) -> None:
    p = sub.add_parser("npc-names", help="build data/npc-names.json from MetaBot.GG")
    p.add_argument("--out", default="data/npc-names.json")
    p.add_argument("--cache", default=".cache/metabot", help="page cache folder")
    p.add_argument(
        "--merge", action="append", default=[], metavar="FILE",
        help="names exported from the app (wins over fetched names); repeatable",
    )
    p.add_argument(
        "--no-fetch", action="store_true",
        help="don't fetch; only merge into the existing --out file",
    )
    p.set_defaults(func=run)
