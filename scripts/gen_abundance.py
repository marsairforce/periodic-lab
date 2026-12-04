#!/usr/bin/env python3
"""Build data/abundance.json from Wikipedia's data pages (measured values, which are facts; each element keeps only numbers).

  python3 scripts/gen_abundance.py

Sources (the pages cite CRC Handbook, Kaye & Laby, Greenwood, Ahrens, Emsley):
  - "Abundances of the elements (data page)": crust, sea water, Solar System
  - "Composition of the human body": mass fraction in an adult human
Units written to the file:
  crust_ppm       mg/kg in the continental crust       (CRC Handbook, else Greenwood, Kaye & Laby, Ahrens)
  ocean_mg_l      mg/L in sea water                    (CRC Handbook, else Kaye & Laby)
  solar_ppma      atoms per million atoms, Solar System (Ahrens, else Kaye & Laby); a proxy for the universe
  human_ppm       mg/kg in an adult human body
"""
import json, re, urllib.parse, urllib.request
from pathlib import Path

UA = {"User-Agent": "periodic-lab-learning-project"}


def wikitext(page):
    url = "https://en.wikipedia.org/w/api.php?" + urllib.parse.urlencode(
        {"action": "parse", "page": page, "prop": "wikitext", "format": "json", "formatversion": 2})
    with urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=60) as r:
        return json.load(r)["parse"]["wikitext"]


def section(text, title):
    m = re.search(rf"^=+{re.escape(title)}=+$", text, re.M)
    end = re.search(r"^==[^=]", text[m.end():], re.M)
    return text[m.end(): m.end() + end.start()] if end else text[m.end():]


def table(sec):
    """{symbol: {column_label: float}} from rows like `<!-- 3 Li --> ... <!--C1-->... data-sort-value="x"| ...`."""
    out = {}
    for row in sec.split("\n|-")[1:]:
        m = re.search(r"<!--\s*\d+\s+([A-Z][a-z]?)\s*-->", row)
        if not m:
            continue
        vals = {}
        for c in re.finditer(r"<!--([A-Z]\d)-->[^\n]*?data-sort-value=\"([-0-9.eE]+)\"", row):
            vals[c.group(1)] = float(c.group(2))
        out[m.group(1)] = vals
    return out


def first(vals, order):
    return next((vals[k] for k in order if vals.get(k)), None)


def main():
    t = wikitext("Abundances_of_the_elements_(data_page)")
    crust = table(section(t, "Earth bulk continental crust and upper continental crust"))
    sea = table(section(t, "Sea water"))
    sun = table(section(t, "Sun and Solar System"))
    solar = {s: first(v, ["Y2", "Y1"]) for s, v in sun.items()}
    total = sum(v for v in solar.values() if v)
    sym_by_name = {}
    h = wikitext("Composition_of_the_human_body")
    human = {}
    from_z = {}
    for m in re.finditer(r"^\|\s*(\d+)\s*\|\|\s*\[\[([^\]|]+)[^\]]*\]\]\s*\|\|\s*data-sort-value=\"([-0-9.eE]+)\"", h, re.M):
        from_z[int(m.group(1))] = float(m.group(3))
    # atomic number -> symbol via the crust table order (rows are in Z order)
    syms = list(crust)
    for z, frac in from_z.items():
        human[syms[z - 1]] = frac

    out = {}
    for s in syms:
        d = {}
        v = first(crust.get(s, {}), ["C1", "C3", "C2", "C4"])
        if v: d["crust_ppm"] = float(f"{v * 1e6:.3g}")
        v = first(sea.get(s, {}), ["W1", "W2"])
        if v: d["ocean_mg_l"] = float(f"{v * 1e6:.3g}")
        v = solar.get(s)
        if v: d["solar_ppma"] = float(f"{v / total * 1e6:.3g}")
        v = human.get(s)
        if v: d["human_ppm"] = float(f"{v * 1e6:.3g}")
        if d:
            out[s] = d
    Path("data/abundance.json").write_text(json.dumps(
        {"_comment": "Abundance per element. crust_ppm and human_ppm: mg/kg; ocean_mg_l: mg/L; solar_ppma: atoms per million atoms in the Solar System. Compiled by scripts/gen_abundance.py from Wikipedia's data pages (CRC Handbook, Kaye & Laby, Greenwood, Ahrens, Emsley).", **out},
        indent=0, ensure_ascii=False).replace("\n", "\n") + "\n")
    print({k: sum(1 for d in out.values() if k in d) for k in ("crust_ppm", "ocean_mg_l", "solar_ppma", "human_ppm")})


if __name__ == "__main__":
    main()
