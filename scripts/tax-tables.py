#!/usr/bin/env python3
"""Regenerates the tax tables bundled with Money: src/model/tax_tables/{federal,states}.json.

    python3 -I scripts/tax-tables.py                      # download, parse, validate, write
    python3 -I scripts/tax-tables.py --offline            # the same from the files already fetched
    python3 -I scripts/tax-tables.py --state 2027=URL     # try a year's state spreadsheet
    python3 -I scripts/tax-tables.py --check              # write nothing (not even the cache); fail if the files would change

A developer tool, run on the build host. The app never fetches any of this: it reads the two
JSON files compiled into it (src/model/tax_tables/mod.rs). Standard library only.

Sources (each recorded in the file it feeds, with its URL, the day it was fetched and a hash):

  Federal   PolicyEngine-US parameter files (AGPL-3.0; only the statutory figures are taken,
            into our own format): the income tax brackets and the standard deduction, by filing
            status, as dated values. A year is taken only if every threshold has a value dated
            1 January of that year: nothing is projected or carried forward. The tests check
            every figure against the IRS's own documents (src/model/tax_tables/spot_tests.rs).
  States    The Tax Foundation's "State Individual Income Tax Rates and Brackets" spreadsheet for
            each year in STATE_SOURCES, "as of January 1" of that year (CC BY-NC 4.0: attribution,
            non-commercial). Single and married-joint filers, standard deduction, personal
            exemption, and the sheet's footnotes, verbatim.

Each year: add the new federal year to FEDERAL_YEARS once the IRS has published it and
PolicyEngine carries it, add the Tax Foundation's new spreadsheet to STATE_SOURCES (it comes out
around February), run this, read the diff, and extend the spot checks. A source whose layout is
not what this expects stops the script with the row it could not read; nothing is guessed.

Downloads go to target/tax-tables/ (or --cache DIR), never into the repo.
"""

import argparse
import datetime
import hashlib
import io
import json
import re
import sys
import urllib.request
import zipfile
import xml.etree.ElementTree as ET
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
OUT = REPO / "src" / "model" / "tax_tables"
USER_AGENT = "Mozilla/5.0 (research-client)"

FEDERAL_YEARS = [2025, 2026, 2027]
PE_BASE = "https://raw.githubusercontent.com/PolicyEngine/policyengine-us/master/policyengine_us/parameters/gov/irs/"
PE_BRACKETS = PE_BASE + "income/bracket.yaml"
PE_DEDUCTION = PE_BASE + "deductions/standard/amount.yaml"
PE_LICENCE = "AGPL-3.0 (PolicyEngine-US). Only the statutory figures are taken, into Money's own format."

# The Tax Foundation's spreadsheet for each year. Add the next year's here when it is published.
STATE_SOURCES = {
    2025: "https://taxfoundation.org/wp-content/uploads/2025/02/2025-State-Individual-Income-Tax-Rates-and-Brackets-2025.xlsx",
    2026: "https://taxfoundation.org/wp-content/uploads/2026/02/2026-State-Individual-Income-Tax-Rates-Brackets.xlsx",
}
# A workbook whose one sheet isn't named for its year says nothing of which year it holds: it is
# taken for a year only here, where it has been checked by hand. (2025's is "Sheet1"; later
# workbooks name a sheet per year.)
UNNAMED_SHEET = {2025: STATE_SOURCES[2025]}
TF_LICENCE = (
    "Tax Foundation, CC BY-NC 4.0 (https://taxfoundation.org/copyright-notice/): may be reproduced for "
    "non-commercial purposes with attribution to the Tax Foundation and a link; commercial use needs their permission."
)

# What a person found on reading the states' own schedules against the sheet: written into
# states.json beside the data, so the limits travel with it. `state`: a postal code, or "" for
# the whole year. Add to this when a spot check finds something; never "fix" a figure here.
STATE_CAVEATS = {
    2025: [
        ("", "The table as of 1 January 2025, published February 2025. It has nothing enacted or indexed later for tax year 2025. States whose standard deduction follows the federal one show $15,000 and $30,000, the federal amounts before the One Big Beautiful Bill Act raised 2025's to $15,750 and $31,500. The Tax Foundation later revised its 2025 table (the 2025 sheet of its 2026 workbook), which differs from this one for AR, AZ, CA, CO, DC, GA, IA, ID, KY, MD, ME, MO, MT, ND, NM, OR, SC, UT, VA, VT, WA and WI; that revision is not what is bundled.", "https://taxfoundation.org/wp-content/uploads/2026/02/2026-State-Individual-Income-Tax-Rates-Brackets.xlsx"),
        ("CA", "These are California's tax year 2024 brackets, not 2025's: the Franchise Tax Board's 2025 schedules start the 2% bracket at $11,079 (single) and $22,158 (joint). The joint 9.3% bracket here starts at $141,732; the Franchise Tax Board's 2024 schedule says $141,212. The rates include the 1% mental health services tax over $1,000,000.", "https://www.ftb.ca.gov/forms/2024/2024-540-tax-rate-schedules.pdf"),
        ("ID", "These are Idaho's tax year 2024 figures (5.695% over $4,673, or $9,346 married). For 2025 the Idaho State Tax Commission gives 5.3% over $4,811, or $9,622 married.", "https://tax.idaho.gov/taxes/income-tax/individual-income/individual-income-tax-rate-schedule/"),
    ],
    2026: [
        ("", "The table as of 1 January 2026, published February 2026. Where a state had not yet set 2026's inflation-adjusted amounts, the sheet shows 2025's (its notes j, n and ll).", "https://taxfoundation.org/data/all/state/state-income-tax-rates/"),
        ("CA", "These are California's tax year 2025 brackets (the sheet's note j). The Franchise Tax Board's 2026 schedules start the 2% bracket at $11,456 (single) and $22,912 (joint). The standard deduction here ($5,540 and $11,080) is older still: the Board's 2025 amounts are $5,706 and $11,412. The rates include the 1% mental health services tax over $1,000,000.", "https://www.ftb.ca.gov/forms/2026/2026-540-tax-rate-schedules.pdf"),
    ],
}

# The IRS documents the federal figures were read against (by a person, into spot_tests.rs).
IRS_CHECKED = {
    2025: [
        ("Form 1040-ES (2025), Tax Rate Schedules", "https://www.irs.gov/pub/irs-prior/f1040es--2025.pdf"),
        ("Rev. Proc. 2025-32, section 3.01: the 2025 standard deduction as amended by the One Big Beautiful Bill Act", "https://www.irs.gov/pub/irs-drop/rp-25-32.pdf"),
    ],
    2026: [("Form 1040-ES (2026), Tax Rate Schedules and standard deduction", "https://www.irs.gov/pub/irs-prior/f1040es--2026.pdf")],
    2027: [("Rev. Proc. 2026-35, sections 3.01 and 3.15", "https://www.irs.gov/pub/irs-drop/rp-26-35.pdf")],
}
FEDERAL_NOTES = {
    2025: "Form 1040-ES (2025) prints the standard deduction from before the One Big Beautiful Bill Act ($15,000, $22,500, $30,000); the amounts here are the enacted ones (Rev. Proc. 2025-32, section 3.01).",
}

# PolicyEngine's filing statuses, as Money names them. SURVIVING_SPOUSE must equal JOINT.
STATUSES = [("single", "SINGLE"), ("married_joint", "JOINT"), ("married_separate", "SEPARATE"), ("head_of_household", "HEAD_OF_HOUSEHOLD")]

# The sheet's name for each state, its postal code and its full name.
STATES = {
    "Ala.": ("AL", "Alabama"), "Alaska": ("AK", "Alaska"), "Ariz.": ("AZ", "Arizona"), "Ark.": ("AR", "Arkansas"),
    "Calif.": ("CA", "California"), "Colo.": ("CO", "Colorado"), "Conn.": ("CT", "Connecticut"), "Del.": ("DE", "Delaware"),
    "Fla.": ("FL", "Florida"), "Ga.": ("GA", "Georgia"), "Hawaii": ("HI", "Hawaii"), "Idaho": ("ID", "Idaho"),
    "Ill.": ("IL", "Illinois"), "Ind.": ("IN", "Indiana"), "Iowa": ("IA", "Iowa"), "Kans.": ("KS", "Kansas"),
    "Ky.": ("KY", "Kentucky"), "La.": ("LA", "Louisiana"), "Maine": ("ME", "Maine"), "Md.": ("MD", "Maryland"),
    "Mass.": ("MA", "Massachusetts"), "Mich.": ("MI", "Michigan"), "Minn.": ("MN", "Minnesota"), "Miss.": ("MS", "Mississippi"),
    "Mo.": ("MO", "Missouri"), "Mont.": ("MT", "Montana"), "Nebr.": ("NE", "Nebraska"), "Nev.": ("NV", "Nevada"),
    "N.H.": ("NH", "New Hampshire"), "N.J.": ("NJ", "New Jersey"), "N.M.": ("NM", "New Mexico"), "N.Y.": ("NY", "New York"),
    "N.C.": ("NC", "North Carolina"), "N.D.": ("ND", "North Dakota"), "Ohio": ("OH", "Ohio"), "Okla.": ("OK", "Oklahoma"),
    "Ore.": ("OR", "Oregon"), "Pa.": ("PA", "Pennsylvania"), "R.I.": ("RI", "Rhode Island"), "S.C.": ("SC", "South Carolina"),
    "S.D.": ("SD", "South Dakota"), "Tenn.": ("TN", "Tennessee"), "Tex.": ("TX", "Texas"), "Utah": ("UT", "Utah"),
    "Vt.": ("VT", "Vermont"), "Va.": ("VA", "Virginia"), "Wash.": ("WA", "Washington"), "W.Va.": ("WV", "West Virginia"),
    "Wis.": ("WI", "Wisconsin"), "Wyo.": ("WY", "Wyoming"), "D.C.": ("DC", "District of Columbia"),
}


class Bad(Exception):
    """A source isn't laid out as expected."""


# ---------------------------------------------------------------- fetching

def fetch(url, cache, offline, keep=True):
    """The bytes at `url`, kept in `cache` under a name made from the URL (unless `keep` is
    off: --check writes nothing, the cache included)."""
    name = re.sub(r"[^A-Za-z0-9.]+", "_", url.split("://", 1)[-1])[-150:]
    path = cache / name
    if offline:
        if not path.exists():
            raise Bad(f"--offline, but {path} isn't there")
        return path.read_bytes()
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(request, timeout=60) as answer:
        if answer.status != 200:
            raise Bad(f"{url}: HTTP {answer.status}")
        data = answer.read()
    if not data:
        raise Bad(f"{url}: empty")
    if keep:
        path.write_bytes(data)
    return data


# ---------------------------------------------------------------- the YAML subset

def yaml_leaves(text, what):
    """{path: scalar} for the nested `key: value` lines of a PolicyEngine parameter file.

    Understands indentation-nested mappings, `- ` list items (each a path step `[n]`), full-line
    and trailing ` #` comments, and quoted scalars. Anything else stops the script.
    """
    leaves, stack, counts = {}, [], {}
    for number, raw in enumerate(text.splitlines(), 1):
        if "\t" in raw:
            raise Bad(f"{what}:{number}: a tab")
        line = raw.rstrip()
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        indent = len(line) - len(line.lstrip())
        body = line.strip()
        while stack and stack[-1][0] >= indent:
            stack.pop()
        if body.startswith("- "):
            parent = tuple(k for _, k in stack)
            counts[parent] = counts.get(parent, -1) + 1
            stack.append((indent, f"[{counts[parent]}]"))
            indent, body = indent + 2, body[2:].strip()
        match = re.fullmatch(r'("[^"]*"|[^:"\s][^:"]*?):(?:\s+(.*))?', body)
        if not match:
            if stack and stack[-1][1].startswith("["):
                leaves[tuple(k for _, k in stack)] = body  # a bare list item
                continue
            raise Bad(f"{what}:{number}: not `key: value`: {raw!r}")
        key, value = match.group(1).strip('"'), match.group(2)
        if value is not None and not value.startswith('"'):
            value = re.sub(r"\s+#.*$", "", value).strip()
        path = tuple(k for _, k in stack) + (key,)
        if value in (None, ""):
            stack.append((indent, key))
        else:
            if path in leaves:
                raise Bad(f"{what}:{number}: {'.'.join(path)} twice")
            leaves[path] = value.strip('"')
    return leaves


def dollars(text, what):
    if not re.fullmatch(r"\d{1,3}(_\d{3})*|\d+", text):
        raise Bad(f"{what}: not whole dollars: {text!r}")
    return int(text.replace("_", ""))


def ppm(rate, what):
    """A rate as parts per million (22% = 220000). At most three decimals of a percent."""
    try:
        value = float(rate)
    except ValueError:
        raise Bad(f"{what}: not a rate: {rate!r}") from None
    millionths = round(value * 1_000_000)
    if not (0 <= value < 0.5) or abs(value * 1_000_000 - millionths) > 1e-4 or millionths % 10:
        raise Bad(f"{what}: an unlikely rate: {rate!r}")
    return millionths


# ---------------------------------------------------------------- federal

def federal(brackets_yaml, deduction_yaml):
    b = yaml_leaves(brackets_yaml, "bracket.yaml")
    d = yaml_leaves(deduction_yaml, "amount.yaml")
    numbers = sorted({int(p[1]) for p in b if p[0] == "rates" and p[1].isdigit()})
    if numbers != list(range(1, 8)):
        raise Bad(f"bracket.yaml: expected rates 1 to 7, found {numbers}")
    years = {}
    for year in FEDERAL_YEARS:
        date = f"{year}-01-01"
        rates = []
        for n in numbers:
            dated = {p[2]: v for p, v in b.items() if p[:2] == ("rates", str(n)) and len(p) == 3 and re.fullmatch(r"\d{4}-\d\d-\d\d", p[2])}
            # A rate is statute: it stands from its date until the next one.
            held = [day for day in sorted(dated) if day <= date]
            if not held:
                raise Bad(f"bracket.yaml: no rate {n} for {year}")
            rates.append(ppm(dated[held[-1]], f"bracket.yaml rate {n}"))
        if rates != sorted(rates) or len(set(rates)) != 7:
            raise Bad(f"bracket.yaml: rates for {year} don't rise: {rates}")
        statuses = {}
        for ours, theirs in STATUSES + [("surviving_spouse", "SURVIVING_SPOUSE")]:
            uppers = []
            for n in numbers[:-1]:
                # Only a value written for this very year: PolicyEngine projects later years
                # from an index, and a projection is not a published figure.
                value = b.get(("thresholds", str(n), theirs, "values", date))
                if value is None:
                    raise Bad(f"bracket.yaml: no {theirs} threshold {n} dated {date} (not published yet?)")
                uppers.append(dollars(value, f"bracket.yaml {theirs} {n} {date}"))
            top = [v for p, v in b.items() if p[:4] == ("thresholds", "7", theirs, "values")]
            if not top or set(top) != {".inf"}:
                raise Bad(f"bracket.yaml: the top {theirs} bracket should have no upper end: {top}")
            if uppers != sorted(uppers) or len(set(uppers)) != 6 or uppers[0] <= 0:
                raise Bad(f"bracket.yaml: {theirs} thresholds for {year} don't rise: {uppers}")
            deduction = d.get((theirs, "values", date))
            if deduction is None:
                raise Bad(f"amount.yaml: no {theirs} standard deduction dated {date}")
            statuses[ours] = {
                "standard_deduction": dollars(deduction, f"amount.yaml {theirs} {date}"),
                "brackets": [{"over": over, "rate_ppm": rate} for over, rate in zip([0] + uppers, rates)],
            }
        if statuses.pop("surviving_spouse") != statuses["married_joint"]:
            raise Bad(f"{year}: a surviving spouse's schedule isn't the joint one")
        entry = {"tax_year": year}
        if year in FEDERAL_NOTES:
            entry["note"] = FEDERAL_NOTES[year]
        entry["checked_against"] = [{"document": name, "url": url} for name, url in IRS_CHECKED.get(year, [])]
        entry["filing"] = statuses
        years[str(year)] = entry
    return years


# ---------------------------------------------------------------- the spreadsheet

SHEET_NS = "{http://schemas.openxmlformats.org/spreadsheetml/2006/main}"
REL_NS = "{http://schemas.openxmlformats.org/officeDocument/2006/relationships}"


def sheet_rows(data, year, what, unnamed_ok=False):
    """The rows of the year's sheet: [(row number, {column letter: text})], blanks dropped.
    The sheet is the one named for the year; a lone sheet with another name is taken only
    with `unnamed_ok` (UNNAMED_SHEET), or last year's workbook could pass as this year's."""
    book = zipfile.ZipFile(io.BytesIO(data))
    strings = []
    if "xl/sharedStrings.xml" in book.namelist():
        for item in ET.fromstring(book.read("xl/sharedStrings.xml")).findall(f"{SHEET_NS}si"):
            strings.append("".join(t.text or "" for t in item.iter(f"{SHEET_NS}t")))
    sheets = [(s.get("name"), s.get(f"{REL_NS}id")) for s in ET.fromstring(book.read("xl/workbook.xml")).iter(f"{SHEET_NS}sheet")]
    named = [s for s in sheets if s[0].strip() == str(year)]
    if len(named) == 1:
        chosen = named[0]
    elif len(sheets) == 1 and unnamed_ok:
        chosen = sheets[0]
    elif len(sheets) == 1:
        raise Bad(f"{what}: its one sheet is named {sheets[0][0]!r}, not {year}: nothing says which year it holds (see UNNAMED_SHEET)")
    else:
        raise Bad(f"{what}: which sheet is {year}? It has {[s[0] for s in sheets]}")
    targets = {r.get("Id"): r.get("Target") for r in ET.fromstring(book.read("xl/_rels/workbook.xml.rels"))}
    target = targets[chosen[1]]
    path = target.lstrip("/") if target.startswith("/") else "xl/" + target
    rows = []
    for row in ET.fromstring(book.read(path)).iter(f"{SHEET_NS}row"):
        cells = {}
        for cell in row.findall(f"{SHEET_NS}c"):
            column = re.match(r"[A-Z]+", cell.get("r")).group(0)
            kind, value = cell.get("t"), cell.find(f"{SHEET_NS}v")
            if kind == "s" and value is not None:
                text = strings[int(value.text)]
            elif kind == "inlineStr":
                text = "".join(t.text or "" for t in cell.iter(f"{SHEET_NS}t"))
            elif value is not None:
                text = value.text or ""
            else:
                continue
            text = text.replace("\xa0", " ").strip()
            if text:
                cells[column] = text
        if cells:
            rows.append((int(row.get("r")), cells))
    return rows


def allowance(text, what):
    """A deduction or exemption cell: none, an amount, or an amount given as a tax credit."""
    if text is None:
        raise Bad(f"{what}: empty")
    if text in ("n.a.", "n.a"):
        return None
    credit = re.fullmatch(r"\$(\d{1,3}(?:,\d{3})*|\d+) credit", text)
    if credit:
        return {"credit": int(credit.group(1).replace(",", ""))}
    if re.fullmatch(r"\d+(\.0+)?", text):
        return {"amount": int(float(text))}
    raise Bad(f"{what}: not an amount, a credit or n.a.: {text!r}")


def whole(text, what):
    if not re.fullmatch(r"\d+(\.0+)?", text):
        raise Bad(f"{what}: not whole dollars: {text!r}")
    return int(float(text))


def states(data, year, what, unnamed_ok=False):
    rows = sheet_rows(data, year, what, unnamed_ok)
    head = [cells for _, cells in rows[:2]]
    expected = [
        {"B": "Single Filer", "E": "Married Filing Jointly", "H": "Standard Deduction", "J": "Personal Exemption"},
        {"A": "State", "B": "Rates", "D": "Brackets", "E": "Rates", "G": "Brackets", "H": "Single", "I": "Couple", "J": "Single", "K": "Couple", "L": "Dependent"},
    ]
    if head != expected:
        raise Bad(f"{what}: the headings aren't the ones expected: {head}")
    table, notes, current = {}, {}, None
    letters = r"[a-z]{1,2}"
    for number, cells in rows[2:]:
        where = f"{what} row {number}"
        a = cells.get("A", "")
        rest = {k: v for k, v in cells.items() if k != "A"}
        if set(cells) - set("ABCDEFGHIJKL"):
            raise Bad(f"{where}: a column past L: {cells}")
        note = re.fullmatch(rf"\(({letters})\)\s+(\S.*)", a, re.S)
        if note and not rest:
            if note.group(1) in notes:
                raise Bad(f"{where}: note ({note.group(1)}) twice")
            notes[note.group(1)] = re.sub(r"\s+", " ", note.group(2)).strip()
            current = None
            continue
        if notes:
            raise Bad(f"{where}: a row after the notes began: {cells}")
        marks = re.fullmatch(rf"(.*?)\s*\(({letters}(?:,\s*{letters})*)\)", a)
        name, marked = (marks.group(1).strip(), re.split(r",\s*", marks.group(2))) if marks else (a.strip(), [])
        if name:
            if name not in STATES:
                raise Bad(f"{where}: not a state: {a!r}")
            code = STATES[name][0]
            if code in table:
                raise Bad(f"{where}: {name} twice")
            current = table[code] = {"name": STATES[name][1], "wage_tax": True, "single": [], "joint": [], "notes": list(marked), "_deductions": None}
        elif current is None:
            raise Bad(f"{where}: a row before any state: {cells}")
        else:
            current["notes"] += marked
        if not rest:
            continue
        state = current
        # "none": no individual income tax.
        if rest.get("B") == "none" or rest.get("E") == "none":
            if not name or rest.get("B") != "none" or rest.get("E") != "none" or set(rest) - set("BEHIJKL"):
                raise Bad(f"{where}: `none` in an unexpected place: {cells}")
            state["wage_tax"] = False
        # Washington: a tax on capital gains income only, written two ways.
        elif re.fullmatch(r"[\d.]+% on capital gains income only", rest.get("B", "")):
            if rest.get("E") != rest["B"] or set(rest) - set("BEHIJKL"):
                raise Bad(f"{where}: capital gains row not as expected: {cells}")
            rate = ppm(str(float(rest["B"].split("%")[0]) / 100), where)
            state.update(wage_tax=False, capital_gains_only=True, single=[{"over": 0, "rate_ppm": rate}], joint=[{"over": 0, "rate_ppm": rate}])
        elif rest.get("B") == "Capital gains income only":
            if set(rest) != {"B"}:
                raise Bad(f"{where}: capital gains heading not as expected: {cells}")
            state.update(wage_tax=False, capital_gains_only=True)
            continue
        else:
            got = False
            for side, (r, gt, t) in (("single", "BCD"), ("joint", "EFG")):
                present = [c for c in (r, gt, t) if c in rest]
                if not present:
                    continue
                if len(present) != 3 or rest[gt] != ">":
                    raise Bad(f"{where}: a {side} bracket should be rate, >, amount: {cells}")
                state[side].append({"over": whole(rest[t], where), "rate_ppm": ppm(rest[r], where)})
                got = True
            if not got and not set(rest) & set("HIJKL"):
                raise Bad(f"{where}: nothing readable: {cells}")
        if set(rest) & set("HIJKL"):
            if state["_deductions"] is not None:
                raise Bad(f"{where}: deductions twice for {state['name']}")
            state["_deductions"] = {
                "standard_deduction": {"single": allowance(rest.get("H"), where + " H"), "joint": allowance(rest.get("I"), where + " I")},
                "personal_exemption": {"single": allowance(rest.get("J"), where + " J"), "joint": allowance(rest.get("K"), where + " K"), "dependent": allowance(rest.get("L"), where + " L")},
            }
    return finish_states(table, notes, year, what)


def finish_states(table, notes, year, what):
    missing = sorted({code for code, _ in STATES.values()} - set(table))
    if missing or len(table) != 51:
        raise Bad(f"{what}: {len(table)} states; missing {missing}")
    if not notes:
        raise Bad(f"{what}: no notes found")
    out = {}
    for code in sorted(table):
        state = table[code]
        deductions = state.pop("_deductions")
        if deductions is None:
            raise Bad(f"{what}: {code} has no deduction cells")
        for mark in state["notes"]:
            if mark not in notes:
                raise Bad(f"{what}: {code} cites note ({mark}), which the sheet doesn't have")
        taxed = state["wage_tax"] or state.get("capital_gains_only")
        for side in ("single", "joint"):
            overs = [b["over"] for b in state[side]]
            rates = [b["rate_ppm"] for b in state[side]]
            if bool(overs) != bool(taxed):
                raise Bad(f"{what}: {code} {side}: brackets {overs} but taxed={taxed}")
            if overs != sorted(set(overs)) or rates != sorted(set(rates)):
                raise Bad(f"{what}: {code} {side}: brackets don't rise: {state[side]}")
        if not taxed and any(v is not None for group in deductions.values() for v in group.values()):
            raise Bad(f"{what}: {code} has no income tax but has deductions: {deductions}")
        entry = {"name": state["name"], "wage_tax": state["wage_tax"]}
        if state.get("capital_gains_only"):
            entry["capital_gains_only"] = True
        if taxed:
            entry["single"], entry["joint"] = state["single"], state["joint"]
            entry.update(deductions)
        entry["notes"] = state["notes"]
        out[code] = entry
    untaxed = sorted(code for code, s in out.items() if not s["wage_tax"])
    if len(untaxed) < 7 or len(untaxed) > 12:
        raise Bad(f"{what}: {len(untaxed)} states without a wage tax ({untaxed}): implausible")
    caveats = []
    for code, text, checked in STATE_CAVEATS.get(year, []):
        if code and code not in out:
            raise Bad(f"STATE_CAVEATS {year}: {code!r} isn't a state")
        caveats.append({"state": code, "text": text, "checked": checked})
    return {"as_of": f"{year}-01-01", "caveats": caveats, "states": out, "notes": notes}


# ---------------------------------------------------------------- writing

def render(value, indent=0, width=118):
    """JSON with stable order, one bracket or small record per line."""
    flat = json.dumps(value, ensure_ascii=False)
    pad = "  " * indent
    if not isinstance(value, (dict, list)) or len(pad) + len(flat) <= width and not (isinstance(value, dict) and indent < 3):
        return flat
    if isinstance(value, dict):
        inner = [f"{pad}  {json.dumps(k, ensure_ascii=False)}: {render(v, indent + 1, width)}" for k, v in value.items()]
        return "{\n" + ",\n".join(inner) + f"\n{pad}}}"
    inner = [f"{pad}  {render(v, indent + 1, width)}" for v in value]
    return "[\n" + ",\n".join(inner) + f"\n{pad}]"


def source(url, data, today, previous, **more):
    """A source's record. The day fetched is kept from last time while its bytes are the same."""
    digest = hashlib.sha256(data).hexdigest()
    fetched = next((s.get("fetched") for s in previous if s.get("url") == url and s.get("sha256") == digest), None) or today
    return {"url": url, "fetched": fetched, "sha256": digest, **more}


def previous_sources(path):
    try:
        return json.loads(path.read_text(encoding="utf-8")).get("sources", [])
    except (OSError, ValueError):
        return []


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--cache", type=Path, default=REPO / "target" / "tax-tables", help="where downloads are kept")
    parser.add_argument("--offline", action="store_true", help="use the files already in the cache")
    parser.add_argument("--state", action="append", default=[], metavar="YEAR=URL", help="a state spreadsheet for a year (adds to, or replaces, STATE_SOURCES for this run)")
    parser.add_argument("--check", action="store_true", help="write nothing; exit 1 if the bundled files would change")
    args = parser.parse_args()
    keep = not args.check
    if keep:
        args.cache.mkdir(parents=True, exist_ok=True)
    today = datetime.date.today().isoformat()
    state_sources = dict(STATE_SOURCES)
    for item in args.state:
        year, _, url = item.partition("=")
        if not re.fullmatch(r"20\d\d", year) or not url.startswith("https://"):
            parser.error(f"--state wants YEAR=https://…, not {item!r}")
        state_sources[int(year)] = url

    files = {}
    path = OUT / "federal.json"
    before = previous_sources(path)
    brackets, deduction = fetch(PE_BRACKETS, args.cache, args.offline, keep), fetch(PE_DEDUCTION, args.cache, args.offline, keep)
    files[path] = {
        "about": "US federal income tax: brackets and the standard deduction by filing status. Written by scripts/tax-tables.py; don't edit by hand.",
        "sources": [
            source(PE_BRACKETS, brackets, today, before, what="rates and bracket thresholds", licence=PE_LICENCE),
            source(PE_DEDUCTION, deduction, today, before, what="standard deduction", licence=PE_LICENCE),
        ],
        "years": federal(brackets.decode("utf-8"), deduction.decode("utf-8")),
    }
    path = OUT / "states.json"
    before = previous_sources(path)
    sources, years = [], {}
    for year in sorted(state_sources):
        data = fetch(state_sources[year], args.cache, args.offline, keep)
        years[str(year)] = states(data, year, f"the {year} spreadsheet", unnamed_ok=UNNAMED_SHEET.get(year) == state_sources[year])
        sources.append(source(state_sources[year], data, today, before, what=f"state rates and brackets as of {year}-01-01", licence=TF_LICENCE))
    files[path] = {
        "about": "State individual income tax: rates and brackets for single and married-joint filers, standard deduction and personal exemption, as of 1 January of each year, from the Tax Foundation. Written by scripts/tax-tables.py; don't edit by hand.",
        "attribution": "Source: Tax Foundation, State Individual Income Tax Rates and Brackets (https://taxfoundation.org/data/all/state/state-income-tax-rates/); state tax statutes, forms, and instructions.",
        "sources": sources,
        "years": years,
    }

    changed = []
    for path, content in files.items():
        text = render(content) + "\n"
        json.loads(text)
        if not path.exists() or path.read_text(encoding="utf-8") != text:
            changed.append(path)
            if not args.check:
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text, encoding="utf-8")
    for path in files:
        print(("would change: " if args.check else "wrote: ") + str(path) if path in changed else f"unchanged: {path}")
    print(f"federal {', '.join(files[OUT / 'federal.json']['years'])}; states {', '.join(years)}")
    return 1 if args.check and changed else 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Bad as problem:
        sys.exit(f"tax-tables: {problem}")
