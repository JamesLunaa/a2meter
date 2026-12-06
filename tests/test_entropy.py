import random
import struct
import zlib

from a2tools.entropy import analyze, chi_square_z, random_entropy, shannon
from a2tools.reassembly import Segment, collect_udp


def stream_of(chunks):
    return collect_udp("s2c", [Segment(i, 0, 0, c) for i, c in enumerate(chunks)])


def plain_msgs(rng, n=400):
    out = []
    for _ in range(n):
        dmg = rng.randint(100, 5000)
        out.append(struct.pack("<HHIIH", 14, 0x0421, rng.choice([0xBEEF, 0xCAFE, 0x1234]), dmg, rng.randint(0, 3)))
    return out


def test_shannon_and_random_reference():
    assert shannon(b"") == 0
    assert shannon(b"aaaa") == 0
    assert shannon(bytes(range(256))) == 8
    assert 7.7 < random_entropy(1024) < 7.9
    assert 4.5 < random_entropy(32) < 5.0


def test_chi_square():
    rng = random.Random(3)
    assert abs(chi_square_z(rng.randbytes(100_000))) < 4
    assert chi_square_z(b"\x00" * 10_000 + rng.randbytes(10_000)) > 100


def test_plain_stream():
    r = analyze(stream_of(plain_msgs(random.Random(1))))
    assert r.level == "PLAIN"
    assert r.verdict().startswith("PLAIN")
    assert r.header_positions >= 4


def test_random_stream_is_encrypted():
    rng = random.Random(2)
    r = analyze(stream_of([rng.randbytes(rng.randint(40, 300)) for _ in range(400)]))
    assert r.level == "RANDOM"
    assert r.encrypted


def test_random_bodies_with_plain_header():
    rng = random.Random(4)
    chunks = []
    for _ in range(400):
        body = rng.randbytes(rng.randint(200, 400))
        chunks.append(struct.pack("<HH", len(body) + 4, 0x0001) + body)
    r = analyze(stream_of(chunks))
    assert r.verdict().startswith("RANDOM-LOOKING BODIES")
    assert not r.encrypted


def test_compressed_stream():
    rng = random.Random(5)
    chunks = [b"\x01\x00" + zlib.compress(b"".join(plain_msgs(rng, 30))) for _ in range(100)]
    r = analyze(stream_of(chunks))
    assert r.verdict() == "COMPRESSED: zlib at pkt+2 in 100/100 packets"
    assert not r.encrypted
