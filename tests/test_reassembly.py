from a2tools.reassembly import Segment, collect_udp, reassemble_tcp

SYN, ACK = 0x02, 0x10


def seg(ts, seq, payload=b"", flags=ACK):
    return Segment(ts, seq, flags, payload)


def test_in_order_with_syn():
    s = reassemble_tcp("c2s", [seg(0, 99, flags=SYN), seg(1, 100, b"abc"), seg(2, 103, b"def")])
    assert s.data == b"abcdef"
    assert [(c.offset, c.ts, c.length) for c in s.chunks] == [(0, 1, 3), (3, 2, 3)]
    assert s.gaps == []


def test_retransmit_is_dropped():
    s = reassemble_tcp("c2s", [seg(0, 99, flags=SYN), seg(1, 100, b"abc"), seg(2, 100, b"abc"), seg(3, 103, b"d")])
    assert s.data == b"abcd"
    assert len(s.chunks) == 2


def test_out_of_order_uses_ready_time():
    s = reassemble_tcp("c2s", [seg(0, 99, flags=SYN), seg(1, 103, b"def"), seg(2, 100, b"abc")])
    assert s.data == b"abcdef"
    # "def" arrived first but is only readable once "abc" arrives at t=2
    assert [c.ts for c in s.chunks] == [2, 2]


def test_partial_overlap_keeps_new_bytes_only():
    s = reassemble_tcp("c2s", [seg(1, 0, b"abcd"), seg(2, 2, b"cdef")])
    assert s.data == b"abcdef"
    assert s.chunks[1].offset == 4 and s.chunks[1].length == 2


def test_gap_is_recorded():
    s = reassemble_tcp("c2s", [seg(0, 99, flags=SYN), seg(1, 100, b"ab"), seg(2, 110, b"xy")])
    assert s.data == b"abxy"
    assert len(s.gaps) == 1
    assert (s.gaps[0].offset, s.gaps[0].missing) == (2, 8)


def test_no_syn_starts_at_lowest_seq():
    # capture started mid-connection; first packet seen is out of order
    s = reassemble_tcp("s2c", [seg(1, 5003, b"def"), seg(2, 5000, b"abc")])
    assert s.data == b"abcdef"
    assert s.gaps == []


def test_sequence_wraparound():
    isn = 2**32 - 3
    s = reassemble_tcp("c2s", [seg(0, isn, flags=SYN), seg(1, isn + 1, b"ab"), seg(2, 0, b"cd")])
    assert s.data == b"abcd"
    assert s.gaps == []


def test_udp_datagrams_in_arrival_order():
    s = collect_udp("c2s", [seg(1, 0, b"one"), seg(2, 0, b""), seg(3, 0, b"two")])
    assert s.data == b"onetwo"
    assert s.datagrams
    assert s.chunk_at(4).offset == 3
