# Periodic Lab tools

Offline Python tooling. **The app does not need any of this to run**: it only stages files under `../data`
that the Rust app then loads. Managed with [uv](https://docs.astral.sh/uv/); run everything from this folder.

```sh
cd tools
uv run smiles-to-3d --help
```

## smiles-to-3d: SMILES to a 3D model file

Works on its own, no database or app needed.

```sh
uv run smiles-to-3d "CCO" -n ethanol                      # SDF on stdout
uv run smiles-to-3d "CC(=O)O" -o acetic_acid.xyz          # format from the extension: sdf, mol, xyz, pdb
uv run smiles-to-3d --file molecules.smi -o models/       # "SMILES [name]" per line -> models/<name>.sdf
```

Geometry is an RDKit conformer (ETKDG) relaxed with MMFF, or UFF where MMFF has no parameters.
It is meant for display and teaching, not a measured structure. By default it refuses salts, metals and
unusual elements, where the result would be misleading; `--allow-any` tries anyway.

## gen-models: fill in missing 3D models for the app

PubChem has no 3D conformer for many inorganic compounds. `gen-models` reads `../periodic-lab.db` and stages
`../data/molecules_3d/<cid>.sdf` for the molecules without one:

1. Small molecules listed in `specs/vsepr.csv` are built from an idealised VSEPR geometry
   (e.g. XeF₂ linear, WF₆ octahedral, Ni(CO)₄ tetrahedral). Bond lengths are covalent-radius sums.
2. Other light main-group molecules are embedded with RDKit.
3. Salts, metals and complexes with no spec are skipped (`--verbose` lists them and why).

Then load them (the app also does this at startup):

```sh
cd .. && cargo run -- import-models
```

The staged files are committed, so a fresh checkout needs no Python. Add a row to `specs/vsepr.csv`
and re-run `uv run gen-models` to model another compound. Models are marked `rdkit`/computed in the app
and never replace a PubChem conformer.
