"""Buckminsterfullerene (C60) from its exact geometry: a truncated icosahedron.

RDKit's embedder cannot fold C60 from a SMILES string, but the shape is known analytically, so it is built directly.
Edges are scaled to 1.42 Å (the average C-C bond), a display-quality value.
"""

from __future__ import annotations

import itertools
import math

from rdkit import Chem
from rdkit.Geometry import Point3D

_PHI = (1 + math.sqrt(5)) / 2


def _even_perms(v: tuple[float, float, float]):
    x, y, z = v
    return [(x, y, z), (y, z, x), (z, x, y)]  # cyclic permutations are the even ones


def c60_molblock() -> str:
    seeds = [(0, 1, 3 * _PHI), (1, 2 + _PHI, 2 * _PHI), (_PHI, 2, 2 * _PHI + 1)]
    pts: set[tuple[float, float, float]] = set()
    for s in seeds:
        for signs in itertools.product((1, -1), repeat=3):
            v = tuple(a * b for a, b in zip(s, signs))
            for p in _even_perms(v):
                pts.add(tuple(round(c, 9) for c in p))
    pts_l = sorted(pts)
    assert len(pts_l) == 60, len(pts_l)
    scale = 1.42 / 2.0  # edge length of this coordinate set is 2
    m = Chem.RWMol()
    for _ in pts_l:
        m.AddAtom(Chem.Atom("C"))
    for i, j in itertools.combinations(range(60), 2):
        if abs(math.dist(pts_l[i], pts_l[j]) - 2.0) < 1e-6:
            m.AddBond(i, j, Chem.BondType.SINGLE)
    assert m.GetNumBonds() == 90, m.GetNumBonds()
    conf = Chem.Conformer(60)
    for i, p in enumerate(pts_l):
        conf.SetAtomPosition(i, Point3D(*(c * scale for c in p)))
    m.AddConformer(conf)
    # alternate double bonds are a Kekulé detail; single bonds show the cage clearly
    m.SetProp("_Name", "buckminsterfullerene")
    return Chem.MolToMolBlock(m) + "$$$$\n"
