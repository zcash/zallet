#!/usr/bin/env bash
# Renders every PlantUML source in book/src/engineering/diagrams to SVG.
#
#   render-diagrams.sh           render in place
#   render-diagrams.sh --check   fail if a committed SVG differs from a fresh render
#
# Requires PlantUML (tested with 1.2026.7), Java and Graphviz. Rendering is
# offline: the C4 macros come from the library bundled with PlantUML.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
src="$root/src/engineering/diagrams"
expected="1.2026.7"

actual="$(plantuml -version | sed -n 's/^PlantUML version \([0-9.]*\).*/\1/p' | head -1)"
if [ "$actual" != "$expected" ]; then
  echo "warning: PlantUML $actual, diagrams were rendered with $expected;" \
       "output may differ" >&2
fi

shopt -s nullglob
files=("$src"/*.puml)
if [ ${#files[@]} -eq 0 ]; then
  echo "no diagrams"; exit 0
fi

if [ "${1:-}" = "--check" ]; then
  tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
  mkdir -p "$tmp/engineering-tools" "$tmp/src/engineering/diagrams"
  cp "$root/engineering-tools/style.puml" "$tmp/engineering-tools/"
  cp "${files[@]}" "$tmp/src/engineering/diagrams/"
  (cd "$tmp/src/engineering/diagrams" && plantuml -tsvg -nometadata -failfast2 ./*.puml)
  status=0
  for f in "${files[@]}"; do
    name="$(basename "${f%.puml}").svg"
    if ! cmp -s "$tmp/src/engineering/diagrams/$name" "$src/$name"; then
      echo "stale or missing: diagrams/$name" >&2; status=1
    fi
  done
  exit $status
fi

(cd "$src" && plantuml -tsvg -nometadata -failfast2 ./*.puml)
echo "rendered ${#files[@]} diagrams"
