import random
import struct

import pytest

from a2tools.encodings import varint
from a2tools.framing import Scheme, all_schemes, detect, frame
from a2tools.messages import choose_framing, parse_duration, parse_markers_spec, split
from a2tools.reassembly import Segment, collect_udp, reassemble_tcp


def msg(rng, op=0x0421):
    body = struct.pack("<H", op) + rng.randbytes(rng.randint(4, 60))
    return struct.pack("<H", len(body) + 2) + body


def tcp_stream(packets, syn=True):
    segs = [Segment(0, 999, 0x02, b"")] if syn else []
    seq = 1000
    for i, p in enumerate(packets):
        segs.append(Segment(i + 1, seq, 0x10, p))
        seq += len(p)
    return reassemble_tcp("s2c", segs)


def packets_of(messages, rng, per_packet=(1, 4)):
    out, i = [], 0
    while i < len(messages):
        n = rng.randint(*per_packet)
        out.append(b"".join(messages[i : i + n]))
        i += n
    return out


def test_scheme_names_roundtrip():
    for s in all_schemes():
        assert Scheme.parse(s.name) == s
    with pytest.raises(ValueError):
        Scheme.parse("u24le")


def test_read_kinds():
    assert Scheme("u16le", inclusive=True).read(b"\x06\x00abcd", 0) == (2, 6)
    assert Scheme("u16be").read(b"\x00\x04abcd", 0) == (2, 6)
    assert Scheme("u32le").read(b"\x02\x00\x00\x00ab", 0) == (4, 6)
    assert Scheme("varint").read(varint(300) + b"x" * 300, 0) == (2, 302)
    assert Scheme("u16le", offset=2).read(b"\xaa\xbb\x02\x00xy", 0) == (4, 6)
    assert Scheme("u16le", inclusive=True).read(b"\x01\x00", 0) is None  # shorter than its header


def test_detect_clean_tcp():
    rng = random.Random(1)
    messages = [msg(rng) for _ in range(300)]
    best = detect(tcp_stream(packets_of(messages, rng)))[0]
    assert best.scheme.name == "u16le+hdr"
    assert best.clean and best.coverage == 1.0 and best.aligned == 1.0
    assert len(best.messages) == 300


def test_detect_varint_and_offset_length():
    rng = random.Random(2)
    v = [varint(n) + rng.randbytes(n) for n in (rng.randint(1, 300) for _ in range(200))]
    assert detect(tcp_stream(packets_of(v, rng)))[0].scheme.name == "varint"

    op_first = []
    for _ in range(200):
        body = rng.randbytes(rng.randint(4, 80))
        op_first.append(struct.pack(">HH", 0x0100 + rng.randint(0, 5), len(body)) + body)
    assert detect(tcp_stream(packets_of(op_first, rng)))[0].scheme.name == "u16be@2"


def test_mid_stream_start_and_gap_resync():
    rng = random.Random(3)
    messages = [msg(rng) for _ in range(200)]
    packets = packets_of(messages, rng, (1, 1))
    # capture starts 5 bytes into a message; one packet lost in the middle
    first = packets[0][5:]
    segs, seq = [], 1000
    for i, p in enumerate([first] + packets[1:]):
        if i != 100:
            segs.append(Segment(i, seq, 0x10, p))
        seq += len(p)
    stream = reassemble_tcp("s2c", segs)
    assert len(stream.gaps) == 1
    f = frame(Scheme("u16le", inclusive=True), stream)
    assert f.skipped == len(first)
    assert len(f.messages) == 198
    assert f.clean


def test_random_data_has_no_clean_scheme():
    rng = random.Random(4)
    stream = tcp_stream([rng.randbytes(rng.randint(20, 300)) for _ in range(300)])
    best = detect(stream)[0]
    assert not best.clean
    assert best.aligned < 0.1


def test_udp_exact_datagrams():
    rng = random.Random(5)
    dgrams = [b"".join(msg(rng) for _ in range(rng.randint(1, 3))) for _ in range(100)]
    stream = collect_udp("s2c", [Segment(i, 0, 0, d) for i, d in enumerate(dgrams)])
    best = detect(stream)[0]
    assert best.scheme.name == "u16le+hdr" and best.aligned == 1.0


def test_split_and_choose_framing():
    rng = random.Random(6)
    messages = [msg(rng, op=0x0421 + i % 3) for i in range(60)]
    stream = tcp_stream(packets_of(messages, rng))
    scheme = choose_framing(stream, "auto")
    assert scheme.name == "u16le+hdr"
    out = split(stream, scheme)
    assert [m.data for m in out] == messages
    assert out[0].opcode(2, 2) == "2104"
    assert choose_framing(stream, "packet") is None
    assert len(split(stream, None)) == len(stream.chunks)
    noise = tcp_stream([rng.randbytes(100) for _ in range(50)])
    assert choose_framing(noise, "auto") is None


def test_parse_helpers():
    assert parse_duration("500ms") == 0.5
    assert parse_duration("2s") == 2.0
    assert parse_duration("0.25") == 0.25
    assert parse_markers_spec("2", 5) == [2]
    assert parse_markers_spec("1-3,5", 5) == [1, 2, 3, 5]
    assert parse_markers_spec("all", 3) == [1, 2, 3]
    with pytest.raises(SystemExit):
        parse_markers_spec("6", 5)
