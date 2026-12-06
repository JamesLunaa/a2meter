from conftest import CLIENT, DAMAGES, GAME, damage_msg

from a2tools.capture import load
from pcapgen import tcp_frame, udp_frame, write


def game_flow(cap):
    return next(f for f in cap.flows if f.server == GAME)


def test_flows_and_client_side(game_pcap):
    cap = load(game_pcap)
    assert len(cap.flows) == 3
    assert cap.skipped["non-ip"] == 1
    assert [f.proto for f in cap.flows] == ["UDP", "TCP", "TCP"]
    flow = game_flow(cap)
    assert flow.client == CLIENT
    assert flow.syn_from is not None
    assert len(cap.markers) == 3
    assert cap.start_ts == 999.0


def test_pcap_and_pcapng_agree(tmp_path, game_frames):
    frames, _ = game_frames
    a = load(write(tmp_path / "a.pcap", frames), keep="all")
    b = load(write(tmp_path / "b.pcapng", frames, ng=True), keep="all")
    assert [f.label() for f in a.flows] == [f.label() for f in b.flows]
    assert [s.data for s in game_flow(a).streams()] == [s.data for s in game_flow(b).streams()]


def test_game_stream_reassembled(game_pcap):
    cap = load(game_pcap, keep="all")
    c2s, s2c = game_flow(cap).streams()
    expected = b"\x06\x00\x01\x00hi" + b"".join(damage_msg(0xBEEF, d) for d in DAMAGES)
    assert s2c.data == expected
    assert s2c.gaps == []
    assert len(c2s.data) == 18


def test_only_kept_flows_have_segments(game_pcap):
    cap = load(game_pcap, keep={1})
    assert cap.flows[0].segments is not None
    assert cap.flows[1].segments is None


def test_client_side_without_syn(tmp_path):
    # mid-stream capture: first packet is server -> client
    srv, cli = ("198.51.100.1", 9000), ("10.0.0.5", 61000)
    frames = [(1.0, tcp_frame(srv, cli, 10, b"abc")), (1.1, tcp_frame(cli, srv, 70, b"xy"))]
    flow = load(write(tmp_path / "m.pcap", frames)).flows[0]
    assert flow.client == cli and flow.server == srv


def test_ipv6_udp(tmp_path):
    a, b = ("2001:db8::1", 40000), ("2001:db8::2", 9999)
    frames = [(1.0, udp_frame(a, b, b"ping")), (1.5, udp_frame(b, a, b"pong"))]
    cap = load(write(tmp_path / "v6.pcap", frames), keep="all")
    flow = cap.flows[0]
    assert flow.label().startswith("#1 UDP [2001:db8::")
    assert [s.data for s in flow.streams()] in ([b"ping", b"pong"], [b"pong", b"ping"])


def test_is_private():
    from a2tools.capture import is_private

    assert is_private("192.168.1.10") and is_private("10.1.2.3") and is_private("fe80::1")
    assert not is_private("203.0.113.7") and not is_private("8.8.8.8") and not is_private("2001:db8::1")
