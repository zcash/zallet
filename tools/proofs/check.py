#!/usr/bin/env python3
"""Run the proofs, and compare `SPEC-MAP.md` with the source in both directions.

Usage: tools/proofs/check.py [--map-only]
"""

import re
import subprocess
import sys

from mutants import PROOFS, ROOT, included_files

FUNCTION = re.compile(r"^\s*(?:pub(?:\([^)]*\))? )?(?:const )?(?:unsafe )?fn (\w+)", re.M)
PROOF = re.compile(r"#\[(?:kani::proof|test)\]\n(?:\s*#\[.*\]\n)*\s*fn (\w+)")
RULE = re.compile(r"^\s*/// ([A-Z]{2}-\d+):", re.M)


def map_errors():
    """Return each difference between the map and the source."""
    rows = {}
    for line in (PROOFS / "SPEC-MAP.md").read_text().splitlines():
        if re.match(r"\| [A-Z]{2}-\d+ \|", line):
            cells = [cell.strip() for cell in line.strip("|").split("|")]
            if len(cells) != 6 or cells[0] in rows:
                return [f"bad or repeated row: {line}"]
            rows[cells[0]] = [set(re.findall(r"`(\w+)`", cells[n])) for n in (3, 4)]

    modules = [path.read_text() for path in (PROOFS / "src").glob("*.rs")]
    # The unit tests of a source file are at its end.
    sources = [
        (ROOT / path).read_text().split("#[cfg(test)]")[0]
        for path in included_files().values()
    ]
    pairs = {
        "rule": (set(rows), {rule for text in modules for rule in RULE.findall(text)}),
        "proof": (
            set().union(*(proofs for _, proofs in rows.values())),
            {name for text in modules for name in PROOF.findall(text)},
        ),
        "function": (
            set().union(*(code for code, _ in rows.values())),
            {name for text in sources for name in FUNCTION.findall(text)},
        ),
    }
    errors = [f"{rule}: no code or no proof" for rule, cells in rows.items() if not all(cells)]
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
