#!/bin/sh
# Append to the Rust inventory before cargo-deb emits its single copyright file.
set -eu
export LC_ALL=C
cd "$1"
sha256sum -c SHA256SUMS >&2
printf '\n'
cat <<'END'
Files: usr/libexec/zallet/db_dump usr/share/doc/zallet/db_dump/*
Copyright: 1996, 2016 Oracle and/or its affiliates
 2025 Blockchain Commons LLC
 2024 The Electric Coin Company
 Additional authors and years are listed with their terms below.
License: AGPL-3.0 and other terms
END
for file in LICENSE NOTICES RUNTIME LICENSE.md LICENSE-MIT LICENSE-APACHE; do
    printf ' .\n --- %s ---\n' "$file"
    awk '{ sub(/\r$/, ""); if (/^[[:space:]]*$/) print " ."; else print " " $0 }' "$file"
done
