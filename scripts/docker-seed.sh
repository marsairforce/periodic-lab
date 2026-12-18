#!/bin/sh
# Enrich a fresh Docker database with the data that comes from the network (PubChem, Materials Project, NIST).
# The app already seeds browsable molecule/material entries at startup (molecules with formula/SMILES
# from the bundled PubChem snapshot); this fetches 3D conformers, crystal structures and spectra.
# Run from the repo root after `docker compose up -d`. Safe to repeat. MP_API_KEY (in .env) is needed for materials.
set -e
run() { docker compose run --rm --no-deps api "$@"; }
run import-molecules --seed
run import-spectra --all
if [ -n "${MP_API_KEY:-$(grep -s '^MP_API_KEY=' .env | cut -d= -f2-)}" ]; then
  run import-materials --seed
else
  echo "MP_API_KEY not set: skipping import-materials (see README)" >&2
fi
run fetch-3d
