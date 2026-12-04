"""SMILES -> 3D coordinates with RDKit (ETKDG embedding, MMFF/UFF relaxation)."""

from __future__ import annotations

from rdkit import Chem
from rdkit.Chem import AllChem

# elements ETKDG + MMFF/UFF handle well enough for a display geometry
ALLOWED = {"H", "B", "C", "N", "O", "F", "Si", "P", "S", "Cl", "Ge", "As", "Se", "Br", "Te", "I", "Sb"}

def skip_reason(mol: Chem.Mol, allow_any: bool = False) -> str | None:
    if len(Chem.GetMolFrags(mol)) > 1 and not allow_any:
        return "multiple fragments (salt)"
    bad = sorted({a.GetSymbol() for a in mol.GetAtoms()} - ALLOWED)
    if bad and not allow_any:
        return f"unsupported element(s): {', '.join(bad)}"
    if mol.GetNumAtoms() < 2:
        return "single atom"
    return None


def embed(mol: Chem.Mol, seed: int = 42) -> Chem.Mol | None:
    """Add hydrogens, embed in 3D, relax with MMFF (or UFF if MMFF has no parameters)."""
    m = Chem.AddHs(mol)
    params = AllChem.ETKDGv3()
    params.randomSeed = seed
    params.useRandomCoords = True  # more robust for hypervalent / unusual molecules
    if AllChem.EmbedMolecule(m, params) != 0:
        return None
    try:
        if AllChem.MMFFHasAllMoleculeParams(m):
            AllChem.MMFFOptimizeMolecule(m, maxIters=2000)
        else:
            AllChem.UFFOptimizeMolecule(m, maxIters=2000)
    except Exception:
        pass  # the embedded geometry is still usable
    return m
