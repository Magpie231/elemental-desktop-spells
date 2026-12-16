#!/usr/bin/env python3
"""Wall time percentiles by spell. Never mix interpolated frames and full ticks."""

import argparse
import csv
import math
from pathlib import Path


def summary(path, start):
    print(path)
    groups = {}
    with path.open() as stream:
        for row in csv.DictReader(stream):
            frame = float(row["frame"])
            if frame < start:
                continue
            name = row["spell"] + ("" if frame.is_integer() else " +1/2")
            groups.setdefault(name, []).append(row)
    if not groups:
        raise ValueError("No frames in range")
    print("spell               n  step50 draw50 total50    p95    p99    max   >8.33  >16.67")
    for spell, samples in groups.items():
        report(spell, samples)


def report(spell, samples):
    n = len(samples)

    def pct(field, q=50):
        return sorted(float(r[field + "_ms"]) for r in samples)[math.ceil(q * n / 100) - 1]

    def late(hz):
        return sum(float(r["total_ms"]) > 1000 / hz for r in samples)

    print(f"{spell:<16} {n:4} {pct('step'):7.3f} {pct('render'):6.3f}", end="")
    print("".join(f" {pct('total', q):6.3f}" for q in [50, 95, 99, 100]), f"{late(120):6} {late(60):7}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--start", type=int, default=0, help="first simulation tick to include")
    parser.add_argument("logs", nargs="+", type=Path)
    options = parser.parse_args()
    for file in options.logs:
        summary(file, options.start)
