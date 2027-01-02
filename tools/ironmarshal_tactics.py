#!/usr/bin/env python3
"""Run and check IronMarshal's targeted tactical scenarios in sim-bench.

Each case plays one small skirmish with the IronMarshal Wasm bot on seat 1 and
checks the bot log for the tactic's own markers, the bot audit counters, the
operation budget and the match result. Cases are deliberately separate from the
standard balance matrix: a tactic can fail to trigger there even when it works.

Usage (from the checkout root):
    python tools/ironmarshal_tactics.py --list
    python tools/ironmarshal_tactics.py --wasm target/ai2x-lab/stage16_cand4.wasm
    python tools/ironmarshal_tactics.py --case navy --case disk --jobs 2
    python tools/ironmarshal_tactics.py --from-logs target/ai2x-lab/stage16_tactics
    python tools/ironmarshal_tactics.py --dry-run

`--from-logs DIR` evaluates already captured `<case>.log` files without
starting sim-bench. The JSON report (with `--json`) holds the parsed per-case
facts; the default table is a compact pass/fail summary.
"""
from __future__ import annotations

import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from typing import Sequence

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_RA2 = os.environ.get("RA2_DIR", r"C:\games\Red\red2\WESTWOOD\RA2YR")
DEFAULT_WASM = ROOT / "target/playtest/Bots/IronMarshal.wasm"
BENCH_CANDIDATES = (
    ROOT / "target/ai2x-lab/bin/sim-bench_merged.exe",
    ROOT / "target/release/sim-bench.exe",
    ROOT / "target/release/sim-bench",
    ROOT / "target/debug/sim-bench.exe",
    ROOT / "target/debug/sim-bench",
)
MAX_OPS = 400_000
BOT_LINE = re.compile(
    r"^bot seat=(?P<seat>\d+) house=(?P<house>\S+).*?stopped=(?P<stopped>yes|no)"
    r".*?frames=(?P<frames>\d+)"
    r".*?ops_p50=(?P<p50>\d+) ops_p99=(?P<p99>\d+) ops_max=(?P<ops_max>\d+)"
    r".*?reason=(?P<reason>\S*)", re.M)
AUDIT_LINE = re.compile(r"^bot_audit seat=(?P<seat>\d+) (?P<body>.+)$", re.M)
COMPUTER_LINE = re.compile(
    r"^computer (?P<house>Computer\d+) .*?defeated=(?P<defeated>true|false) .*$", re.M)
DECIDED = re.compile(r"^tick=(?P<tick>\d+) match decided, left: (?P<left>.+)$", re.M)
DEFEATED = re.compile(r"^tick=(?P<tick>\d+) defeated (?P<who>.+)$", re.M)
HASH = re.compile(r"^final_hash=(?P<hash>[0-9a-f]+)$", re.M)
EVENT = re.compile(r"ironmarshal: (?P<event>.+)$", re.M)
SHA = re.compile(r"sha256=(?P<sha>[0-9a-f]+)")


@dataclass(frozen=True)
class Case:
    name: str
    description: str
    map: str
    countries: str
    difficulty: str
    ticks: int
    markers: tuple[str, ...]
    # "win" requires the enemy defeated; "not_loss" accepts win or draw.
    outcome: str = "not_loss"
    bot_seat: int = 1
    map_kind: str | None = None
    max_ops: int | None = None


CASES: dict[str, Case] = {
    "support": Case(
        "support",
        "Soviet V3 support arm steps back and rejoins ground waves",
        "amazon.mmx", "Russia,Russia", "normal,hard", 40000,
        ("support standoff count",),
        outcome="win",
    ),
    "disk": Case(
        "disk",
        "Yuri Floating Disc drains an enemy power/refinery and returns",
        "amazon.mmx", "Yuri,Russia", "normal,hard", 40000,
        ("disk drain sortie", "disk return"),
        outcome="not_loss",
    ),
    "ggi": Case(
        "ggi",
        "Allied Guardian GI deploy hysteresis answers enemy air",
        "amazon.mmx", "America,Russia", "normal,hard", 40000,
        ("ggi deploy toggle",),
        outcome="not_loss",
    ),
    "navy": Case(
        "navy",
        "Waterside shipyard queues and the fleet sorties",
        "BayOPigs.mmx", "Russia,Russia", "normal,normal", 40000,
        ("shipyard queued water", "naval sortie ships"),
        outcome="win",
        # The water map carries 94 objects and peaks slightly above the 400k
        # standard-matrix target, still below the 500k engine hard limit.
        max_ops=450_000,
    ),
    "bridge": Case(
        "bridge",
        "An engineer repairs a broken bridge through its repair hut",
        "bridge_repair.map", "America,Russia", "normal,normal", 3000,
        ("engineer bridge repair dispatch", "bridge hut repaired"),
        outcome="not_loss", map_kind="bridge_repair",
    ),
    "bridge_blow": Case(
        "bridge_blow",
        "Defenders force-attack a bridge deck carrying an enemy column",
        "bridge_blow.map", "Russia,America", "normal,normal", 3000,
        ("blow bridge deck",),
        outcome="not_loss", bot_seat=2, map_kind="bridge_blow",
    ),
}


class TacticsError(Exception):
    pass


def find_bench(explicit: str | None) -> Path:
    if explicit:
        path = Path(explicit)
        if not path.is_file():
            raise TacticsError(f"sim-bench not found: {path}")
        return path
    for path in BENCH_CANDIDATES:
        if path.is_file():
            return path
    raise TacticsError(
        "no sim-bench binary found; pass --bench or build with "
        "`python -m tools.cargo_run -- build --release --bin sim-bench`"
    )


def parse_log(text: str, limit_ticks: int) -> dict:
    bot = BOT_LINE.search(text)
    audit = AUDIT_LINE.search(text)
    audit_values: dict[str, int] = {}
    audit_nonzero: dict[str, int] = {}
    if audit:
        for token in audit.group("body").split():
            if "=" in token:
                key, value = token.split("=", 1)
                try:
                    parsed = int(value, 0)
                except ValueError:
                    continue
                audit_values[key] = parsed
                if parsed != 0:
                    audit_nonzero[key] = parsed
    events = Counter()
    for match in EVENT.finditer(text):
        events[normalize_event(match.group("event").strip())] += 1
    outcome = "unknown"
    end_tick = None
    bot_house = bot.group("house") if bot else "Computer1"
    decided = DECIDED.search(text)
    if decided:
        end_tick = int(decided.group("tick"))
        outcome = "win" if f"{bot_house} (computer, bot)" in decided.group("left") else "loss"
    elif bot and bot.group("stopped") == "no":
        computer = next(
            (match for match in COMPUTER_LINE.finditer(text) if match.group("house") == bot_house),
            None,
        )
        if computer and computer.group("defeated") == "true":
            outcome = "loss"
        else:
            outcome = "draw" if limit_ticks else "survived"
        end_tick = int(bot.group("frames"))
    else:
        for match in DEFEATED.finditer(text):
            if match.group("who") == f"{bot_house} (computer, bot)":
                outcome = "loss"
                end_tick = int(match.group("tick"))
    sha = SHA.search(text)
    return {
        "outcome": outcome,
        "bot_seat": int(bot.group("seat")) if bot else None,
        "bot_house": bot_house,
        "end_tick": end_tick,
        "frames": int(bot.group("frames")) if bot else None,
        "ops_p50": int(bot.group("p50")) if bot else None,
        "ops_p99": int(bot.group("p99")) if bot else None,
        "ops_max": int(bot.group("ops_max")) if bot else None,
        "stopped": bot.group("stopped") if bot else None,
        "reason": bot.group("reason") if bot else None,
        "bot_sha256": sha.group("sha") if sha else None,
        "audit": audit_values,
        "audit_nonzero": audit_nonzero,
        "events": dict(events),
        "final_hash": HASH.search(text).group("hash") if HASH.search(text) else None,
    }


def normalize_event(event: str) -> str:
    return re.sub(r"\d+", "N", event)


def marker_counts(events: dict[str, int], markers: Sequence[str]) -> dict[str, int]:
    found: dict[str, int] = {}
    for marker in markers:
        needle = normalize_event(marker)
        found[marker] = sum(count for event, count in events.items() if needle in event)
    return found


def evaluate(case: Case, parsed: dict, max_ops: int) -> tuple[bool, list[str]]:
    notes: list[str] = []
    if parsed["stopped"] != "no":
        notes.append("bot did not stay active")
    if not parsed["audit"]:
        notes.append("missing bot_audit")
    if parsed["audit_nonzero"]:
        notes.append("audit nonzero: " + ", ".join(
            f"{key}={value}" for key, value in sorted(parsed["audit_nonzero"].items())))
    if parsed["ops_max"] is None or parsed["ops_max"] > max_ops:
        notes.append(f"ops_max {parsed['ops_max']} over {max_ops}")
    if parsed["outcome"] == "loss":
        notes.append("bot lost")
    elif case.outcome == "win" and parsed["outcome"] != "win":
        notes.append(f"expected win, got {parsed['outcome']}")
    counts = marker_counts(parsed["events"], case.markers)
    missing = [marker for marker, count in counts.items() if count == 0]
    if missing:
        notes.append("missing markers: " + ", ".join(missing))
    parsed["markers"] = counts
    return not notes, notes


def write_bridge_maps(directory: Path) -> None:
    """Derive the two bridge tactic maps from the checked-in bridge fixture.

    Map-authored computer houses all carry the native scenario name "Computer",
    so the first computer seat receives the fixture's units. The repair map puts
    the engineer beside the hut bound to the broken span; the blow map puts a
    heavy column on the intact deck and swaps start waypoints so the seat-2 bot
    base sits on the east bank with the column in sight.
    """
    source = ROOT / "tests/maps/multilevel-high-bridges.map"
    text = source.read_text(encoding="utf-8")
    repair = text.replace("<human player>", "Computer")
    repair = repair.replace(
        "0=Computer,ENGINEER,256,19,29,0,Guard,0,None,0,-1,0,1,0",
        "0=Computer,ENGINEER,256,45,29,0,Guard,0,None,0,-1,0,1,0",
    )
    # Put a friendly tank on the intact vertical deck and mark the hut beside
    # the broken span damaged, so the compatibility-seat fallback can identify
    # a repair window without the StandardPlayer-only property.
    repair = repair.replace(
        "1=Computer,MTNK,256,32,20,64,Guard,None,0,-1,0,-1,1,0\n",
        "1=Computer,MTNK,256,32,20,64,Guard,None,0,-1,0,-1,1,0\n"
        "2=Computer,MTNK,256,32,22,64,Guard,None,0,-1,1,-1,1,0\n",
    )
    repair = repair.replace(
        "1=Neutral,CABHUT,256,44,29,0,None,0,0,1,0,0,None,None,None,0,0",
        "1=Neutral,CABHUT,128,44,29,0,None,0,0,1,0,0,None,None,None,0,0",
    )
    units = [
        "0=Computer,MTNK,256,20,32,64,Guard,None,0,-1,0,-1,1,0",
        "1=Computer,MTNK,256,32,20,64,Guard,None,0,-1,0,-1,1,0",
    ]
    for index, x in enumerate(range(22, 44), start=2):
        units.append(f"{index}=Computer,APOC,256,{x},32,64,Sleep,None,0,-1,1,-1,1,0")
    original = ("0=Computer,MTNK,256,20,32,64,Guard,None,0,-1,0,-1,1,0\n"
                "1=Computer,MTNK,256,32,20,64,Guard,None,0,-1,0,-1,1,0")
    blow = repair.replace(original, "\n".join(units))
    blow = blow.replace("0=32016\n1=32048\n", "0=48032\n1=32016\n")
    directory.mkdir(parents=True, exist_ok=True)
    (directory / "bridge_repair.map").write_text(repair, encoding="utf-8")
    (directory / "bridge_blow.map").write_text(blow, encoding="utf-8")


def command_for(case: Case, bench: Path, wasm: Path, ra2: str, threads: int, ticks: int | None,
                map_path: str | None = None) -> list[str]:
    return [
        str(bench), "--ra2-dir", ra2, "--scenario", "skirmish", "--watchers", "1",
        "--threads", str(threads), "--computers", "2", "--ticks", str(ticks or case.ticks),
        "--bot", f"{case.bot_seat}={wasm}", "--map", map_path or case.map, "--seed", "1",
        "--difficulty", case.difficulty, "--countries", case.countries,
    ]


def run_case(case: Case, args: argparse.Namespace, bench: Path, wasm: Path, out: Path) -> dict:
    log_path = out / f"{case.name}.log"
    map_path = None
    if case.map_kind:
        map_path = str(out / case.map)
    command = command_for(case, bench, wasm, args.ra2_dir, args.threads, args.ticks, map_path)
    if args.dry_run:
        return {"case": case.name, "command": command, "log": str(log_path)}
    out.mkdir(parents=True, exist_ok=True)
    if case.map_kind:
        write_bridge_maps(out)
    with log_path.open("w", encoding="utf-8", errors="replace") as stream:
        result = subprocess.run(command, stdout=stream, stderr=subprocess.STDOUT)
    text = log_path.read_text(encoding="utf-8", errors="replace")
    parsed = parse_log(text, args.ticks or case.ticks)
    limit = case.max_ops if case.max_ops is not None else args.max_ops
    ok, notes = evaluate(case, parsed, limit)
    if result.returncode != 0:
        ok = False
        notes.append(f"sim-bench exit {result.returncode}")
    return {"case": case.name, "log": str(log_path), "returncode": result.returncode,
            "ok": ok, "notes": notes, **parsed}


def parse_existing(case: Case, directory: Path, args: argparse.Namespace) -> dict:
    log_path = directory / f"{case.name}.log"
    if not log_path.is_file():
        return {"case": case.name, "log": str(log_path), "ok": False,
                "notes": ["log file not found"], "outcome": "unknown"}
    text = log_path.read_text(encoding="utf-8", errors="replace")
    parsed = parse_log(text, args.ticks or case.ticks)
    limit = case.max_ops if case.max_ops is not None else args.max_ops
    ok, notes = evaluate(case, parsed, limit)
    return {"case": case.name, "log": str(log_path), "ok": ok, "notes": notes, **parsed}


def print_table(results: Sequence[dict]) -> None:
    for result in results:
        if "command" in result:
            print(f"{result['case']}: {' '.join(result['command'])}")
            continue
        status = "PASS" if result.get("ok") else "FAIL"
        markers = result.get("markers") or {}
        marker_text = " ".join(f"{key}={value}" for key, value in markers.items())
        notes = "; ".join(result.get("notes") or [])
        print(f"{status:4} {result['case']:7} {result.get('outcome', '?'):5} "
              f"tick={result.get('end_tick')} ops={result.get('ops_max')} "
              f"{marker_text}" + (f" | {notes}" if notes else ""))


def select_cases(args: argparse.Namespace) -> list[Case]:
    if not args.case:
        return list(CASES.values())
    unknown = [name for name in args.case if name not in CASES]
    if unknown:
        raise TacticsError("unknown case(s): " + ", ".join(unknown) +
                           "; known: " + ", ".join(CASES))
    return [CASES[name] for name in args.case]


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--bench", help="path to sim-bench executable")
    parser.add_argument("--wasm", default=str(DEFAULT_WASM), help="IronMarshal Wasm module")
    parser.add_argument("--ra2-dir", default=DEFAULT_RA2, help="retail RA2/YR asset directory")
    parser.add_argument("--out", default=str(ROOT / "target/ai2x-lab/tactics"),
                        help="directory for new case logs")
    parser.add_argument("--from-logs", metavar="DIR",
                        help="evaluate existing <case>.log files without running sim-bench")
    parser.add_argument("--case", action="append", default=[], help="case name (repeatable)")
    parser.add_argument("--ticks", type=int, default=None, help="override case tick budget")
    parser.add_argument("--threads", type=int, default=4, help="sim-bench worker threads")
    parser.add_argument("--jobs", type=int, default=1, help="cases to run concurrently")
    parser.add_argument("--max-ops", type=int, default=MAX_OPS, help="per-visit ops limit")
    parser.add_argument("--json", metavar="PATH", help="write the full JSON report")
    parser.add_argument("--dry-run", action="store_true", help="print commands, do not run")
    parser.add_argument("--list", action="store_true", help="list available cases")
    args = parser.parse_args(argv)

    if args.list:
        for case in CASES.values():
            print(f"{case.name:7} {case.map:14} {case.countries:14} {case.difficulty:11} "
                  f"{case.ticks:5} {case.description}")
        return 0
    try:
        cases = select_cases(args)
        bench = None if args.from_logs else find_bench(args.bench)
        wasm = Path(args.wasm)
        if not args.from_logs and not args.dry_run and not wasm.is_file():
            raise TacticsError(f"Wasm not found: {wasm}")
        if args.from_logs:
            directory = Path(args.from_logs)
            results = [parse_existing(case, directory, args) for case in cases]
        elif args.dry_run:
            results = [run_case(case, args, bench, wasm, Path(args.out).resolve()) for case in cases]
        else:
            out = Path(args.out).resolve()
            if args.jobs <= 1:
                results = [run_case(case, args, bench, wasm, out) for case in cases]
            else:
                with ThreadPoolExecutor(max_workers=args.jobs) as pool:
                    results = list(pool.map(lambda c: run_case(c, args, bench, wasm, out), cases))
    except TacticsError as error:
        print(f"error: {error}", file=sys.stderr)
        return 2
    print_table(results)
    if args.json and not args.dry_run:
        path = Path(args.json)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps({"wasm": str(args.wasm), "results": results}, indent=2), encoding="utf-8")
    if args.dry_run:
        return 0
    return 0 if all(result.get("ok") for result in results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
