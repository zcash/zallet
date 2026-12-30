#!/bin/sh
# Install flat files so the artifact handoff cannot drop dotfiles or follow
# Nix store symlinks. No network access or second Berkeley DB build.
set -eu
export LC_ALL=C
umask 022
prefix=$1
out=$2
root=$3
builder=$4
tools="$root/tools/db-dump"
docs="$prefix/share/doc/zallet/db_dump"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# ZeWIF disables Berkeley DB cryptography. Check the actual build, including
# a restored OUT_DIR, before omitting any source from the distribution.
build="$out/db-6.2.23/build_unix"
cmp "$out/db_dump" "$build/db_dump"
if [ "$(grep -w HAVE_CRYPTO "$build/db_config.h")" != '/* #undef HAVE_CRYPTO */' ]; then
    echo "Expected a Berkeley DB build without cryptography" >&2
    exit 1
fi
archiver='ar'
command -v ar >/dev/null 2>&1 || archiver=llvm-ar
"$archiver" t "$build/libdb-6.2.a" > "$work/members"
if ! awk '$0 == "crypto_stub.o" { stub++ } /(^|\/)mt19937db\.o$/ { mt++ }
          END { exit (stub != 1 || mt != 0) }' "$work/members"; then
    echo "Unexpected Berkeley DB crypto objects" >&2
    exit 1
fi

# Check ZeWIF's pristine input separately from the archive we deliver.
src="$out/zallet-db-dump-src"
original='db-6.2.23-stripped.tar.gz'
archive='db-6.2.23-db_dump.tar'
install -m 0644 "$src/$original" "$work/$original"
echo "1a68ef6361f045adc66c9b69d4b28faa50f0ead0e2f6e64a95322610f094ef1b  $original" > "$work/original.sha256"
(cd "$work" && sha256sum -c original.sha256)
gzip -dc "$work/$original" > "$work/full.tar"

# BusyBox tar lacks GNU tar --delete. In this pinned tar the member occupies
# one header followed by 5,746 bytes rounded up to 12 blocks. Copy the other
# blocks verbatim, including all metadata. The enclosing packages compress them.
member='db-6.2.23/src/crypto/mersenne/mt19937db.c'
header=8837
next=8850
dd if="$work/full.tar" bs=512 skip="$header" count=1 > "$work/header"
tr '\000' '\n' < "$work/header" > "$work/fields"
IFS= read -r name < "$work/fields"
if [ "$name" != "$member" ]; then
    echo "Expected $member at tar block $header" >&2
    exit 1
fi
dd if="$work/full.tar" bs=512 count="$header" > "$work/$archive"
dd if="$work/full.tar" bs=512 skip="$next" >> "$work/$archive"
awk -v file="$archive" '$2 == file { print; n++ } END { if (n != 1) exit 1 }' \
    "$tools/inputs.sha256" > "$work/source.sha256"
(cd "$work" && sha256sum -c source.sha256)
tar -xf "$work/$archive" -C "$work"
test ! -e "$work/$member"

install -d "$prefix/share/doc/zallet"
mkdir "$docs"
install -m 0644 "$work/$archive" "$docs/$archive"
for file in make-stripped-tarball.sh README.md build.rs LICENSE.md; do
    install -m 0644 "$src/$file" "$docs/$file"
done
db="$work/db-6.2.23"
install -m 0644 "$db/LICENSE" "$docs/LICENSE"
while read -r path start end; do
    printf '%s\n' "--- $path ($start-$end) ---"
    awk -v a="$start" -v b="$end" 'NR >= a && NR <= b { print } NR == b { exit }' "$db/$path"
    printf '\n'
done < "$tools/notice-lines" > "$docs/NOTICES"
cat "$tools/UC-1999" >> "$docs/NOTICES"
(cd "$docs" && sha256sum -c "$tools/inputs.sha256")

# The release toolchains link different startup and support libraries.
case "$builder" in
    stagex|nix) install -m 0644 "$tools/RUNTIME-$builder" "$docs/RUNTIME" ;;
    *) echo "Unknown db_dump builder" >&2; exit 1 ;;
esac
for file in BUILDING.md config.site install.sh distribute.sh rebuild.sh \
            debian.sh notice-lines UC-1999 inputs.sha256; do
    install -m 0644 "$tools/$file" "$docs/$file"
done
for file in LICENSE-MIT LICENSE-APACHE Cargo.lock Dockerfile.stagex flake.nix flake.lock \
            rust-toolchain.toml .github/workflows/binaries-and-deb-release.yml \
            .github/workflows/build-arm64-nix.yml .github/workflows/build-and-push-docker-hub.yaml; do
    install -m 0644 "$root/$file" "$docs/${file##*/}"
done
install -m 0644 "$root/.dockerignore" "$docs/dockerignore"
install -m 0644 "$root/backends/zebra/Cargo.lock" "$docs/zebra-Cargo.lock"
install -m 0644 "$root/zallet/Cargo.toml" "$docs/zallet-Cargo.toml"
(cd "$docs" && sha256sum ./* > "$work/SHA256SUMS")
install -m 0644 "$work/SHA256SUMS" "$docs/SHA256SUMS"
