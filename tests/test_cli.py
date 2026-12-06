import re

from conftest import DAMAGES

from a2tools.cli import main


def run(capsys, *argv):
    assert main(list(argv)) == 0
    return capsys.readouterr().out


def test_streams_flags_game_flow(game_pcap, capsys):
    out = run(capsys, "streams", str(game_pcap))
    assert "3 flows" in out
    assert re.search(r"★#3\s+TCP\s+192\.168\.1\.10:50001\s+203\.0\.113\.7:7777", out)
    assert "likely game flow #3" in out
    assert "★#2" not in out and "★#1" not in out


def test_dump_interleaves_markers(game_pcap, capsys):
    out = run(capsys, "dump", str(game_pcap), "--flow", "3")
    assert '==== M1 "cast 1"' in out
    assert out.index('M2 "cast 2"') < out.index("15 05 00 00")  # 1301 after its marker
    assert "S→C" in out and "C→S" in out
    assert "|..hi|" in out or "hi" in out


def test_dump_direction_and_window(game_pcap, capsys):
    out = run(capsys, "dump", str(game_pcap), "--flow", "3", "--dir", "s2c", "--start", "3.5", "--end", "4.5")
    assert "C→S" not in out.split("\n\n", 1)[1]
    assert "15 05 00 00" in out  # damage 1301 at ~+4.25s
    assert "d2 04 00 00" not in out  # damage 1234 at ~+2.25s is outside the window


def test_find_single_value(game_pcap, capsys):
    out = run(capsys, "find", str(game_pcap), "--value", "98765")
    assert "u32le [cd 81 01 00]: 1 hit(s)" in out
    assert re.search(r'#3 S→C \+6\.2\d+s @0x\w+ pkt\+8\s+\[M3 "cast 3" \+0\.2\d0s\]', out)
    assert "[cd 81 01 00]" in out


def test_find_survives_out_of_order_packets(game_pcap, capsys):
    out = run(capsys, "find", str(game_pcap), "--value", "1301", "--flow", "3")
    assert "u32le [15 05 00 00]: 1 hit(s)" in out


def test_find_summary(game_pcap, capsys):
    argv = ["find", str(game_pcap)] + [a for d in DAMAGES for a in ("--value", str(d))]
    out = run(capsys, *argv)
    summary = out.split("== summary")[1]
    assert re.search(r"u32le\s+3/3\s+in #3 S→C \(3\)", summary)


def test_find_not_found(game_pcap, capsys):
    out = run(capsys, "find", str(game_pcap), "--value", "424242")
    assert "not found" in out
