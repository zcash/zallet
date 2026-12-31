#!/bin/sh
# Run with sh from the installed db_dump documentation directory.
# The argument must be a fresh, writable path. Use the release recipes for
# the exact target toolchain. A local compiler suffices to test the dump.
set -eu
test "$#" = 1
mkdir "$1"
tar -xf db-6.2.23-db_dump.tar -C "$1"
cd "$1/db-6.2.23/build_unix"
CFLAGS="-Wno-error=incompatible-pointer-types -Wno-error=int-conversion" \
    ../dist/configure --disable-shared --enable-static --disable-heap \
    --disable-verify --disable-statistics --disable-replication \
    --disable-cryptography --disable-partition
make db_dump
./db_dump -V
