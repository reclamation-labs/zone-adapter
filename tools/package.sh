#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
#
# Builds what a zone needs, and packs it into dist/: both programs, the
# examples, the documents and every license. Nothing in there may tell on
# which computer, or by whom, it was built.
#
#   tools/package.sh x86_64-pc-windows-msvc
#   tools/package.sh x86_64-unknown-linux-gnu
set -euo pipefail

target=${1:?which target?}
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
name=zone-adapter-$version-$target

# The paths as the compiler writes them.
native() { if command -v cygpath >/dev/null; then cygpath -w "$1"; else echo "$1"; fi; }
here=$(native "$PWD")
cargo_home=$(native "${CARGO_HOME:-$HOME/.cargo}")
sysroot=$(native "$(rustc --print sysroot)")

flags=(
    "--remap-path-prefix=$here=zone-adapter"
    "--remap-path-prefix=$cargo_home=cargo"
    "--remap-path-prefix=$sysroot=rust"
    "-Cstrip=symbols"
)
case $target in
    *-msvc) flags+=("-Ctarget-feature=+crt-static" "-Clink-arg=/PDBALTPATH:%_PDB%") exe=.exe ;;
    *) exe= ;;
esac
CARGO_ENCODED_RUSTFLAGS=$(IFS=$'\x1f'; echo "${flags[*]}")
export CARGO_ENCODED_RUSTFLAGS

# Match Engine Server in the version that the tests play with.
server=$(cargo metadata --format-version 1 --locked |
    grep -o '"manifest_path":"[^"]*match-engine-server[^"]*Cargo.toml"' | head -n 1 |
    cut -d '"' -f 4 | sed 's/\\\\/\//g')
built=target/package
for manifest in Cargo.toml "$server"; do
    cargo build --release --locked --target "$target" --target-dir "$built" \
        --manifest-path "$manifest" --bins
done

rm -rf "dist/$name"
mkdir -p "dist/$name/licenses"
cp "$built/$target/release/zone-adapter$exe" "$built/$target/release/match-engine-server$exe" \
    README.md CHANGELOG.md CONTRIBUTING.md SECURITY.md BRAND.md LICENSE NOTICE "dist/$name/"
mkdir "dist/$name/docs" "dist/$name/examples"
cp docs/*.md "dist/$name/docs/"
cp examples/*.json "dist/$name/examples/"
for folder in examples/*/; do
    mkdir "dist/$name/$folder"
    cp "$folder"*.json "dist/$name/$folder"
done

# The licenses of everything that is in the programs.
for manifest in Cargo.toml "$server"; do
    cargo metadata --format-version 1 --locked --filter-platform "$target" \
        --manifest-path "$manifest" |
        grep -o '"manifest_path":"[^"]*Cargo.toml"' | cut -d '"' -f 4 | sed 's/\\\\/\//g'
done | sort -u > "$built/manifests"
for manifest in Cargo.toml "$server"; do
    cargo tree --locked --target "$target" -e normal --prefix none --format '{p}' \
        --manifest-path "$manifest"
done | sed 's/^\([^ ]*\) v\([^ ]*\).*/\1 \2/' | sort -u |
    while read -r crate number; do
        [ "$crate" = zone-adapter ] && continue
        # Crates of a registry have their version in the name of the folder,
        # and our own two are in folders of their repositories.
        folder=$(grep -E "/($crate-$number|$crate-[0-9a-f]{16}/[^/]*)/Cargo.toml$" \
            "$built/manifests" | head -n 1)
        folder=${folder%/Cargo.toml}
        mkdir "dist/$name/licenses/$crate-$number"
        find "$folder" -maxdepth 1 -type f \
            \( -iname 'license*' -o -iname 'copying*' -o -iname 'notice*' -o -iname 'unlicense*' \) \
            -exec cp {} "dist/$name/licenses/$crate-$number/" \;
        if [ -z "$(ls "dist/$name/licenses/$crate-$number")" ]; then
            echo "$crate $number has no license in its folder" >&2
            exit 1
        fi
    done
mkdir "dist/$name/licenses/rust"
cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "dist/$name/licenses/rust/"

# A link in the documents leads to a file in here, or to the internet.
for document in "dist/$name"/*.md "dist/$name"/docs/*.md; do
    { grep -oE '\]\([^)#]+' "$document" || true; } | cut -c 3- | while read -r link; do
        case $link in http*) continue ;; esac
        [ -e "$(dirname "$document")/$link" ] || { echo "$document: no $link" >&2; exit 1; }
    done
done

# No folder of a person, and not this one, in any file.
user=$(basename "$HOME")
if grep -rlaiE "[\\/](users|home)[\\/]|[\\/]$user[\\/]" "dist/$name" ||
    grep -rlaF -e "$here" -e "$cargo_home" -e "$sysroot" "dist/$name"; then
    echo "these files name a folder of this computer" >&2
    exit 1
fi

cd dist
case $target in
    *windows*)
        rm -f "$name.zip"
        pwsh -NoProfile -Command "Compress-Archive -Path '$name' -DestinationPath '$name.zip'"
        sha256sum "$name.zip"
        ;;
    *)
        tar --owner=0 --group=0 --numeric-owner -czf "$name.tar.gz" "$name"
        sha256sum "$name.tar.gz"
        ;;
esac
