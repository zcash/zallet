#!/usr/bin/env python3
"""Checks for the Zallet engineering guide (book/src/engineering).

Standard library only. Run from anywhere:

    book/engineering-tools/check.py [--zcashd-src DIR] [--zips-src DIR]
                                    [--cargo-registry DIR] [--drift COMMIT]

Checks:
  links      every relative link and fragment resolves; every page is in
             SUMMARY.md and is linked from another engineering page
  glossary   the first use of each glossary term on a page is a glossary link;
             no unused entry
  citations  each source citation names the baseline revision, the path exists,
             and the cited symbol occurs at the cited location; each cited ZIP
             section and protocol specification label exists
  template   required sections; BCP 14 key words only where BCP 14 is cited
  diagrams   every .puml has an .svg and evidence lines whose symbols exist;
             every image exists and has alt text

External trees (zcashd, ZIPs, the cargo registry) are checked when present and
skipped with a notice otherwise.
"""

from __future__ import annotations

import argparse
import glob
import os
import re
import subprocess
import sys
from collections import defaultdict

ZALLET_COMMIT = "60175376b95cbab0cb833b6d3258b236aba390c8"
ZCASHD_COMMIT = "558f686599586f55def3db86955d74d3be44605e"

TOOLS = os.path.dirname(os.path.abspath(__file__))
BOOK = os.path.dirname(TOOLS)
REPO = os.path.dirname(BOOK)
SRC = os.path.join(BOOK, "src")
ENG = os.path.join(SRC, "engineering")

# Pages that follow the full page template.
TEMPLATE_DIRS = ("architecture", "zcashd-gap")
# Pages exempt from the glossary first-use rule.
GLOSSARY_EXEMPT = {"glossary.md", "references.md"}

errors: list[str] = []
notices: list[str] = []


def err(page: str, msg: str) -> None:
    errors.append(f"{os.path.relpath(page, BOOK)}: {msg}")


def read(path: str) -> str:
    with open(path, encoding="utf-8") as f:
        return f.read()


def slug(heading: str) -> str:
    """mdBook's heading-to-fragment rule."""
    text = re.sub(r"`([^`]*)`", r"\1", heading)
    text = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", text)
    out = []
    for ch in text.strip().lower():
        if ch.isalnum() or ch in "-_":
            out.append(ch)
        elif ch.isspace():
            out.append("-")
    return "".join(out)


def strip_code(text: str, keep_inline: bool = False) -> str:
    """Blanks fenced code, HTML comments and (optionally) inline code,
    preserving offsets and newlines."""

    def blank(m: re.Match) -> str:
        return re.sub(r"[^\n]", " ", m.group(0))

    text = re.sub(r"^(```|~~~).*?^\1[^\n]*$", blank, text, flags=re.S | re.M)
    text = re.sub(r"<!--.*?-->", blank, text, flags=re.S)
    if not keep_inline:
        text = re.sub(r"`[^`\n]*`", blank, text)
    return text


def anchors(path: str) -> set[str]:
    text = strip_code(read(path), keep_inline=True)
    found: set[str] = set()
    counts: dict[str, int] = defaultdict(int)
    for m in re.finditer(r"^#{1,6}\s+(.*?)\s*$", text, flags=re.M):
        s = slug(m.group(1))
        n = counts[s]
        counts[s] += 1
        found.add(s if n == 0 else f"{s}-{n}")
    for m in re.finditer(r'<a\s+(?:id|name)="([^"]+)"', text):
        found.add(m.group(1))
    return found


LINK = re.compile(r"(!?)\[((?:[^\[\]]|\[[^\]]*\])*)\]\(([^)\s]+)(?:\s+\"[^\"]*\")?\)")


def pages() -> list[str]:
    return sorted(glob.glob(os.path.join(ENG, "**", "*.md"), recursive=True))


# --------------------------------------------------------------------- links


def check_links(all_pages: list[str]) -> None:
    summary = read(os.path.join(SRC, "SUMMARY.md"))
    listed = {
        os.path.normpath(os.path.join(SRC, m.group(3)))
        for m in LINK.finditer(summary)
        if not m.group(3).startswith("http")
    }
    inbound: dict[str, int] = defaultdict(int)
    anchor_cache: dict[str, set[str]] = {}

    for page in all_pages:
        if page not in listed:
            err(page, "not listed in SUMMARY.md")
        text = strip_code(read(page), keep_inline=True)
        for m in LINK.finditer(text):
            target = m.group(3)
            if re.match(r"[a-z][a-z0-9+.-]*:", target):
                continue
            path, _, frag = target.partition("#")
            dest = page if not path else os.path.normpath(
                os.path.join(os.path.dirname(page), path)
            )
            if not os.path.exists(dest):
                err(page, f"broken link: {target}")
                continue
            if dest != page and dest.startswith(ENG) and dest.endswith(".md"):
                inbound[dest] += 1
            if frag and dest.endswith(".md"):
                if dest not in anchor_cache:
                    anchor_cache[dest] = anchors(dest)
                if frag not in anchor_cache[dest]:
                    err(page, f"missing fragment: {target}")

    root = os.path.join(ENG, "README.md")
    for page in all_pages:
        if page != root and inbound[page] == 0:
            err(page, "orphan: no other engineering page links here")


# ------------------------------------------------------------------ glossary


def load_glossary() -> dict[str, str]:
    """Maps each term and alias (lower case) to its glossary fragment."""
    path = os.path.join(ENG, "glossary.md")
    if not os.path.exists(path):
        return {}
    terms: dict[str, str] = {}
    current = None
    for line in read(path).splitlines():
        h = re.match(r"^###\s+(.*?)\s*$", line)
        if h:
            name = re.sub(r"`", "", h.group(1))
            current = slug(h.group(1))
            key = name.lower()
            if key in terms:
                err(path, f"duplicate glossary term: {name}")
            terms[key] = current
            continue
        a = re.match(r"^Aliases:\s*(.*)$", line)
        if a and current:
            for alias in a.group(1).split(","):
                alias = alias.strip().strip(".").replace("`", "")
                if not alias:
                    continue
                key = alias.lower()
                if key in terms and terms[key] != current:
                    err(path, f"alias defined twice: {alias}")
                terms[key] = current
    return terms


def term_regex(term: str) -> re.Pattern:
    body = re.escape(term).replace(r"\ ", r"[\s-]+")
    return re.compile(rf"(?<![\w-]){body}(?:e?s)?(?![\w-])", re.I)


def check_glossary(all_pages: list[str]) -> None:
    terms = load_glossary()
    if not terms:
        notices.append("glossary.md missing or empty: glossary checks skipped")
        return
    gloss_path = os.path.join(ENG, "glossary.md")
    ordered = sorted(terms, key=len, reverse=True)
    compiled = {t: term_regex(t) for t in ordered}
    used: set[str] = set()

    for page in all_pages:
        raw = read(page)
        text = strip_code(raw)
        # Blank headings, images, and the "Aliases:"-style metadata lines.
        text = re.sub(r"^#{1,6}\s.*$", lambda m: " " * len(m.group(0)), text, flags=re.M)
        text = re.sub(r"!\[[^\]]*\]\([^)]*\)", lambda m: " " * len(m.group(0)), text)
        # Blank explicit anchors: an identifier is not a use of a term.
        text = re.sub(r"<a id=\"[^\"]*\">", lambda m: " " * len(m.group(0)), text)

        # Record glossary links and where they are; blank every link target.
        link_spans: list[tuple[int, int, str | None]] = []
        chars = list(text)
        for m in LINK.finditer(text):
            target = m.group(3)
            frag = None
            path, _, f = target.partition("#")
            if path and os.path.normpath(
                os.path.join(os.path.dirname(page), path)
            ) == gloss_path:
                frag = f
                used.add(f)
            elif not path and page == gloss_path:
                frag = f
                used.add(f)
            link_spans.append((m.start(2), m.end(2), frag))
            for i in range(m.end(2), m.end()):
                chars[i] = " "
        text = "".join(chars)

        if os.path.basename(page) in GLOSSARY_EXEMPT:
            continue

        def link_at(pos: int) -> tuple[bool, str | None]:
            for s, e, frag in link_spans:
                if s <= pos < e:
                    return True, frag
            return False, None

        masked = list(text)
        linked: set[str] = set()
        reported: set[str] = set()
        hits: list[tuple[int, str, str]] = []
        for term in ordered:
            rx = compiled[term]
            for m in rx.finditer("".join(masked)):
                hits.append((m.start(), term, m.group(0)))
                for i in range(m.start(), m.end()):
                    masked[i] = "\x00"
        for pos, term, shown in sorted(hits):
            frag = terms[term]
            inside, target = link_at(pos)
            if inside and target == frag:
                linked.add(frag)
            elif frag not in linked and frag not in reported:
                line = text.count("\n", 0, pos) + 1
                reported.add(frag)
                if inside and target is not None:
                    err(page, f"line {line}: '{shown}' links to #{target}, expected #{frag}")
                elif inside:
                    # First use sits inside a link to another target (a
                    # reference entry, a citation): the reader has a link.
                    reported.discard(frag)
                    linked.add(frag)
                else:
                    err(page, f"line {line}: first use of '{shown}' is not a link to glossary.md#{frag}")

    for frag in sorted(set(terms.values()) - used):
        err(gloss_path, f"glossary entry never linked: #{frag}")


# ----------------------------------------------------------------- citations

GITHUB = re.compile(
    r"https://github\.com/zcash/(zallet|zcash)/blob/([0-9a-f]+)/([^#)\s]+)(?:#L(\d+)(?:-L(\d+))?)?$"
)
DOCSRS = re.compile(
    r"https://docs\.rs/crate/([A-Za-z0-9_-]+)/([^/]+)/source/([^#)\s]+)(?:#L?(\d+)(?:-L?(\d+))?)?$"
)
ZIP = re.compile(r"https://zips\.z\.cash/zip-(\d{4})(?:#([^)\s]+))?$")
SPEC = re.compile(r"https://zips\.z\.cash/protocol/protocol\.pdf(?:#([^)\s]+))?$")


def symbols_in(link_text: str) -> list[str]:
    """Code spans after the section sign are the cited symbols."""
    _, sep, tail = link_text.partition("§")
    if not sep:
        return []
    return re.findall(r"`([^`]+)`", tail)


def symbol_needle(symbol: str) -> str:
    last = re.split(r"::|\.", symbol.strip())[-1]
    return re.sub(r"[()!<>].*$", "", last)


_zip_fragment_cache: dict[str, dict[str, str]] = {}


def zip_fragments(path: str) -> dict[str, str]:
    """Maps each section fragment of a published ZIP to its heading.

    zips.z.cash renders Markdown ZIPs with MultiMarkdown, which deletes the
    spaces of a heading and keeps its hyphens, and which takes a trailing
    `[label]` as the fragment. It renders reStructuredText ZIPs with docutils,
    which turns every run of other characters into one hyphen.
    """
    if path in _zip_fragment_cache:
        return _zip_fragment_cache[path]
    text = read(path)
    found: dict[str, str] = {}
    if path.endswith(".md"):
        for m in re.finditer(r"^#{1,6}\s+(.*?)\s*#*\s*$", strip_code(text, keep_inline=True), flags=re.M):
            title = m.group(1)
            label = re.search(r"\s*\[([^\]]+)\]$", title)
            if label:
                title = title[: label.start()]
            key = label.group(1) if label else title
            found[re.sub(r"[^\w.:\u0080-\uffff-]", "", key.lower())] = title
    else:
        lines = text.split("\n")
        for title, rule in zip(lines, lines[1:]):
            rule = rule.rstrip()
            if (
                title.strip()
                and not title.startswith(" ")
                and re.fullmatch(r"([^\w\s])\1{2,}", rule)
                and len(rule) >= len(title.rstrip())
            ):
                found[re.sub(r"[^a-z0-9]+", "-", title.lower()).strip("-")] = title.strip()
    _zip_fragment_cache[path] = found
    return found


_baseline_cache: dict[str, list[str] | None] = {}


def zallet_baseline_lines(path: str) -> list[str] | None:
    """Lines of a Zallet file at the baseline commit, or None if it is absent.

    Citations are permalinks to the baseline, so they are checked against that
    commit and not against the working tree, which moves on.
    """
    if path not in _baseline_cache:
        out = subprocess.run(
            ["git", "-C", REPO, "show", f"{ZALLET_COMMIT}:{path}"],
            capture_output=True, text=True,
        )
        _baseline_cache[path] = out.stdout.splitlines() if out.returncode == 0 else None
    return _baseline_cache[path]


def check_located(page: str, label: str, path: str, link_text: str,
                  start: str | None, end: str | None,
                  zallet_path: str | None = None) -> None:
    if zallet_path is not None:
        found = zallet_baseline_lines(zallet_path)
        if found is None:
            err(page, f"cited path does not exist at the baseline: {label}")
            return
        lines = found
    else:
        if not os.path.isfile(path):
            err(page, f"cited path does not exist: {label}")
            return
        lines = read(path).splitlines()
    for symbol in symbols_in(link_text):
        needle = symbol_needle(symbol)
        if not needle:
            continue
        rx = re.compile(rf"(?<![A-Za-z0-9_]){re.escape(needle)}(?![A-Za-z0-9_])")
        if start is None:
            if not any(rx.search(l) for l in lines):
                err(page, f"symbol `{symbol}` not found in {label}")
            continue
        lo = max(int(start) - 4, 0)
        hi = (int(end) if end else int(start)) + 40
        if not any(rx.search(l) for l in lines[lo:hi]):
            where = "elsewhere in the file" if any(rx.search(l) for l in lines) else "nowhere in the file"
            err(page, f"symbol `{symbol}` not near {label}#L{start} (found {where})")


EVIDENCE = re.compile(r"^'\s*evidence:\s*(\S+)\s+(\S+)\s*§\s*(.+?)\s*$")


def check_diagram_evidence(args: argparse.Namespace, cited: set[str], skipped: set[str]) -> None:
    """Each diagram of Zallet or zcashd code lists the evidence for its elements
    and edges as comment lines:

        ' evidence: zallet zallet-core/src/components/sync.rs § `WalletSync::spawn`
        ' evidence: zcashd src/wallet/wallet.h § `CWallet`
        ' evidence: zcash_client_backend-0.26.0 src/data_api.rs § `put_blocks`

    A diagram with no code behind it (a protocol concept, a context diagram)
    declares that instead:

        ' evidence: none (concept diagram)
    """
    registries = glob.glob(os.path.join(args.cargo_registry, "*")) if args.cargo_registry else []
    for puml in sorted(glob.glob(os.path.join(ENG, "diagrams", "*.puml"))):
        text = read(puml)
        lines = [l for l in text.splitlines() if re.match(r"^'\s*evidence:", l)]
        if not lines:
            err(puml, "no evidence lines")
        if "style.puml" not in text:
            err(puml, "does not include the shared style")
        for line in lines:
            if re.match(r"^'\s*evidence:\s*none\b", line):
                continue
            m = EVIDENCE.match(line)
            if not m:
                err(puml, f"malformed evidence line: {line}")
                continue
            source, path, symbols = m.groups()
            if source == "zallet":
                cited.add(path)
                root = REPO
            elif source == "zcashd":
                if not (args.zcashd_src and os.path.isdir(args.zcashd_src)):
                    skipped.add("zcashd")
                    continue
                root = args.zcashd_src
            else:
                roots = [os.path.join(r, source) for r in registries]
                roots = [r for r in roots if os.path.isdir(r)]
                if not roots:
                    skipped.add(source)
                    continue
                root = roots[0]
            check_located(puml, f"{source} {path}", os.path.join(root, path),
                          "§ " + symbols, None, None,
                          zallet_path=path if source == "zallet" else None)


def check_citations(all_pages: list[str], args: argparse.Namespace) -> set[str]:
    cited: set[str] = set()
    registries = glob.glob(os.path.join(args.cargo_registry, "*")) if args.cargo_registry else []
    skipped: set[str] = set()
    for page in all_pages:
        text = strip_code(read(page), keep_inline=True)
        for m in LINK.finditer(text):
            link_text, target = m.group(2), m.group(3)
            g = GITHUB.match(target)
            if g:
                repo, commit, path, start, end = g.groups()
                if repo == "zallet":
                    if commit != ZALLET_COMMIT:
                        err(page, f"Zallet citation not at the baseline commit: {path}")
                    cited.add(path)
                    check_located(page, path, os.path.join(REPO, path), link_text, start, end,
                                  zallet_path=path)
                else:
                    if commit != ZCASHD_COMMIT:
                        err(page, f"zcashd citation not at the baseline commit: {path}")
                    if args.zcashd_src and os.path.isdir(args.zcashd_src):
                        check_located(page, f"zcashd {path}", os.path.join(args.zcashd_src, path),
                                      link_text, start, end)
                    else:
                        skipped.add("zcashd")
                continue
            d = DOCSRS.match(target)
            if d:
                crate, version, path, start, end = d.groups()
                roots = [os.path.join(r, f"{crate}-{version}") for r in registries]
                roots = [r for r in roots if os.path.isdir(r)]
                if roots:
                    check_located(page, f"{crate} {version} {path}",
                                  os.path.join(roots[0], path), link_text, start, end)
                else:
                    skipped.add(f"{crate} {version}")
                continue
            z = ZIP.match(target)
            if z:
                if args.zips_src and os.path.isdir(args.zips_src):
                    found = glob.glob(os.path.join(args.zips_src, "zips", f"zip-{z.group(1)}.*"))
                    found = [f for f in found if f.endswith((".md", ".rst"))]
                    if not found:
                        err(page, f"no such ZIP: {z.group(1)}")
                    elif z.group(2) and z.group(2) not in zip_fragments(found[0]):
                        err(page, f"no such section: zip-{z.group(1)}#{z.group(2)}")
                else:
                    skipped.add("ZIPs")
                continue
            s = SPEC.match(target)
            if s and s.group(1):
                tex = os.path.join(args.zips_src or "", "protocol", "protocol.tex")
                if os.path.isfile(tex):
                    if "{" + s.group(1) + "}" not in read(tex):
                        err(page, f"no such protocol specification label: {s.group(1)}")
                else:
                    skipped.add("protocol specification")
    check_diagram_evidence(args, cited, skipped)
    for what in sorted(skipped):
        msg = f"citations into {what} not checked: source tree not available"
        if args.allow_missing_trees:
            notices.append(msg)
        else:
            errors.append(msg + " (pass --allow-missing-trees to accept)")
    return cited


# ------------------------------------------------------------------ template


def check_template(all_pages: list[str]) -> None:
    for page in all_pages:
        rel = os.path.relpath(page, ENG)
        raw = read(page)
        text = strip_code(raw)
        if not re.match(r"#\s+\S", raw):
            err(page, "does not start with a level-1 heading")
        if re.search(r"^Status:\s+Stub\b", raw, flags=re.M):
            continue
        if rel.split(os.sep)[0] in TEMPLATE_DIRS:
            for section in ("References",):
                if not re.search(rf"^##\s+{section}\s*$", raw, flags=re.M):
                    err(page, f"missing section: {section}")
            if not re.search(r"^Status:\s+(Stub|Draft|Reviewed|Verified)\b", raw, flags=re.M):
                err(page, "missing or invalid Status line")
            if ZALLET_COMMIT[:7] not in raw:
                err(page, "missing Baseline")
        if rel != "conventions.md" and re.search(r"(?<![\w-])(MUST|SHOULD|SHALL)(?![\w-])", text):
            if "references.md#bcp-14" not in raw:
                err(page, "uses BCP 14 key words without citing references.md#bcp-14")


# ------------------------------------------------------------------ diagrams


def check_diagrams(all_pages: list[str]) -> None:
    ddir = os.path.join(ENG, "diagrams")
    embedded: set[str] = set()
    for page in all_pages:
        text = strip_code(read(page), keep_inline=True)
        for m in LINK.finditer(text):
            if not m.group(1):
                continue
            dest = os.path.normpath(os.path.join(os.path.dirname(page), m.group(3)))
            embedded.add(dest)
            if not m.group(2).strip():
                err(page, f"image without alternative text: {m.group(3)}")
    for puml in sorted(glob.glob(os.path.join(ddir, "*.puml"))):
        svg = puml[:-5] + ".svg"
        if not os.path.exists(svg):
            err(puml, "no rendered SVG")
        elif svg not in embedded:
            err(svg, "diagram is not embedded in any page")
    for svg in sorted(glob.glob(os.path.join(ddir, "*.svg"))):
        if not os.path.exists(svg[:-4] + ".puml"):
            err(svg, "SVG without PlantUML source")


# --------------------------------------------------------------------- drift


def drift(cited: set[str], commit: str) -> int:
    out = subprocess.run(
        ["git", "-C", REPO, "diff", "--name-only", ZALLET_COMMIT, commit],
        capture_output=True, text=True, check=True,
    ).stdout.split()
    changed = sorted(cited & set(out))
    for path in changed:
        print(f"changed since baseline: {path}")
    print(f"{len(changed)} cited file(s) changed between {ZALLET_COMMIT[:7]} and {commit}")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--zcashd-src", default=os.environ.get("ZCASHD_SRC"))
    ap.add_argument("--zips-src", default=os.environ.get("ZIPS_SRC"))
    ap.add_argument("--cargo-registry", default=os.path.expanduser("~/.cargo/registry/src"))
    ap.add_argument("--drift", metavar="COMMIT")
    ap.add_argument("--allow-missing-trees", action="store_true",
                    help="do not fail when zcashd, ZIPs or a crate source is unavailable")
    args = ap.parse_args()

    all_pages = pages()
    check_links(all_pages)
    check_glossary(all_pages)
    cited = check_citations(all_pages, args)
    check_template(all_pages)
    check_diagrams(all_pages)

    if args.drift:
        return drift(cited, args.drift)

    for n in notices:
        print(f"notice: {n}")
    for e in errors:
        print(e)
    print(f"{len(all_pages)} pages, {len(cited)} Zallet files cited, {len(errors)} error(s)")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
