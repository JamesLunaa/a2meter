import json

from a2tools import npcnames

DUNGEON = """
<h3>Boss guide</h3><ol>
<li><img class="x_portrait" src="/web/aion2/npcs/2300810.webp" alt="Tiere – AION 2 portrait" width="40"/>
<h4 class="x_bossH"><a href="/en/aion-2/monsters/tiere-lv86">Tiere</a></h4></li>
</ol>
<table><tr><td><img src="/api/image?src=https%3A%2F%2Fmetabot.gg%2Fweb%2Faion2%2Fnpcs%2F2320810.webp&amp;w=64" alt="Tiere – AION 2 portrait"/></td></tr>
<tr><td><img src="/web/aion2/npcs/2300805.webp" alt="Wind Element – AION 2 portrait"/></td></tr>
<tr><td><img src="/web/aion2/npcs/2300806.webp" alt="Kromede&#x27;s Guard – AION 2 portrait"/></td></tr></table>
"""


def test_parse_dungeon_page():
    found = npcnames.parse_page(DUNGEON, "src")
    assert {c: (n.name, n.boss) for c, n in found.items()} == {
        2300810: ("Tiere", True),
        2320810: ("Tiere", True),  # another difficulty of the same boss
        2300805: ("Wind Element", False),
        2300806: ("Kromede's Guard", False),
    }


def test_parse_marks_everything_on_the_bosses_page():
    found = npcnames.parse_page(DUNGEON, "src", all_bosses=True)
    assert all(n.boss for n in found.values())


def test_merge_keeps_first_name_and_any_boss_flag():
    npcs = {1: npcnames.Npc("A", False, "p1")}
    npcnames.merge(npcs, {1: npcnames.Npc("B", True, "p2"), 2: npcnames.Npc("C", False, "p2")})
    assert npcs[1] == npcnames.Npc("A", True, "p1")
    assert npcs[2].name == "C"


def test_page_paths():
    sitemap = (
        "<loc>https://metabot.gg/en/aion-2/dungeons/b</loc>"
        "<loc>https://metabot.gg/en/aion-2/items/x</loc>"
        "<loc>https://metabot.gg/en/aion-2/dungeons/a</loc>"
    )
    assert npcnames.page_paths(sitemap) == [
        *npcnames.INDEX_PAGES,
        "/en/aion-2/dungeons/a",
        "/en/aion-2/dungeons/b",
    ]


def test_user_export_wins_and_roundtrips(tmp_path):
    npcs = {2300810: npcnames.Npc("Tiere", True, "https://metabot.gg/x")}
    export = tmp_path / "export.json"
    export.write_text(json.dumps({"npcs": {
        "2300810": {"boss": False},
        "2300812": {"name": "Last Boss", "boss": True},
        "2300999": {"boss": True},
    }}))
    assert npcnames.apply_user(npcs, export) == 3
    assert npcs[2300810] == npcnames.Npc("Tiere", False, "https://metabot.gg/x")
    assert npcs[2300812] == npcnames.Npc("Last Boss", True, "user")
    assert npcs[2300999] == npcnames.Npc(None, True, "user")

    out = tmp_path / "npc-names.json"
    out.write_text(npcnames.dump(npcs))
    assert npcnames.load(out) == npcs


def test_parse_boss_with_artwork_portrait_from_page_data():
    page = (
        r'8a:[\"$\",\"div\",null,{\"className\":\"x_wBoss x_wBossFinal\",\"children\":[[[\"$\",'
        r'\"div\",\"2300812\",{\"className\":\"x_wBossRow\",\"children\":[[\"$\",\"img\",null,'
        r'{\"className\":\"x_wPortrait\",\"src\":\"/web/aion2/npcs/f/mob_eleking_01.webp\",'
        r'\"alt\":\"Vakron – AION 2 portrait\"'
    )
    assert npcnames.parse_page(page, "src") == {2300812: npcnames.Npc("Vakron", True, "src")}
