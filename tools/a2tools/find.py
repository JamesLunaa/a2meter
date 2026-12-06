"""`a2 find`: search reassembled flows for a known number in many encodings."""

from collections import Counter, defaultdict
from dataclasses import dataclass

from a2tools.capture import Capture, Flow, load
from a2tools.encodings import encodings_for, parse_value
from a2tools.fmt import ARROW, context
from a2tools.markers import marker_ref
from a2tools.reassembly import DirStream


@dataclass
class Hit:
    flow: Flow
    stream: DirStream
    offset: int
    ts: float
    chunk_offset: int  # position inside the packet/datagram that carried it


def find_all(data: bytes, pattern: bytes):
    pos = data.find(pattern)
    while pos != -1:
        yield pos
        pos = data.find(pattern, pos + 1)


def search(flows: list[Flow], pattern: bytes) -> list[Hit]:
    hits = []
    for flow in flows:
        for stream in flow.streams():
            for off in find_all(stream.data, pattern):
                chunk = stream.chunk_at(off)
                hits.append(Hit(flow, stream, off, chunk.ts, off - chunk.offset))
    hits.sort(key=lambda h: h.ts)
    return hits


def add_parser(sub) -> None:
    p = sub.add_parser("find", help="search for a known number (e.g. a damage value)")
    p.add_argument("pcap")
    p.add_argument("--value", action="append", required=True, help="number to find; repeat for several")
    p.add_argument("--flow", type=int, action="append", help="limit to flow N; repeatable (default: all)")
    p.add_argument("--min-len", type=int, default=2, help="skip encodings shorter than this many bytes")
    p.add_argument("--limit", type=int, default=20, help="hits shown per encoding")
    p.add_argument("--context", type=int, default=16, help="bytes shown either side")
    p.add_argument("--markers", help="markers file (default: <capture>.markers.txt)")
    p.set_defaults(func=run)


def run(args) -> int:
    values = [parse_value(v) for v in args.value]
    cap = load(args.pcap, keep=set(args.flow) if args.flow else "all", markers_path=args.markers)
    flows = [cap.flow(n) for n in args.flow] if args.flow else cap.flows

    found: dict[str, list] = defaultdict(list)  # encoding -> hits for each value found
    for value in values:
        print(f"== value {value}")
        any_hit = False
        for names, pattern in encodings_for(value, args.min_len):
            hits = search(flows, pattern)
            if not hits:
                continue
            any_hit = True
            for name in names.split("/"):
                found[name].append(hits)
            noise = "  (short pattern: expect random matches)" if len(pattern) <= 2 else ""
            print(f"  {names} [{pattern.hex(' ')}]: {len(hits)} hit(s){noise}")
            for h in hits[: args.limit]:
                print_hit(cap, h, len(pattern), args.context)
            if len(hits) > args.limit:
                print(f"    ... {len(hits) - args.limit} more (--limit)")
        if not any_hit:
            print("  not found")

    if len(values) > 1:
        print_summary(found, len(values))
    return 0


def print_hit(cap: Capture, h: Hit, length: int, around: int) -> None:
    where = f"#{h.flow.index} {ARROW[h.stream.direction]} {cap.rel(h.ts):+.6f}s @{h.offset:#x}"
    unit = "dgram" if h.stream.datagrams else "pkt"
    ref = marker_ref(cap.markers, h.ts)
    print(f"    {where} {unit}+{h.chunk_offset}" + (f"  [{ref}]" if ref else ""))
    print(f"      {context(h.stream.data, h.offset, length, around)}")


def print_summary(found: dict[str, list], total: int) -> None:
    print(f"\n== summary: values found per encoding (of {total})")
    for name, per_value in sorted(found.items(), key=lambda kv: -len(kv[1])):
        hits = [h for hs in per_value for h in hs]
        where = Counter(f"#{h.flow.index} {ARROW[h.stream.direction]}" for h in hits)
        offsets = Counter(h.chunk_offset for h in hits)
        print(
            f"  {name:7} {len(per_value)}/{total}  "
            f"in {', '.join(f'{k} ({n})' for k, n in where.most_common(3))}  "
            f"pkt+offset {', '.join(f'{k} ({n})' for k, n in offsets.most_common(3))}"
        )
