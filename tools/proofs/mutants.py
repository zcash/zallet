#!/usr/bin/env python3
"""Check that the proofs cover the code: each change to the code must break a proof.

`cargo mutants` lists the changes. This script applies each one to a copy of the repository
and runs the proofs of the changed file. A change that breaks no proof is behavior that the
models do not describe. The script then fails, unless `SPEC-MAP.md` lists the change as
equivalent. The script also fails if a run exceeds the time limit, because it has no result.

Usage: tools/proofs/mutants.py [--jobs N] [file name, for example privacy.rs ...]
"""

import argparse
import concurrent.futures
import json
import os
import queue
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PROOFS = ROOT / "tools/proofs"
# Seconds for one run of the proofs of one file. The slowest file needs about 20.
TIME_LIMIT = 90
FAILED_TEST = re.compile(r"^test \S+ \.\.\. FAILED$", re.M)


def included_files():
    """Map each proof module to the source file that it includes."""
    files = {}
    for module in sorted((PROOFS / "src").glob("*.rs")):
        for path in re.findall(r'#\[path = "([^"]+)"\]', module.read_text()):
            files[module.stem] = (module.parent / path).resolve().relative_to(ROOT)
    return files


def run(command, cwd):
    """Return "pass", "fail", "timeout" or "build error".

    Each result needs its own evidence in the output. A crash of a tool is not a result.
    """
    process = subprocess.Popen(
        command,
        cwd=cwd,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        start_new_session=True,
    )
    try:
        output, _ = process.communicate(timeout=TIME_LIMIT)
    except subprocess.TimeoutExpired:
        os.killpg(process.pid, 9)
        output, _ = process.communicate()
        # A change can make one test endless. Another test that failed is a result.
        if not FAILED_TEST.search(output):
            return "timeout"
    # Without a new build, the result belongs to other source text.
    if not re.search(r"^\s*Compiling proofs v", output, re.M):
        raise RuntimeError(f"no new build of the proofs in {cwd}:\n{output[-4000:]}")
    if process.returncode == 0:
        return "pass"
    # `cargo test` prints a line for each test, and Kani prints a text for each assertion.
    if FAILED_TEST.search(output) or "Failed Checks: " in output:
        return "fail"
    compiler_crash = re.search("internal compiler error|panicked", output)
    if "could not compile `proofs`" in output and not compiler_crash:
        return "build error"
    raise RuntimeError(f"no result of {command} in {cwd}:\n{output[-4000:]}")


def check(tree, module):
    """Run the native tests of a module, then its Kani proofs if the tests pass."""
    if "#[cfg(test)]" in (PROOFS / f"src/{module}.rs").read_text():
        result = run(
            ["cargo", "test", "-p", "proofs", "--lib", f"{module}::"], tree
        )
        if result != "pass":
            return result
    return run(
        ["cargo", "kani", "-p", "proofs", "--target-dir", "target/kani", "-j", "2"]
        + ["--output-format=terse", "--harness", f"{module}::"],
        tree,
    )


def copy_tree(target):
    """Copy the tracked and the new files of the repository."""
    listed = subprocess.run(
        ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    for name in filter(None, listed.split("\0")):
        if (ROOT / name).is_file():
            (target / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(ROOT / name, target / name)


def remove_proof_builds(tree):
    """Remove the build of the proof crate, and keep the builds of its dependencies.

    Cargo records the absolute path of each source file outside the crate. In a copy of the
    tree, this path names the source of the first tree. Cargo then does not see a change.
    """
    for path in list((tree / "target").rglob("*proofs*")):
        if re.match(r"(lib)?proofs\b", path.name) and path.exists():
            shutil.rmtree(path) if path.is_dir() else path.unlink()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) // 2))
    parser.add_argument("files", nargs="*")
    args = parser.parse_args()

    modules = {
        str(path): module
        for module, path in included_files().items()
        if not args.files or path.name in args.files
    }
    command = ["cargo", "mutants", "--list", "--json", "-p", "zallet-core"]
    for path in modules:
        command += ["-f", path]
    listed = subprocess.run(command, cwd=ROOT, check=True, capture_output=True, text=True)
    mutants = json.loads(listed.stdout)
    listed_equivalent = re.findall(r"^- `(.+?)`:", (PROOFS / "SPEC-MAP.md").read_text(), re.M)
    names = {Path(path).name for path in modules}
    equivalent = {
        name for name in listed_equivalent if not args.files or name.split(":")[0] in names
    }

    start = time.monotonic()
    results = {}
    with tempfile.TemporaryDirectory() as scratch:
        trees = queue.Queue()

        first = Path(scratch) / "0"
        first.mkdir()
        copy_tree(first)
        for module in modules.values():
            if (result := check(first, module)) != "pass":
                sys.exit(f"The proofs of {module} before any change: {result}")
            remove_proof_builds(first)
        # A copy keeps the compiled dependencies.
        for n in range(1, args.jobs):
            shutil.copytree(first, Path(scratch) / str(n), symlinks=True)
        for n in range(args.jobs):
            trees.put(Path(scratch) / str(n))
        print(f"prepared in {time.monotonic() - start:.0f} s", flush=True)

        def examine(mutant):
            tree = trees.get()
            source = tree / mutant["file"]
            original = source.read_text()
            try:
                subprocess.run(
                    ["patch", "-s", "-p0", mutant["file"]],
                    cwd=tree,
                    input=mutant["diff"],
                    text=True,
                    check=True,
                )
                return mutant, check(tree, modules[mutant["file"]])
            finally:
                source.write_text(original)
                trees.put(tree)

        with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
            for mutant, result in pool.map(examine, mutants):
                # The name without the line number, so that it survives an edit above it.
                name = re.sub(r"^.*/([^/]+\.rs):\d+:\d+: ", r"\1: ", mutant["name"])
                results.setdefault(result, []).append(name)

    survivors = results.get("pass", [])
    missed = [name for name in survivors if name not in equivalent]
    stale = equivalent - set(survivors)
    timeouts = results.get("timeout", [])
    for result, names in sorted(results.items()):
        print(f"{result}: {len(names)}")
    for name in results.get("build error", []):
        print(f"  build error: {name}")
    for name in timeouts:
        print(f"  NO RESULT IN {TIME_LIMIT} s: {name}")
    for name in missed:
        print(f"  NOT COVERED: {name}")
    for name in stale:
        print(f"  listed as equivalent, but it breaks a proof or does not exist: {name}")
    print(f"{len(mutants)} changes in {time.monotonic() - start:.0f} s")
    sys.exit(1 if missed or stale or timeouts else 0)


if __name__ == "__main__":
    main()
