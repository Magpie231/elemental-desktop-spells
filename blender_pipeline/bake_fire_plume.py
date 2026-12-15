"""Bake the Pyromancy plume with the shared six-way rig."""

from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from fire_volume import bake

bake(burst=False)
