import struct

import dpkt
import pytest

from pcapgen import TcpConn, tcp_frame, udp_frame, write

CLIENT = ("192.168.1.10", 50001)
GAME = ("203.0.113.7", 7777)
DAMAGES = [1234, 1301, 98765]


def damage_msg(target: int, dmg: int) -> bytes:
    body = struct.pack("<HII", 0x0421, target, dmg) + b"\x01\x00"
    return struct.pack("<H", len(body) + 2) + body


@pytest.fixture
def game_frames():
    """DNS + HTTPS noise, a game TCP flow with damage messages, and one ARP frame.
    Returns (frames, marker timestamps)."""
    frames = []
    dns_c, dns_s = ("192.168.1.10", 53000), ("8.8.8.8", 53)
    frames.append((999.0, udp_frame(dns_c, dns_s, b"\x12\x34query")))
    frames.append((999.1, udp_frame(dns_s, dns_c, b"\x12\x34answer")))

    web = TcpConn(("192.168.1.10", 50002), ("93.184.216.34", 443), t0=999.2).handshake()
    web.send("c2s", b"\x16\x03\x01hello")
    web.send("s2c", b"\x16\x03\x03" + b"x" * 1500)
    frames += web.frames

    game = TcpConn(CLIENT, GAME, t0=1000.0).handshake()
    game.send("s2c", b"\x06\x00\x01\x00hi")  # welcome
    markers = []
    for i, dmg in enumerate(DAMAGES):
        t = 1001.0 + i * 2
        markers.append(t)
        game.t = t + 0.05
        game.send("c2s", b"\x06\x00\x10\x00" + bytes([i, 0]))  # "cast"
        game.t = t + 0.25
        msg = damage_msg(0xBEEF, dmg)
        if i == 1:
            # out of order: second half arrives first, plus a duplicate of the first half
            seq = game.seq["s2c"]
            game.send("s2c", msg[6:], seq=seq + 6, advance=False)
            game.send("s2c", msg[:6], seq=seq, advance=False)
            game.send("s2c", msg[:6], seq=seq, advance=False)
            game.seq["s2c"] = seq + len(msg)
        else:
            game.send("s2c", msg)
    frames += game.frames

    arp = dpkt.ethernet.Ethernet(src=b"\x02" * 6, dst=b"\xff" * 6, type=dpkt.ethernet.ETH_TYPE_ARP, data=b"\x00" * 28)
    frames.append((1007.0, bytes(arp)))
    frames.sort(key=lambda f: f[0])
    return frames, markers


@pytest.fixture
def game_pcap(tmp_path, game_frames):
    frames, markers = game_frames
    path = write(tmp_path / "20261206_1530_test.pcapng", frames, ng=True)
    lines = ["# test markers"] + [f"{t:.6f}\tcast {i + 1}" for i, t in enumerate(markers)]
    (tmp_path / "20261206_1530_test.markers.txt").write_text("\n".join(lines) + "\n")
    return path
