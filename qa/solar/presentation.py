#!/usr/bin/env python3
"""Report wp_presentation feedback or host acquisition and submission timings."""

import argparse
import csv
from itertools import pairwise
from math import ceil
from pathlib import Path


def percentile(values, q):
    return sorted(values)[ceil(len(values) * q / 100) - 1] if values else None


def summarize(rows):
    """Discarded commits have no timestamp but still belong to their sequence."""
    rows = sorted(rows, key=lambda row: int(row["frame"]))
    previous = None
    last_visible = None
    last_budget = 0
    times = set()
    lags = []
    intervals = []
    refresh = []
    slow = late = lost = regressed = 0
    for row in rows:
        if (
            previous is None
            or previous["spell"] != row["spell"]
            or int(previous["frame"]) + 1 != int(row["frame"])
        ):
            last_visible = None
        previous = row
        if row["result"] == "discarded":
            lost += 1
            continue
        if row["result"] != "presented":
            raise ValueError("unknown feedback event")
        stamp = int(row["presented_ns"])
        if stamp in times:
            continue
        times.add(stamp)
        period = int(row["refresh_ns"])
        hz = int(row.get("hz", 0))
        budget = max(period, round(1e9 / hz)) if hz else period
        if period:
            refresh.append(period)
        # Begin means client frame processing, not input device arrival.
        if int(row["clock_id"]) == 1:
            lags.append(stamp - int(row["begin_ns"]))
        if last_visible is not None:
            delta = stamp - last_visible
            if delta < 0:
                regressed += 1
                continue
            intervals.append(delta)
            if period:
                slow += 2 * delta > 3 * period
                # At a rate transition the interval may follow either
                # schedule. Allow half a display refresh for jitter.
                late += 2 * (delta - max(last_budget, budget)) > period
        last_visible = stamp
        last_budget = budget
    return {
        "unique": len(times),
        "lost": lost,
        "repeat": len(rows) - lost - len(times),
        "back": regressed,
        "intervals": len(intervals),
        "slow": slow,
        "late": late,
        "refresh": percentile(refresh, 50),
        "period": percentile(intervals, 50),
        "lag": [percentile(lags, q) for q in (50, 95, 99)],
    }


def ms(ns):
    return f"{ns / 1e6:8.3f}" if ns is not None else "       -"


def client(rows):
    # With native storage, resolve is queued after acquire. The blit path
    # queues its draw before acquire. Only the total spans the same work.
    print(f"{len(rows)} Vulkan client frames, ms      median     p95     p99     max")
    for label, left, right in [
        ("Advance input and step", "begin", "step"),
        ("Prepare for acquire", "step", "acquire"),
        ("Acquire and await image", "acquire", "ready"),
        ("Record and submit commands", "ready", "queued"),
        ("Queue present", "queued", "finish"),
        ("Total client time", "begin", "finish"),
    ]:
        delta = [int(r[right]) - int(r[left]) for r in rows]
        if min(delta) < 0:
            raise ValueError(f"Incomplete or non-monotonic client stage {label}")
        print(f"{label:32}" + "".join(ms(percentile(delta, q)) for q in (50, 95, 99, 100)))
    if "hz" in rows[0]:
        rates = [int(r["hz"]) for r in rows]
        switches = sum(a != b for a, b in pairwise(rates))
        print(f"Slots at 120 Hz {rates.count(120)}, at 60 Hz {rates.count(60)}, changes {switches}")


def report(path):
    with path.open() as fd:
        rows = [r for r in csv.DictReader(fd) if int(r["spell"]) >= 0]
    if not rows:
        raise ValueError(f"No spell frames in {path}")
    print(path)
    if "acquire" in rows[0]:
        client(rows)
        return
    print(
        "spell       unique  lost repeat back intervals >1.5T  late refresh  period50    lag50    lag95    lag99 (ms)"
    )
    for i, spell in enumerate(["rift", "fire", "wind", "water", "confluence", "all"]):
        selected = [r for r in rows if i == 5 or int(r["spell"]) == i]
        if not selected:
            continue
        a = summarize(selected)
        print(
            f"{spell:12}{a['unique']:6}{a['lost']:6}{a['repeat']:7}{a['back']:5}"
            f"{a['intervals']:10}{a['slow']:6}{a['late']:6}{ms(a['refresh'])} {ms(a['period'])}"
            + "".join(ms(n) for n in a["lag"])
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("logs", nargs="+", type=Path)
    for file in parser.parse_args().logs:
        report(file)
