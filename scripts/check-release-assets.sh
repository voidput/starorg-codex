#!/usr/bin/env bash
# Check that a release holds exactly the assets the release workflow publishes.
#
#   scripts/check-release-assets.sh vX.Y.Z LIST   (LIST: one asset name per line, `-` = stdin)
#
# The names are built from the version, not matched by pattern, so a stray or planted file
# (`evil-1.9.0.exe`) fails. Required: the notices, both CLI archives and every installer of the
# app job. Optional: the `.sig` files and `latest.json` (only with updater signing), the Store
# `.msix` (only when that job ran), and the SHA256SUMS / provenance files from an earlier run of
# the checksums job. Exits 1 and names each missing or unexpected asset.
set -euo pipefail

[ $# -eq 2 ] || { echo "usage: $0 vX.Y.Z LIST" >&2; exit 2; }
tag="$1"
list="$2"
v="${tag#v}"

required=(
  THIRD_PARTY_NOTICES.md
  "starorg-codex-$tag-linux-x86_64.tar.gz"
  "starorg-codex-$tag-windows-x86_64.zip"
  "StarOrg.Codex_${v}_amd64.AppImage"
  "StarOrg.Codex_${v}_amd64.deb"
  "StarOrg.Codex-${v}-1.x86_64.rpm"
  "StarOrg.Codex_${v}_x64_en-US.msi"
  "StarOrg.Codex_${v}_x64-setup.exe"
)
optional=(
  latest.json
  SHA256SUMS
  "starorg-codex-$tag.intoto.jsonl"
  "starorg-codex_${v}_x64_store-submission-unsigned.msix"
  "StarOrg.Codex_${v}_amd64.AppImage.sig"
  "StarOrg.Codex_${v}_amd64.deb.sig"
  "StarOrg.Codex-${v}-1.x86_64.rpm.sig"
  "StarOrg.Codex_${v}_x64_en-US.msi.sig"
  "StarOrg.Codex_${v}_x64-setup.exe.sig"
)

if [ "$list" = "-" ]; then actual="$(cat)"; else actual="$(cat -- "$list")"; fi
actual="$(printf '%s\n' "$actual" | sed '/^$/d' | LC_ALL=C sort)"

bad=0
for need in "${required[@]}"; do
  printf '%s\n' "$actual" | grep -qxF -- "$need" || { echo "::error::missing release asset: $need"; bad=1; }
done
allowed="$(printf '%s\n' "${required[@]}" "${optional[@]}")"
while IFS= read -r a; do
  [ -n "$a" ] || continue
  printf '%s\n' "$allowed" | grep -qxF -- "$a" || { echo "::error::unexpected release asset: $a"; bad=1; }
done <<<"$actual"
exit "$bad"
