"""Generate approximate 3D models (SDF) for molecules that PubChem has no 3D conformer for.

Reads the app database, and for each molecule without a model that RDKit can embed reliably, writes
`data/molecules_3d/<cid>.sdf`. The Rust app loads those with `cargo run -- import-models` (also at startup).

Small molecules with an entry in specs/vsepr.csv are built from an idealised geometry. Otherwise only light
main-group molecules are embedded with RDKit. Salts, metals, lanthanides/actinides and complexes are skipped:
generic force fields have no trustworthy parameters for them, and a wrong-looking model is worse than none.
"""

from __future__ import annotations

import argparse
import sqlite3
from pathlib import Path

from rdkit import Chem, RDLogger

from .embed import embed, skip_reason
from .fullerene import c60_molblock
from .vsepr import build_molblock, load_specs

ROOT = Path(__file__).resolve().parents[3]


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--db", type=Path, default=ROOT / "periodic-lab.db", help="SQLite database (default: ../periodic-lab.db)")
    ap.add_argument("--out", type=Path, default=ROOT / "data" / "molecules_3d", help="staging directory")
    ap.add_argument("--specs", type=Path, default=ROOT / "tools" / "specs" / "vsepr.csv", help="hand-specified geometries")
    ap.add_argument("--force", action="store_true", help="regenerate files that already exist")
    ap.add_argument("--verbose", action="store_true", help="list every skipped molecule")
    args = ap.parse_args()
    RDLogger.DisableLog("rdApp.*")

    args.out.mkdir(parents=True, exist_ok=True)
    con = sqlite3.connect(args.db)
    rows = con.execute(
        "SELECT cid, name, smiles FROM molecules WHERE sdf_3d IS NULL OR sdf_3d = '' OR model_source = 'rdkit' ORDER BY name"
    ).fetchall()

    made = skipped = failed = 0
    specs = {sp.name: sp for sp in load_specs(args.specs)} if args.specs.exists() else {}
    for cid, name, smiles in rows:
        dest = args.out / f"{cid}.sdf"
        if dest.exists() and not args.force:
            continue
        if name in specs:  # a hand-specified geometry beats a generic embedding
            try:
                dest.write_text(build_molblock(specs.pop(name)))
                made += 1
                print(f"ok     {name} (vsepr)")
            except ValueError as e:
                failed += 1
                print(f"FAILED {name}: {e}")
            continue
        if name == "buckminsterfullerene":
            dest.write_text(c60_molblock())
            made += 1
            print(f"ok     {name} (built geometry)")
            continue
        mol = Chem.MolFromSmiles(smiles)
        if mol is None:
            reason = "RDKit cannot parse the SMILES"
        else:
            reason = skip_reason(mol)
        if reason:
            skipped += 1
            if args.verbose:
                print(f"skip   {name}: {reason}")
            continue
        m = embed(mol)
        if m is None:
            failed += 1
            print(f"FAILED {name}: embedding did not converge")
            continue
        m.SetProp("_Name", name)
        dest.write_text(Chem.MolToMolBlock(m) + "$$$$\n")
        made += 1
        print(f"ok     {name}")
    for name in specs:
        print(f"note   spec for {name!r} unused (no such molecule needing a model, or file already staged)")
    print(f"generated {made}, skipped {skipped}, failed {failed} -> {args.out}")


if __name__ == "__main__":
    main()
