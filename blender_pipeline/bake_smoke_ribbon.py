"""Bake the smoke_ribbon volume with six independent light groups."""

from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from wind_volume import bake

bake(False)
