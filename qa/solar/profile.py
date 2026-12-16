#!/usr/bin/env python3
"""Summarize RADV codegen or Vulkan timestamps from the Solar backend."""

import argparse
import csv
import re
from math import ceil
from pathlib import Path
from statistics import median


def isa(path):
    # The compute pipeline order is explicit in Solar::Impl::initPipelines.
    names = [
        "noise",
        "flow",
        "motes",
        "volume",
        "scatter",
        "rift",
        "fire",
        "wind",
        "water",
        "confluence",
        "bloom",
        "resolve",
        "ripples",
        "ink",
        "nebula",
        "opal",
    ]
    data = path.read_text()
    groups = re.findall(r"\*\*\* SHADER STATS \*\*\*(.*?)\*{5,}", data, re.DOTALL)
    # Gas and GPU gesture projection each have four stages. A dump with
    # only one group is ambiguous without the player's device report.
    count = len(groups)
    gpu = "GPU pressure" in data
    if 24 <= count <= 27 and not gpu and "assembly pressure" not in data:
        raise SystemExit("Ambiguous pipeline count. Capture again with SPELL_VERBOSE=1.")
    if count >= 28 or (24 <= count <= 27 and not gpu):
        names[4:4] = ["gas_advance", "gas_diverge", "gas_relax", "gas_project"]
    if count >= 28 or (24 <= count <= 27 and gpu):
        names.extend(["advect", "diverge", "pressure", "inject"])
    names.extend(["spark.vert", "spark.frag", "bead.vert", "bead.frag"])
    if len(groups) == len(names) + 3:
        names.extend(["terrain", "wake", "stage"])
    elif len(groups) == len(names) + 2:
        names.extend(["terrain", "stage"])
    elif len(groups) == len(names) + 1:
        names.append("stage")
    if len(groups) != len(names):
        raise SystemExit("Unexpected pipeline count. Inspect RADV dump.")
    fields = [
        "VGPRs",
        "Spilled VGPRs",
        "Spilled SGPRs",
        "Scratch size",
        "Code size",
        "Instructions",
        "VMEM",
        "VOPD",
    ]
    print("pipeline     VGPRs spillV spillS scratch   bytes instructions  VMEM  VOPD")
    for i, block in enumerate(groups):
        stats = dict(re.findall(r"^([\w -]+): (\d+)$", block, re.MULTILINE))
        name = names[i]
        v = [int(stats[k]) for k in fields]
        print(f"{name:12} {v[0]:5} {v[1]:6} {v[2]:6} {v[3]:7} {v[4]:7} {v[5]:12} {v[6]:5} {v[7]:5}")


def timed(paths):
    entries = {}
    for file in paths:
        with file.open() as stream:
            for row in csv.DictReader(stream):
                tick = int(row["tick"])
                spell = int(row["spell"])
                # Exclude warmups and idle. Compare common spans across replays.
                if not (13 <= tick <= (206 if spell == 4 else 156)):
                    continue
                entries.setdefault((spell, row["stage"]), []).append(row)
    print("microseconds   upload solve+flow motes medium   shade particles bloom resolve    step95   draw95")
    for i, name in enumerate(["rift", "fire", "wind", "water", "confluence"]):
        if (i, "render") not in entries:
            continue
        row = []
        tails = []
        for stage in ["step", "render"]:
            samples = entries[i, stage]
            for k in ["first", "second", "third", "fourth"]:
                row.append(median(float(r[k + "_us"]) for r in samples))
            tails.append(sorted(float(r["total_us"]) for r in samples)[ceil(0.95 * len(samples)) - 1])
        a, b, c, v, d, e, f, g = row
        print(
            f"{name:13} {a:6.1f} {b:10.1f} {c:5.1f} {v:6.1f} {d:7.1f} {e:9.1f} {f:5.1f} {g:7.1f} {tails[0]:9.1f} {tails[1]:8.1f}"
        )


if __name__ == "__main__":
    argp = argparse.ArgumentParser(description=__doc__)
    argp.add_argument("paths", type=Path, nargs="+")
    argp.add_argument("--isa", action="store_true")
    args = argp.parse_args()
    if args.isa:
        for file in args.paths:
            isa(file)
    else:
        timed(args.paths)
