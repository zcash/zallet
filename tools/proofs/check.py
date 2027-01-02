#!/usr/bin/env python3
"""Run the proofs, and compare `SPEC-MAP.md` with the source in both directions.

Usage: tools/proofs/check.py [--map-only]
"""

import re
import subprocess
import sys

from mutants import PROOFS, ROOT, included_files

FUNCTION = re.compile(r"^\s*(?:pub(?:\([^)]*\))? )?(?:const )?(?:unsafe )?fn (\w+)", re.M)
RULE = re.compile(r"/// ([A-Z]{2}-\d+):")
# A function, or a constant that can call one.
ITEM = re.compile(r"^( *)(?:pub(?:\([^)]*\))? )?(?:const )?(?:fn (\w+)|const (\w+):)")
# `to_string` calls `Display::fmt`.
CALLED_AS = {"to_string": "fmt"}


def annotated_proofs(text):
    """Map each proof of a module to the rules that its documentation names."""
    proofs, rules, is_proof = {}, set(), False
    for line in map(str.strip, text.splitlines()):
        if name := re.match(r"fn (\w+)", line):
            if is_proof:
                proofs[name[1]] = rules
        elif line.startswith(("///", "#[")):
            rules = rules | set(RULE.findall(line))
            is_proof = is_proof or line in ("#[kani::proof]", "#[test]")
            continue
        rules, is_proof = set(), False
    return proofs


def words_of_items(text):
    """Map each function and each constant to the words in it, without the comments.

    `cargo fmt` puts the end of an item at the indentation of its start.
    """
    items, open_items = {}, []
    for line in text.splitlines():
        line = line.split("//")[0].rstrip()
        if item := ITEM.match(line):
            end = ";" if item[3] else "}"
            open_items.append((item[1] + end, end, items.setdefault(item[2] or item[3], set())))
        for _, _, words in open_items:
            words.update(CALLED_AS.get(word, word) for word in re.findall(r"\w+", line))
        open_items = [
            (last, end, words)
            for last, end, words in open_items
            if not (line.endswith(";") if end == ";" else line == last)
        ]
    return items


def reached(names, items):
    """Return the items that these items use, directly or through other items."""
    found, new = set(), set(names)
    while new:
        found |= new
        new = {word for name in new for word in items[name] if word in items} - found
    return found


def map_errors():
    """Return each difference between the map and the source."""
    rows = {}
    for line in (PROOFS / "SPEC-MAP.md").read_text().splitlines():
        if re.match(r"\| [A-Z]{2}-\d+ \|", line):
            cells = [cell.strip() for cell in line.strip("|").split("|")]
            if len(cells) != 6 or cells[0] in rows:
                return [f"bad or repeated row: {line}"]
            rows[cells[0]] = [set(re.findall(r"`(\w+)`", cells[n])) for n in (3, 4)]

    files = included_files()
    proofs, sources, uses = {}, [], {}
    for path in (PROOFS / "src").glob("*.rs"):
        text = path.read_text()
        found = annotated_proofs(text)
        proofs |= found
        items = words_of_items(text)
        if path.stem in files:
            # The unit tests of a source file are at its end.
            source = (ROOT / files[path.stem]).read_text().split("#[cfg(test)]")[0]
            sources.append(source)
            for name, words in words_of_items(source).items():
                items.setdefault(name, set()).update(words)
        uses |= {name: reached([name], items) for name in found}
    pairs = {
        "proof": (
            {(rule, name) for rule, (_, names) in rows.items() for name in names},
            {(rule, name) for name, rules in proofs.items() for rule in rules},
        ),
        "function": (
            set().union(*(code for code, _ in rows.values())),
            {name for text in sources for name in FUNCTION.findall(text)},
        ),
    }
    errors = [f"{rule}: no code or no proof" for rule, cells in rows.items() if not all(cells)]
    errors += [f"proof without a rule: {name}" for name, rules in proofs.items() if not rules]
    for rule, (code, names) in rows.items():
        used = set().union(*(uses.get(name, set()) for name in names))
        errors += [f"{rule}: no proof of this rule uses {name}" for name in sorted(code - used)]
    for kind, (mapped, found) in pairs.items():
        errors += [f"{kind} not in SPEC-MAP.md: {name}" for name in sorted(found - mapped)]
        errors += [f"{kind} not in the source: {name}" for name in sorted(mapped - found)]
    return errors


def proof_errors():
    """Run the native tests and the Kani proofs at the same time."""
    commands = {
        "native tests": ["cargo", "test", "-q", "-p", "proofs", "--lib"],
        "Kani": ["cargo", "kani", "-p", "proofs", "--target-dir", "target/kani", "-j"]
        + ["--output-format=terse"],
    }
    running = {
        name: subprocess.Popen(
            command, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True
        )
        for name, command in commands.items()
    }
    errors = []
    for name, process in running.items():
        output, _ = process.communicate()
        if process.returncode != 0:
            errors.append(f"{name} failed:\n{output[-4000:]}")
        # Kani passes a proof whose assumptions exclude an expected case.
        covers = re.findall(r"(\d+) of (\d+) cover properties satisfied", output)
        errors += [f"{name}: {a} of {b} covers reached" for a, b in covers if a != b]
        if name == "Kani":
            proofs = sum(text.count("#[kani::proof]") for text in
                         (path.read_text() for path in (PROOFS / "src").glob("*.rs")))
            if f"{proofs} successfully verified harnesses" not in output:
                errors.append(f"Kani did not verify {proofs} proofs")
    return errors


def main():
    errors = map_errors()
    if "--map-only" not in sys.argv[1:]:
        errors += proof_errors()
    print("\n".join(errors) or "SPEC-MAP.md, the proofs and the source agree.")
    sys.exit(1 if errors else 0)


if __name__ == "__main__":
    main()
