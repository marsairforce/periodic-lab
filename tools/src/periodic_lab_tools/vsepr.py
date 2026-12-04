"""Build 3D models of small AXn molecules from an idealised (VSEPR) geometry and a spec CSV.

Bond lengths are sums of covalent radii: a display-quality approximation, not a measured structure.
Lone pairs are not drawn.
"""

from __future__ import annotations

import csv
import math
from dataclasses import dataclass
from pathlib import Path

from rdkit import Chem

Vec = tuple[float, float, float]

_T = 1 / math.sqrt(3)
_TRI = [(math.cos(a), math.sin(a), 0.0) for a in (0, 2 * math.pi / 3, 4 * math.pi / 3)]
_PYR_T = math.radians(68)  # polar angle of the ligands, ~100 degree ligand-center-ligand angle

DIRECTIONS: dict[str, list[Vec]] = {
    "atom": [],
    "diatomic": [(1.0, 0.0, 0.0)],
    "linear": [(1.0, 0.0, 0.0), (-1.0, 0.0, 0.0)],
    "bent": [(math.cos(math.radians(52)), math.sin(math.radians(52)), 0.0), (math.cos(math.radians(52)), -math.sin(math.radians(52)), 0.0)],
    "trigonal_planar": _TRI,
    "trigonal_pyramidal": [(math.sin(_PYR_T) * x, math.sin(_PYR_T) * y, -math.cos(_PYR_T)) for x, y, _ in _TRI],
    "tetrahedral": [(_T, _T, _T), (_T, -_T, -_T), (-_T, _T, -_T), (-_T, -_T, _T)],
    "square_planar": [(1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (-1.0, 0.0, 0.0), (0.0, -1.0, 0.0)],
    "trigonal_bipyramidal": [(0.0, 0.0, 1.0), (0.0, 0.0, -1.0), *_TRI],
    "octahedral": [(1.0, 0.0, 0.0), (-1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, -1.0, 0.0), (0.0, 0.0, 1.0), (0.0, 0.0, -1.0)],
}

_PT = Chem.GetPeriodicTable()


@dataclass
class Spec:
    name: str
    center: str
    ligand: str
    count: int
    geometry: str
    order: int
    order_tail: int


def load_specs(path: Path) -> list[Spec]:
    lines = [ln for ln in path.read_text().splitlines() if ln.strip() and not ln.startswith("#")]
    out = []
    for r in csv.DictReader(lines):
        out.append(Spec(r["name"].strip(), r["center"].strip(), r["ligand"].strip(), int(r["count"] or 0),
                        r["geometry"].strip(), int(r["order"] or 1), int(r["order_tail"] or 1)))
    return out


def _bond_length(a: str, b: str) -> float:
    return _PT.GetRcovalent(a) + _PT.GetRcovalent(b)


def build_molblock(spec: Spec) -> str:
    """Return an SDF record for the spec. Raises ValueError for unknown geometry or wrong ligand count."""
    dirs = DIRECTIONS.get(spec.geometry)
    if dirs is None:
        raise ValueError(f"unknown geometry {spec.geometry!r}")
    if len(dirs) != spec.count:
        raise ValueError(f"{spec.geometry} needs {len(dirs)} ligands, spec has {spec.count}")
    atoms: list[tuple[str, Vec]] = [(spec.center, (0.0, 0.0, 0.0))]
    bonds: list[tuple[int, int, int]] = []
    chain = spec.ligand.split("-") if spec.ligand else []
    for d in dirs:
        prev, prev_sym, dist = 0, spec.center, 0.0
        for k, sym in enumerate(chain):
            dist += _bond_length(prev_sym, sym)
            atoms.append((sym, (d[0] * dist, d[1] * dist, d[2] * dist)))
            bonds.append((prev + 1, len(atoms), spec.order if k == 0 else spec.order_tail))
            prev, prev_sym = len(atoms) - 1, sym
    if spec.geometry == "diatomic":  # centre the pair on the origin
        half = atoms[1][1][0] / 2
        atoms = [(s, (x - half, y, z)) for s, (x, y, z) in atoms]
    lines = [spec.name, "  periodic-lab-tools vsepr", ""]
    lines.append(f"{len(atoms):>3}{len(bonds):>3}  0  0  0  0  0  0  0  0999 V2000")
    for sym, (x, y, z) in atoms:
        lines.append(f"{x:>10.4f}{y:>10.4f}{z:>10.4f} {sym:<3} 0  0  0  0  0  0  0  0  0  0  0  0")
    for a, b, o in bonds:
        lines.append(f"{a:>3}{b:>3}{o:>3}  0")
    lines += ["M  END", "$$$$", ""]
    return "\n".join(lines)
