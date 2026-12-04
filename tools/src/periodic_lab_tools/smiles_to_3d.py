"""Convert SMILES strings to 3D model files (SDF, MOL, XYZ or PDB). Standalone: no database needed.

  smiles-to-3d "CCO"                       # SDF on stdout
  smiles-to-3d "CC(=O)O" -n "acetic acid" -o acetic_acid.xyz
  smiles-to-3d --file molecules.smi -o models/    # one "SMILES [name]" per line -> models/<name>.sdf

The geometry is an RDKit conformer relaxed with MMFF/UFF: good for display and teaching, not a measured structure.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

from rdkit import Chem, RDLogger

from .embed import embed, skip_reason

FORMATS = {"sdf", "mol", "xyz", "pdb"}


def render(mol: Chem.Mol, fmt: str, name: str) -> str:
    mol.SetProp("_Name", name)
    if fmt == "xyz":
        return Chem.MolToXYZBlock(mol)
    if fmt == "pdb":
        return Chem.MolToPDBBlock(mol)
    block = Chem.MolToMolBlock(mol)
    return block + "$$$$\n" if fmt == "sdf" else block


def convert(smiles: str, name: str, fmt: str, seed: int, allow_any: bool) -> str:
    mol = Chem.MolFromSmiles(smiles)
    if mol is None:
        raise ValueError("cannot parse SMILES")
    if reason := skip_reason(mol, allow_any):
        raise ValueError(f"{reason} (use --allow-any to try anyway; results may be poor)")
    m = embed(mol, seed)
    if m is None:
        raise ValueError("3D embedding did not converge")
    return render(m, fmt, name)


def _slug(s: str) -> str:
    return re.sub(r"[^A-Za-z0-9._-]+", "_", s).strip("_") or "molecule"


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0], formatter_class=argparse.RawDescriptionHelpFormatter,
                                 epilog="\n".join(__doc__.split("\n")[2:]))
    ap.add_argument("smiles", nargs="?", help="a SMILES string")
    ap.add_argument("-f", "--file", type=Path, help="file with one 'SMILES [name]' per line (# comments allowed)")
    ap.add_argument("-n", "--name", help="molecule name (single SMILES)")
    ap.add_argument("-o", "--output", type=Path, help="output file (single) or directory (--file); default stdout / ./")
    ap.add_argument("--format", choices=sorted(FORMATS), help="default: from the -o extension, else sdf")
    ap.add_argument("--seed", type=int, default=42, help="random seed for reproducible conformers")
    ap.add_argument("--allow-any", action="store_true", help="also try salts, metals and unusual elements (unreliable)")
    args = ap.parse_args()
    RDLogger.DisableLog("rdApp.*")

    if bool(args.smiles) == bool(args.file):
        ap.error("give either a SMILES or --file")
    items = [(args.smiles, args.name or args.smiles)] if args.smiles else []
    if args.file:
        for ln in args.file.read_text().splitlines():
            ln = ln.strip()
            if ln and not ln.startswith("#"):
                smi, _, nm = ln.partition(" ")
                items.append((smi, nm.strip() or smi))

    single = bool(args.smiles)
    fmt = args.format or (args.output.suffix.lstrip(".").lower() if single and args.output and args.output.suffix else "sdf")
    if fmt not in FORMATS:
        ap.error(f"unsupported format {fmt!r}")
    outdir = args.output or Path(".")
    if not single:
        outdir.mkdir(parents=True, exist_ok=True)

    failures = 0
    for smi, nm in items:
        try:
            text = convert(smi, nm, fmt, args.seed, args.allow_any)
        except ValueError as e:
            failures += 1
            print(f"{nm}: {e}", file=sys.stderr)
            continue
        if single:
            args.output.write_text(text) if args.output else sys.stdout.write(text)
        else:
            (outdir / f"{_slug(nm)}.{fmt}").write_text(text)
            print(f"ok {nm}", file=sys.stderr)
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
