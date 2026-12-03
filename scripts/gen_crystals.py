#!/usr/bin/env python3
"""Generate conventional-cell CIFs for common elemental crystals from prototype + lattice constants (Å, ~room temp).
Output: data/crystals/<Symbol>_<label>.cif. Run: python3 scripts/gen_crystals.py"""
import pathlib

FCC = [(0, 0, 0), (0, .5, .5), (.5, 0, .5), (.5, .5, 0)]
BCC = [(0, 0, 0), (.5, .5, .5)]
DIAMOND = [(x + dx, y + dy, z + dz) for (x, y, z) in FCC for (dx, dy, dz) in ((0, 0, 0), (.25, .25, .25))]
HCP = [(1 / 3, 2 / 3, .25), (2 / 3, 1 / 3, .75)]  # P6_3/mmc as P1 list

# symbol: (label, prototype, a, c)
DATA = {
    "Al": ("fcc", FCC, 4.050, None), "Cu": ("fcc", FCC, 3.615, None), "Ag": ("fcc", FCC, 4.086, None),
    "Au": ("fcc", FCC, 4.078, None), "Ni": ("fcc", FCC, 3.524, None), "Pt": ("fcc", FCC, 3.924, None),
    "Pb": ("fcc", FCC, 4.950, None), "Fe": ("bcc", BCC, 2.866, None), "W": ("bcc", BCC, 3.165, None),
    "Na": ("bcc", BCC, 4.291, None), "Cr": ("bcc", BCC, 2.885, None),
    "Si": ("diamond", DIAMOND, 5.431, None), "Ge": ("diamond", DIAMOND, 5.658, None),
    "C": ("diamond", DIAMOND, 3.567, None),
    "Mg": ("hcp", HCP, 3.209, 5.211), "Ti": ("hcp", HCP, 2.951, 4.686), "Zn": ("hcp", HCP, 2.665, 4.947),
}

out = pathlib.Path(__file__).resolve().parent.parent / "data" / "crystals"
out.mkdir(parents=True, exist_ok=True)
for sym, (label, sites, a, c) in DATA.items():
    hexagonal = c is not None
    gamma = 120 if hexagonal else 90
    lines = [
        f"data_{sym}_{label}", "_symmetry_space_group_name_H-M 'P 1'", "_symmetry_Int_Tables_number 1",
        f"_cell_length_a {a}", f"_cell_length_b {a}", f"_cell_length_c {c or a}",
        "_cell_angle_alpha 90", "_cell_angle_beta 90", f"_cell_angle_gamma {gamma}",
        "loop_", "_atom_site_label", "_atom_site_type_symbol",
        "_atom_site_fract_x", "_atom_site_fract_y", "_atom_site_fract_z",
    ]
    for i, (x, y, z) in enumerate(sites, 1):
        lines.append(f"{sym}{i} {sym} {x % 1:.6f} {y % 1:.6f} {z % 1:.6f}")
    (out / f"{sym}_{label}.cif").write_text("\n".join(lines) + "\n")
print(f"wrote {len(DATA)} CIFs to {out}")
