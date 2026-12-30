# Rebuilding the Berkeley DB db_dump utility

Zallet starts a separate program to read legacy wallets. The helper comes
from zewif-zcashd 0.1.0-rc.9, locked by both Cargo workspaces.

**Zallet source archive change, 2026-12-30.** For db-6.2.23-db_dump.tar we
omitted only db-6.2.23/src/crypto/mersenne/mt19937db.c from ZeWIF's
vendored source. Its notice refers to a missing license file. ZeWIF builds
with `--disable-cryptography`, which selects crypto_stub.o instead. All
retained files are unchanged. Use the supplied recipe for this configuration.

On Linux with a C compiler, make, tar and standard shell tools, run
these commands from this directory. Use an absolute, fresh build path.
No Cargo registry or source download is needed for the helper.

    sha256sum -c SHA256SUMS
    work=$(mktemp -d)
    sh rebuild.sh "$work/build"
    "$work/build/db-6.2.23/build_unix/db_dump" -V

rebuild.sh uses the configure options in build.rs. It uses the local
compiler by default. For a static build set CC to the absolute path of a
compiler wrapper that adds -static. A different toolchain can produce
different bytes. Keep custom builds separate from installed programs.

## Verifying the source archive

ZeWIF's build.rs still checks its original db-6.2.23-stripped.tar.gz.
README.md and make-stripped-tarball.sh describe how to reproduce that
input. The release build uses it unchanged. After the build, distribute.sh
checks the selected library and the original archive, removes the unused
member, then verifies the result against inputs.sha256 before installation.
The wrapper selected by config.site only changes compiler and link options.

To compare all retained files independently, set `original` to the path
of ZeWIF's verified db-6.2.23-stripped.tar.gz and run with GNU tar and diff.
Use separate clean directories so that build products do not affect the check.

    work=$(mktemp -d)
    mkdir "$work/expected" "$work/actual"
    tar --exclude=db-6.2.23/src/crypto/mersenne/mt19937db.c -xzf "$original" -C "$work/expected"
    tar -xf db-6.2.23-db_dump.tar -C "$work/actual"
    diff -r "$work/expected" "$work/actual"

## Release builds

In the matching Zallet source checkout, Dockerfile.stagex defines the
amd64 compiler wrapper and flake.nix defines the Nix wrapper used on
arm64. See build-and-push-docker-hub.yaml, build-arm64-nix.yml and
binaries-and-deb-release.yml for installation and packaging. In particular,
install.sh checks the build selected by ZeWIF before installing the helper.
The Nix build can strip the binary during fixup.

These recipes are flat copies for inspection. The workflow files live in
.github/workflows. Restore dockerignore as .dockerignore, zebra-Cargo.lock
as backends/zebra/Cargo.lock and zallet-Cargo.toml as zallet/Cargo.toml.
The scripts, config.site, inputs.sha256, notice-lines, UC-1999 and this
file live under tools/db-dump in Zallet. RUNTIME is the selected copy of
RUNTIME-stagex or RUNTIME-nix. The ZeWIF crate contains build.rs and
LICENSE.md at its root and the original archive, repacking script and README.md
under vendor/.

## Notices

LICENSE contains Berkeley DB terms including the GNU Affero General
Public License version 3. NOTICES includes individual source and build
script notices, including source-only material. UC-1999 is the University
of California addendum reproduced in FreeBSD's COPYRIGHT. See the
original source files for the complete context. LICENSE.md covers ZeWIF.
LICENSE-MIT and LICENSE-APACHE accompany Zallet's build files.

RUNTIME collects notices for static runtime inputs. Sources for these
texts are musl COPYRIGHT and the qsort.c header (v1.2.5 for Nix, v1.2.6
reference for StageX), compiler-rt LICENSE.TXT and CREDITS.TXT
(llvmorg-22.1.0), or GCC COPYING3 and COPYING.RUNTIME (releases/gcc-15.2.0).
Check the link inputs again whenever changing either builder.
