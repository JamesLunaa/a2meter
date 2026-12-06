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


def test_entropy_plain_game_flow(game_pcap, capsys):
    out = run(capsys, "entropy", str(game_pcap), "--flow", "3", "--windows")
    assert "verdict:" in out and "⚠" not in out


def test_entropy_warns_on_encrypted(tmp_path, capsys):
    import random

    from pcapgen import TcpConn, write

    rng = random.Random(9)
    conn = TcpConn(("192.168.1.10", 50001), ("203.0.113.7", 7777)).handshake()
    for _ in range(300):
        conn.send(rng.choice(["c2s", "s2c"]), rng.randbytes(rng.randint(40, 400)))
    path = write(tmp_path / "enc.pcap", conn.frames)
    out = run(capsys, "entropy", str(path), "--flow", "1")
    assert out.count("LIKELY ENCRYPTED") == 2
    assert "⚠ Looks encrypted" in out


def test_decompress_hex(capsys):
    import zlib

    out = run(capsys, "decompress", "--hex", (b"\xaa\xbb" + zlib.compress(b"hello hello hello hello")).hex())
    assert "zlib at +2: " in out
    assert "|hello hello hell|" in out


def test_decompress_flow(game_pcap, capsys):
    out = run(capsys, "decompress", str(game_pcap), "--flow", "3")
    assert out.count("verdict: nothing decompressed") == 2


def test_frames(game_pcap, capsys):
    out = run(capsys, "frames", str(game_pcap), "--flow", "3")
    assert out.count("verdict: u16le+hdr parses cleanly") == 2
    assert "[0e 00] 21 04 ef be 00 00 d2 04 00 00 01 00" in out


def test_near_marker_single(game_pcap, capsys):
    out = run(capsys, "near-marker", str(game_pcap), "--marker", "2", "--window", "400ms")
    assert "framing c2s: u16le+hdr, s2c: u16le+hdr" in out
    assert 'M2 "cast 2" at +4.000s' in out
    assert "S→C 2104  ×1 here, ×3 in flow, sizes 14" in out
    assert re.search(r"\+0\.2\d0s\s+14B  0e 00 21 04 ef be 00 00 15 05 00 00 01 00", out)
    assert "C→S 1000  ×1 here, ×3 in flow" in out


def test_near_marker_many(game_pcap, capsys):
    out = run(capsys, "near-marker", str(game_pcap), "--marker", "all", "--window", "400ms")
    assert re.search(r"S→C\s+2104\s+3/3\s+3\s+3", out)
    assert "0100" not in out  # the welcome message is not near any marker


def test_diff_table_and_compare(game_pcap, capsys):
    out = run(capsys, "diff", str(game_pcap), "--dir", "s2c")
    assert re.search(r"S→C\s+2104\s+3\s+14", out)
    out = run(capsys, "diff", str(game_pcap), "--opcode", "2104", "--field", "8:u32le")
    assert "changing bytes: +8, +9, +10" in out
    assert [int(x) for x in re.findall(r"8:u32le=(\d+)", out)] == DAMAGES
    assert 'M3 "cast 3" +' in out


def test_diff_marker_filter(game_pcap, capsys):
    out = run(capsys, "diff", str(game_pcap), "--opcode", "2104", "--marker", "1", "--window", "400ms", "--field", "8:u32le")
    assert re.findall(r"8:u32le=(\d+)", out) == ["1234"]
