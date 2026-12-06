import gzip
import random
import zlib

import lz4.block
import lz4.frame
import pytest
from compression import zstd

from a2tools.decompress import probe, try_all
from a2tools.reassembly import Segment, collect_udp, reassemble_tcp

TEXT = b"player hits scarecrow for 1234 damage; " * 8
HEADER = b"\x10\x00\x21\x04"


def raw_deflate(data):
    c = zlib.compressobj(wbits=-15)
    return c.compress(data) + c.flush()


COMPRESSORS = {
    "zlib": zlib.compress,
    "gzip": gzip.compress,
    "deflate": raw_deflate,
    "zstd": zstd.compress,
    "lz4frame": lz4.frame.compress,
    "lz4block": lz4.block.compress,
    "lz4raw": lambda d: lz4.block.compress(d, store_size=False),
}


def stream_of(chunks):
    return collect_udp("s2c", [Segment(i, 0, 0, c) for i, c in enumerate(chunks)])


@pytest.mark.parametrize("codec", COMPRESSORS)
def test_try_all_finds_codec_after_header(codec):
    results = try_all(HEADER + COMPRESSORS[codec](TEXT))
    hit = next(r for r in results if r.codec == codec)
    assert hit.offset == 4
    assert hit.output == TEXT


def test_probe_per_packet_zlib():
    rng = random.Random(1)
    chunks = [HEADER + zlib.compress(TEXT + rng.randbytes(8)) for _ in range(50)]
    p = probe(stream_of(chunks))
    assert p.verdict() == "zlib at pkt+4 in 50/50 packets"


def test_probe_whole_stream_sync_flushed_deflate():
    comp = zlib.compressobj(wbits=-15)
    chunks = [comp.compress(TEXT[: 50 + i]) + comp.flush(zlib.Z_SYNC_FLUSH) for i in range(40)]
    p = probe(stream_of(chunks))
    assert p.verdict() == "whole stream is deflate from @0x0"


def test_probe_lz4_block_over_tcp():
    payload = HEADER + lz4.block.compress(TEXT)
    segs = [Segment(0, 99, 0x02, b"")] + [Segment(i + 1, 100 + i * len(payload), 0x10, payload) for i in range(10)]
    p = probe(reassemble_tcp("s2c", segs))
    assert p.verdict() == "lz4block at pkt+4 in 10/10 packets"


def test_probe_random_finds_nothing():
    rng = random.Random(7)
    chunks = [rng.randbytes(rng.randint(20, 400)) for _ in range(500)]
    assert probe(stream_of(chunks)).verdict() is None


def test_probe_magic_scan_mid_packet():
    blob = zstd.compress(TEXT)
    chunks = [b"\x00" * 30 + blob + b"\x00" * 10]
    p = probe(stream_of(chunks))
    assert p.magic["zstd"][0].offset == 30
