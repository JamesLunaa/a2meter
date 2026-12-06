"""`a2 streams`: list flows and guess which one is the game server."""

import math
from dataclasses import dataclass

from a2tools.capture import Capture, Flow, fmt_endpoint, is_private, load
from a2tools.fmt import human_bytes

COMMON_PORTS = {
    20, 21, 22, 25, 53, 67, 68, 80, 110, 123, 137, 138, 139, 143, 443, 445, 465, 587,
    853, 993, 995, 1900, 3478, 3479, 5222, 5228, 5353, 5355, 8080, 8443,
}  # fmt: skip


@dataclass
class Guess:
    score: float
    reasons: list[str]


def score_flow(flow: Flow, capture_duration: float) -> Guess:
    """Heuristic: game traffic is long-lived, two-way, many small packets, non-standard port."""
    score, reasons = 0.0, []
    c2s, s2c = flow.stat("payload_bytes", "c2s"), flow.stat("payload_bytes", "s2c")
    if c2s and s2c:
        score += 3
        reasons.append("two-way payload")
    else:
        reasons.append("one-way only")

    port = flow.server[1]
    if port in COMMON_PORTS:
        score -= 3
        reasons.append(f"common port {port}")
    else:
        score += 2
        reasons.append(f"non-standard port {port}")

    if capture_duration > 0 and flow.duration >= 0.5 * capture_duration:
        score += 2
        reasons.append(f"long-lived ({flow.duration:.0f}s)")

    payload_packets = sum(flow.payload_packets)
    score += math.log10(1 + payload_packets)
    if payload_packets:
        mean = (c2s + s2c) / payload_packets
        if mean < 400:
            score += 1
            reasons.append(f"small packets (avg {mean:.0f}B)")

    if is_private(flow.server[0]):
        score -= 2
        reasons.append("LAN peer")
    return Guess(round(score, 1), reasons)


def candidates(capture: Capture) -> list[tuple[Flow, Guess]]:
    """Flows that look like game traffic, best first."""
    scored = [(f, score_flow(f, capture.duration)) for f in capture.flows]
    scored.sort(key=lambda fg: fg[1].score, reverse=True)
    if not scored:
        return []
    cutoff = max(scored[0][1].score * 0.75, 5)
    return [fg for fg in scored if fg[1].score >= cutoff]


def add_parser(sub) -> None:
    p = sub.add_parser("streams", help="list TCP/UDP flows and guess the game server")
    p.add_argument("pcap")
    p.add_argument("--top", type=int, default=20, help="show this many flows by bytes (0 = all)")
    p.set_defaults(func=run)


def run(args) -> int:
    cap = load(args.pcap)
    print(f"{cap.path.name}: {cap.packets} packets, {len(cap.flows)} flows, {cap.duration:.1f}s")
    if cap.skipped:
        print("skipped: " + ", ".join(f"{n} {why}" for why, n in cap.skipped.most_common()))
    if cap.markers:
        print(f"markers: {len(cap.markers)}")

    likely = {f.index: g for f, g in candidates(cap)}
    flows = sorted(cap.flows, key=lambda f: sum(f.payload_bytes), reverse=True)
    if args.top:
        flows = flows[: args.top]

    rows = [
        (
            ("★" if f.index in likely else "") + f"#{f.index}",
            f.proto,
            fmt_endpoint(f.client),
            fmt_endpoint(f.server),
            str(sum(f.packets)),
            human_bytes(f.stat("payload_bytes", "c2s")),
            human_bytes(f.stat("payload_bytes", "s2c")),
            f"{cap.rel(f.first_ts):.1f}",
            f"{f.duration:.1f}",
            str(score_flow(f, cap.duration).score),
        )
        for f in flows
    ]
    header = ("flow", "proto", "client", "server", "pkts", "C→S", "S→C", "start", "dur", "score")
    widths = [max(len(r[i]) for r in [header, *rows]) for i in range(len(header))]
    for row in [header, *rows]:
        print("  ".join(cell.rjust(w) if i >= 4 else cell.ljust(w) for i, (cell, w) in enumerate(zip(row, widths))))
    if len(cap.flows) > len(flows):
        print(f"... {len(cap.flows) - len(flows)} more flows (--top 0 to show all)")

    print()
    if not likely:
        print("No flow looks like game traffic.")
    for f, g in candidates(cap):
        print(f"★ likely game flow {f.label()}: {', '.join(g.reasons)}")
    return 0
