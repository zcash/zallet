#!/bin/sh
# Install the helper ZeWIF exposed to the backend. Its build script reports
# failures as warnings and falls back to a system db_dump, which scratch lacks.
set -eu

fail() {
    echo "db_dump: $*" >&2
    exit 1
}

prefix=$1
compiler=$2
root=$3
builder=$4
shift 4
[ "$#" -eq 1 ] && [ -d "$1" ] || fail "expected one ZeWIF build output"
dump="$1/db_dump"
[ "$(cat "$1/zallet-db-dump-cc")" = "$compiler" ] || fail "wrong compiler for $dump"
[ "$(grep '^cargo:rustc-env=DB_DUMP_PATH=' "$1/../output")" = "cargo:rustc-env=DB_DUMP_PATH=$dump" ] ||
    fail "ZeWIF did not select $dump"
[ -f "$dump" ] && [ ! -L "$dump" ] && [ -x "$dump" ] || fail "missing executable $dump"
version=$("$dump" -V) || fail "could not execute $dump"
case "$version" in
    'Berkeley DB 6.2.23: '*) ;;
    *) fail "unexpected version: $version" ;;
esac

install -d "$prefix/libexec/zallet"
install -m 0755 "$dump" "$prefix/libexec/zallet/db_dump"
sh "$root/tools/db-dump/distribute.sh" "$prefix" "$1" "$root" "$builder"
