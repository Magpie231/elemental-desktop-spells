#!/usr/bin/env python3
"""Sample device-wide amdgpu counters alongside a command on Linux."""

import argparse
import csv
import subprocess
import time
from pathlib import Path


def sample(path):
    try:
        return int(path.read_text())
    except (OSError, ValueError):
        return None


def sensors(device):
    paths = {
        field: device / field for field in ("gpu_busy_percent", "mem_busy_percent", "mem_info_vram_used")
    }
    for hw in (device / "hwmon").glob("hwmon*"):
        if (hw / "name").read_text().strip() != "amdgpu":
            continue
        for label in sorted(hw.glob("*_label")):
            name = label.read_text().strip()
            if name in ("sclk", "mclk", "edge", "junction"):
                paths[name] = label.with_name(label.name.replace("_label", "_input"))
        paths["power1_average"] = hw / "power1_average"
        break
    if sample(paths["gpu_busy_percent"]) is None:
        raise SystemExit(f"No readable GPU busy counter at {device}")
    return paths


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--card", type=Path, default=Path("/sys/class/drm/card0"))
    parser.add_argument("log", type=Path)
    parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    if not args.command:
        parser.error("pass a command after the output path")
    paths = sensors(args.card / "device")
    args.log.parent.mkdir(exist_ok=True, parents=True)
    with args.log.open("w", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(["sample_ns", *paths])

        def record():
            writer.writerow([time.monotonic_ns(), *(sample(path) for path in paths.values())])

        record()
        with subprocess.Popen(args.command) as proc:
            while True:
                try:
                    result = proc.wait(timeout=0.10)
                except subprocess.TimeoutExpired:
                    record()
                else:
                    record()
                    return result


if __name__ == "__main__":
    raise SystemExit(main())
