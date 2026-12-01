#!/usr/bin/env bash
# Fixtures for scripts/check-release-assets.sh: the real v1.9.0 asset list passes; a stray,
# a lookalike and a missing installer fail.
set -u
cd "$(dirname "$0")/../.."
chk=scripts/check-release-assets.sh
good='latest.json
SHA256SUMS
StarOrg.Codex-1.9.0-1.x86_64.rpm
StarOrg.Codex-1.9.0-1.x86_64.rpm.sig
StarOrg.Codex_1.9.0_amd64.AppImage
StarOrg.Codex_1.9.0_amd64.AppImage.sig
StarOrg.Codex_1.9.0_amd64.deb
StarOrg.Codex_1.9.0_amd64.deb.sig
StarOrg.Codex_1.9.0_x64_en-US.msi
StarOrg.Codex_1.9.0_x64_en-US.msi.sig
StarOrg.Codex_1.9.0_x64-setup.exe
StarOrg.Codex_1.9.0_x64-setup.exe.sig
starorg-codex_1.9.0_x64_store-submission-unsigned.msix
starorg-codex-v1.9.0.intoto.jsonl
starorg-codex-v1.9.0-linux-x86_64.tar.gz
starorg-codex-v1.9.0-windows-x86_64.zip
THIRD_PARTY_NOTICES.md'
fail=0
expect() { # name want-status list
  printf '%s\n' "$3" | "$chk" v1.9.0 - >/dev/null 2>&1
  got=$?
  if [ "$got" != "$2" ]; then echo "FAIL: $1 (exit $got, want $2)"; fail=1; else echo "ok: $1"; fi
}
expect "real release" 0 "$good"
expect "unsigned release" 0 "$(printf '%s\n' "$good" | grep -v '\.sig$\|latest.json\|msix\|SHA256SUMS\|intoto')"
expect "stray exe" 1 "$good
evil-1.9.0.exe"
expect "replacement of another version" 1 "$good
StarOrg.Codex_1.8.0_amd64.deb"
expect "missing installer" 1 "$(printf '%s\n' "$good" | grep -v '_amd64.deb$')"
expect "missing notices" 1 "$(printf '%s\n' "$good" | grep -v THIRD_PARTY)"
exit "$fail"
