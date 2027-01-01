#!/usr/bin/env bash
# Closes issues that are done, with gh (docs/ci.md, "Issues that close themselves").
#   close-issues.sh release <tag>    those labelled "next release", with the release they are in;
#                                    then lists open ones that the release's commits name
#   close-issues.sh waiting [days]   those labelled "needs info" with nothing new for 30 days
# Needs GH_TOKEN and GH_REPO (owner/name). Nothing else is ever closed.
set -euo pipefail
: "${GH_REPO:?owner/name}"
numbers() { gh issue list --state open --limit 500 --json number --jq '.[].number' "$@"; }
say() { printf '%s\n' "$*" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"; }

case "${1:-}" in
release)
  tag=${2:?the release tag}
  [[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { say "$tag is no full release: nothing is closed."; exit 0; }
  done_now=$(numbers --label "next release")
  for n in $done_now; do
    gh issue close "$n" --reason completed \
      --comment "Released in [$tag](https://github.com/$GH_REPO/releases/tag/$tag). Still wrong there? Comment here or open a new issue."
    gh issue edit "$n" --remove-label "next release"
    say "Closed #$n: released in $tag."
  done
  before=$(git describe --tags --abbrev=0 --match 'v[0-9]*' "$tag^" 2>/dev/null) || exit 0
  named=$(git log --format=%B "$before..$tag" | grep -oE '#[0-9]+' | tr -d '#' | sort -un || true)
  for n in $(numbers); do
    if grep -qx "$n" <<<"$named"; then say "Still open, and named by a commit of $tag: #$n. Done? Close it."; fi
  done
  ;;
waiting)
  days=${2:-30}
  [[ "$days" =~ ^[0-9]+$ ]] || { echo "days is a number" >&2; exit 2; }
  for n in $(numbers --label "needs info" --search "updated:<$(date -u -d "$days days ago" +%F)"); do
    gh issue close "$n" --reason "not planned" \
      --comment "Closed: a question here has had no answer for $days days. Comment with the answer and it can be opened again."
    say "Closed #$n: no answer for $days days."
  done
  ;;
*) sed -n '2,7s/^# \{0,1\}//p' "$0" >&2; exit 2 ;;
esac
