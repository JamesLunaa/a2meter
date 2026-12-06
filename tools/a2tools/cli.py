"""`a2` command-line entry point."""

import argparse

from a2tools import decompress, dump, entropy, find, streams


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="a2", description="Aion 2 capture analysis tools")
    sub = parser.add_subparsers(dest="command", metavar="<command>")
    for module in (streams, dump, entropy, decompress, find):
        module.add_parser(sub)
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    if args.command is None:
        parser.print_help()
        return 0
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
