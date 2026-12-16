import argparse
import hashlib
import json
from pathlib import Path


def check(ok, message):
    if not ok:
        raise ValueError(message)


def load(audio=False):
    p = argparse.ArgumentParser()
    p.add_argument(
        "--spell",
        required=True,
        choices=[
            "00_konsole_summon",
            "01_fire",
            "02_wind_smoke",
            "03_water_refraction",
        ],
    )
    spell = p.parse_args().spell
    folder = Path("assets") / spell
    dest = Path("qa") / spell
    dest.mkdir(exist_ok=True, parents=True)
    visual = json.loads((folder / "manifest.json").read_text())
    if audio:
        folder = folder / "audio"
        doc = json.loads((folder / "audio_manifest.json").read_text())
        check(
            (doc["tier"], doc["seed"]) == (visual["tier"], visual["seed"]),
            "Mismatched tiers or seeds",
        )
    else:
        doc = visual
    check(
        doc["schema_version"] == 1
        and doc["spell_id"] == spell
        and doc["tier"] in ["preview", "hero"]
        and type(doc["seed"]) is int,
        "Invalid manifest identity",
    )
    return folder, dest, doc


def verified(path, digest):
    data = path.read_bytes()
    check(hashlib.sha256(data).hexdigest() == digest, f"SHA-256 mismatch: {path}")
    return data
