#!/usr/bin/env bash
# scripts/close-issues.sh with a stand-in for gh and a repo of its own: what is closed, and what is not.
set -u
root=$(cd "$(dirname "$0")/../.." && pwd)
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
mkdir "$t/bin" "$t/repo"
cat > "$t/bin/gh" <<'G'
#!/usr/bin/env bash
echo "$*" >> "$LOG"
[ "$1 $2" = "issue list" ] || exit 0
case "$*" in
*"next release"*) printf '%s\n' $RELEASED ;;
*"needs info"*) printf '%s\n' $WAITING ;;
*) printf '%s\n' 7 8 77 ;;
esac
G
chmod +x "$t/bin/gh"
cd "$t/repo" || exit 1
g() { git -c user.name=t -c user.email=t@example.org -c commit.gpgsign=false -c tag.gpgsign=false "$@"; }
g init -q .; g commit -q --allow-empty -m "feat: old, #8"; g tag v1.0.0
g commit -q --allow-empty -m "feat: new" -m "Refs #7"; g tag v1.1.0; g tag v1.1.0-rc.1
fail=0
run() { # RELEASED WAITING args...
  : > "$t/log"
  RELEASED=$1 WAITING=$2 LOG=$t/log GH_REPO=example/example GITHUB_STEP_SUMMARY=/dev/null \
    PATH="$t/bin:$PATH" bash "$root/scripts/close-issues.sh" "${@:3}" > "$t/out" 2>&1
}
check() { if eval "$2"; then echo "ok: $1"; else echo "FAIL: $1"; cat "$t/out" "$t/log"; fail=1; fi; }
closed() { grep -oE '^issue close [0-9]+' "$t/log" | grep -oE '[0-9]+' | xargs; }

run "3 4" "9" release v1.1.0
check "the labelled ones close" '[ "$(closed)" = "3 4" ]'
check "with the release" 'grep -q "releases/tag/v1.1.0" "$t/log"'
check "one a commit names is listed, not closed" 'grep -q "Still open.*#7\." "$t/out" && ! grep -qE "#(8|77)\." "$t/out"'
run "3" "" release v1.1.0-rc.1
check "a prerelease closes nothing" '[ -z "$(closed)" ]'
run "" "" release v1.1.0
check "none is fine" '[ $? = 0 ] && [ -z "$(closed)" ]'
run "3" "9" waiting 30
check "only the unanswered close" '[ "$(closed)" = "9" ]'
check "only with nothing new since" 'grep -qF "updated:<$(date -u -d "30 days ago" +%F)" "$t/log"'
run "" "" waiting "1 day"; code=$?
check "days is a number" '[ $code = 2 ]'
exit $fail
