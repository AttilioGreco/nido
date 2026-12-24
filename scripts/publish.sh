#!/usr/bin/env bash
set -euo pipefail

version=$(just version)
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
tag=v$version
asset=nido-$version-linux-x86_64.tar.gz
if git rev-parse --verify --quiet "refs/tags/$tag" >/dev/null; then
    echo "$tag esiste già" >&2
    exit 1
fi

cargo build --locked --release
test "$(target/release/nido --version)" = "nido $version"
tar -czf "$asset" -C target/release nido
sha256sum "$asset" > SHA256SUMS
hash=$(nix hash file "$asset")
sed -i -E "s|^  version = .*|  version = \"$version\";|; s|^    hash = .*|    hash = \"$hash\";|" package-bin.nix
# Verifica il pacchetto con lo stesso archivio prima di pubblicarlo.
nix store prefetch-file --name "$asset" "file://$PWD/$asset"
nix build .#nido-bin
test "$(result/bin/nido --version)" = "nido $version"

git config user.name 'github-actions[bot]'
git config user.email '41898282+github-actions[bot]@users.noreply.github.com'
git commit -m "chore: pin nido-bin $tag" -- package-bin.nix
git tag -a "$tag" -m "Nido $tag"
git push --atomic origin HEAD:main "refs/tags/$tag"
gh release create "$tag" "$asset" SHA256SUMS --verify-tag --title "Nido $version" --generate-notes
