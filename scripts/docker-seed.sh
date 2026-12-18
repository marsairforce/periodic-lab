#!/bin/sh
# Optional enrichment for a Docker instance: fetch network data into files,
# then seed. The app already bootstraps fully offline on first run; this adds
# 3D conformers, spectra, and Materials Project structures.
# Preferred flow is fetch on the host (files land in git), rebuild, Reload.
# This script is the convenience path for an existing container. Safe to repeat.
set -e
run() { docker compose run --rm --no-deps api "$@"; }
run fetch molecules --seed
run fetch molecules --3d-only
run fetch spectra --all
if [ -n "${MP_API_KEY:-$(grep -s '^MP_API_KEY=' .env | cut -d= -f2-)}" ]; then
  run fetch materials --seed
else
  echo "MP_API_KEY not set: skipping fetch materials (see README)" >&2
fi
run seed
