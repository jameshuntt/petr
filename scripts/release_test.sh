#!/bin/sh
# Tests scripts/release.sh with simulated events. Nothing is published and nothing is asked of
# crates.io: cargo and curl are replaced. The cargo here passes `metadata` on to the real one,
# writes down the arguments of `publish`, and refuses everything else.
#
#   sh scripts/release_test.sh
#
# RELEASE_DRIVER=FILE runs another decision logic over the same cases, to compare.
set -u
here=$(cd "$(dirname "$0")" && pwd)
driver=${RELEASE_DRIVER:-}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM

REAL_CARGO=$(command -v cargo) || { echo "no cargo"; exit 1; }
export REAL_CARGO
mkdir -p "$work/bin" "$work/cargo-home"
cat > "$work/bin/cargo" <<'EOF'
#!/bin/sh
case "$1" in
  metadata) exec "$REAL_CARGO" "$@" ;;
  publish) ;;
  *) echo "mock cargo: refused: $*" >&2; exit 99 ;;
esac
echo "$*" >> "$MOCK/calls"
crate=$3
[ ! -e "$MOCK/fail/$crate" ] || { echo "mock cargo: $crate fails" >&2; exit 101; }
version=$("$REAL_CARGO" metadata --no-deps --format-version 1 \
  | jq -r --arg n "$crate" '.packages[] | select(.name == $n) | .version')
mkdir -p "$MOCK/registry/$crate/$version"
[ ! -e "$MOCK/lost-answer/$crate" ] || { echo "mock cargo: $crate arrived, but the answer was lost" >&2; exit 101; }
EOF
cat > "$work/bin/curl" <<'EOF'
#!/bin/sh
for url; do :; done
[ ! -e "$MOCK/down" ] || { printf 503; exit 0; }
if [ -d "$MOCK/registry/${url#https://crates.io/api/v1/crates/}" ]; then printf 200; else printf 404; fi
EOF
chmod +x "$work/bin/cargo" "$work/bin/curl"
PATH="$work/bin:$PATH"
# No credential of the machine is in reach, whatever happens.
CARGO_HOME="$work/cargo-home"
MOCK="$work/mock"
export PATH CARGO_HOME MOCK
unset CARGO_REGISTRY_TOKEN CARGO_REGISTRIES_CRATES_IO_TOKEN GITHUB_OUTPUT 2> /dev/null || true
[ "$(command -v cargo)" = "$work/bin/cargo" ] || { echo "the mock cargo is not in front"; exit 1; }
[ "$(command -v curl)" = "$work/bin/curl" ] || { echo "the mock curl is not in front"; exit 1; }

crate() { # name, further manifest lines
  mkdir -p "$repo/crates/$1/src"
  : > "$repo/crates/$1/src/lib.rs"
  printf '[package]\nname = "%s"\nversion = "0.2.1"\nedition = "2021"\n%s\n' "$1" "$2" > "$repo/crates/$1/Cargo.toml"
}
dep() { printf '%s = { path = "../%s", version = "0.2" }' "$1" "$1"; }

# A small workspace in the shape of PETR, ready to be released as 0.2.1. Each case spoils one thing.
fresh() {
  rm -rf "$work/repo" "$MOCK"
  repo="$work/repo"
  mkdir -p "$repo/scripts" "$MOCK/fail" "$MOCK/lost-answer"
  cp "$here/release.sh" "$repo/scripts/release.sh"
  printf '[workspace]\nresolver = "2"\nmembers = ["crates/*"]\n' > "$repo/Cargo.toml"
  crate petr-core ""
  crate petr-dispatch "[dependencies]
$(dep petr-core)"
  crate petr-resource "[dependencies]
$(dep petr-core)
[dev-dependencies]
petr-examples = { path = \"../petr-examples\" }"
  crate petr-execution "[dependencies]
$(dep petr-resource)"
  crate petr "[dependencies]
$(dep petr-core)
$(dep petr-execution)"
  crate petr-examples "publish = false"
  list "publish petr-core" "publish petr-dispatch" "publish petr-resource" "held petr-execution" "held petr"
  changelog "## 0.2.1 (2026-12-22)"
  for c in petr-core petr-dispatch petr-resource petr-execution petr; do mkdir -p "$MOCK/registry/$c/0.2.0"; done
  event=push
  ref=refs/tags/v0.2.1
  needs='{"test":{"result":"success"},"miri":{"result":"success"}}'
}
list() { printf '%s\n' "$@" > "$repo/scripts/release.list"; }
changelog() { printf '# Changelog\n\n%s\n\n- a change\n\n## 0.2.0 (2026-10-16)\n\n- older\n' "$1" > "$repo/CHANGELOG.md"; }
set_version() { # crate, version
  sed "s/^version = .*/version = \"$2\"/" "$repo/crates/$1/Cargo.toml" > "$work/manifest"
  cp "$work/manifest" "$repo/crates/$1/Cargo.toml"
}

# The steps of the publish job: check, then the token and publish if the check says so.
steps() {
  out="$work/output"
  : > "$out"
  GITHUB_OUTPUT="$out" sh scripts/release.sh check || return 1
  grep -qx 'publish=yes' "$out" || return 0
  CARGO_REGISTRY_TOKEN=mock sh scripts/release.sh publish
}

run() { # runs the job; sets result (ok or stopped) and calls (the crates given to cargo publish)
  : > "$MOCK/calls"
  if (
    cd "$repo" || exit 1
    export GITHUB_EVENT_NAME="$event" GITHUB_REF="$ref" GITHUB_REF_NAME="${ref#refs/*/}" NEEDS_JSON="$needs"
    export GITHUB_REPOSITORY=example/petr
    if [ -n "$driver" ]; then bash "$driver"; else steps; fi
  ) > "$work/log" 2>&1; then result=ok; else result=stopped; fi
  calls=$(awk '{ printf "%s%s", sep, $3; sep = " " }' "$MOCK/calls")
  # The arguments, not only the names.
  odd=$(grep -Evx 'publish -p [a-z-]+ --locked' "$MOCK/calls" || true)
  [ -z "$odd" ] || calls="unexpected arguments: $odd"
}

passed=0
failed=0
expect() { # description, ok|stopped, crates in order
  run
  if [ "$result" = "$2" ] && [ "$calls" = "$3" ]; then
    verdict=pass; passed=$((passed + 1))
  else
    verdict=FAIL; failed=$((failed + 1))
  fi
  printf '%s | %s | %s, published: %s | expected %s, published: %s\n' \
    "$verdict" "$1" "$result" "${calls:-nothing}" "$2" "${3:-nothing}"
  sed -n 's/^release: /       /p' "$work/log"
}

all="petr-core petr-dispatch petr-resource"

fresh; expect "tag, matching versions, dated heading" ok "$all"

# events
fresh; ref=refs/heads/main; expect "push to main" stopped ""
fresh; ref=refs/heads/v0.2.1; expect "push to a branch named v0.2.1" stopped ""
fresh; event=pull_request; ref=refs/pull/7/merge; expect "pull request" stopped ""
fresh; event=schedule; ref=refs/heads/main; expect "weekly schedule" stopped ""
fresh; event=workflow_dispatch; expect "started by hand on the tag" stopped ""

# changelog
fresh; changelog "## 0.2.1 (unreleased)"; expect "tag, heading (unreleased)" stopped ""
fresh; changelog "## 0.2.2 (2026-12-22)"; expect "tag, no heading for the version" stopped ""
fresh; changelog "## 0.2.1"; expect "tag, heading without a date" stopped ""
fresh; changelog "## 0.2.1 (YYYY-MM-DD)"; expect "tag, heading with a placeholder" stopped ""
fresh; changelog "## 0.2.1 (2026-13-45)"; expect "tag, heading with an impossible date" stopped ""
fresh; changelog "## 0.2.1 (2026-12-22) (unreleased)"; expect "tag, heading dated and (unreleased)" stopped ""
fresh; changelog "## 0.2.1 (2026-12-22)

## 0.2.1 (unreleased)"; expect "tag, two headings for the version" stopped ""
fresh; changelog "## 0.2.10 (2026-12-22)"; expect "tag, heading of a longer version number" stopped ""

# tag and versions
fresh; ref=refs/tags/v0.2.2; expect "tag is not the manifests' version" stopped ""
fresh; set_version petr-resource 0.2.2; expect "one selected manifest has another version" stopped ""
fresh; ref=refs/tags/v0.2; expect "tag v0.2" stopped ""
fresh; ref=refs/tags/v0.2.1-test; expect "tag v0.2.1-test" stopped ""

# required checks
for r in failure cancelled skipped; do
  fresh; needs="{\"test\":{\"result\":\"success\"},\"miri\":{\"result\":\"$r\"}}"
  expect "a required check: $r" stopped ""
done
fresh; needs='{}'; expect "no required check reported" stopped ""

# selection
fresh; list "publish petr-core" "publish petr-dispatch" "publish petr-resource" "publish petr-execution" "held petr-execution" "held petr"
expect "a held crate is also in the publish list" stopped ""
fresh; list "publish petr-core" "publish petr-dispatch" "publish petr-resource" "held petr-execution" "publish petr"
expect "a selected crate needs a held one" stopped ""
fresh; list "publish petr-core" "publish petr-dispatch" "publish petr-resource" "publish petr-execution" "held petr"
expect "a held crate explicitly released" ok "$all petr-execution"
fresh; list "publish petr-dispatch" "publish petr-core" "publish petr-resource" "held petr-execution" "held petr"
expect "wrong dependency order" stopped ""
fresh; list "publish petr-core" "publish petr-resource" "held petr-execution" "held petr"
expect "a crate is missing from the list" stopped ""
fresh; list "publish petr-core" "publish petr-dispatch" "publish petr-resource" "held petr-execution" "held petr" "publish petr-examples"
expect "a crate with publish = false is in the list" stopped ""
fresh; set_version petr-core 0.2.0; set_version petr-dispatch 0.2.0
list "unchanged petr-core" "unchanged petr-dispatch" "publish petr-resource" "held petr-execution" "held petr"
expect "one crate released, the others unchanged" ok "petr-resource"
fresh; list "unchanged petr-core" "unchanged petr-dispatch" "publish petr-resource" "held petr-execution" "held petr"
expect "an unchanged crate is not on crates.io" stopped ""

# crates.io, partial publication, resume
fresh; : > "$MOCK/fail/petr-dispatch"; expect "the second of three fails" stopped "petr-core petr-dispatch"
rm "$MOCK/fail/petr-dispatch"; expect "  the same job again" ok "petr-dispatch petr-resource"
expect "  and once more" ok ""
fresh; : > "$MOCK/lost-answer/petr-dispatch"; expect "the second arrives, but cargo reports an error" stopped "petr-core petr-dispatch"
expect "  the same job again" ok "petr-resource"
fresh; : > "$MOCK/down"; expect "crates.io does not answer" stopped ""
fresh; rm -r "$MOCK/registry/petr-dispatch"; expect "a new crate name: stops there" stopped "petr-core"
mkdir -p "$MOCK/registry/petr-dispatch/0.2.1"; expect "  after an owner published it by hand" ok "petr-resource"

if [ -z "$driver" ]; then
  # Without a token from trusted publishing, publish refuses.
  fresh
  steps() { sh scripts/release.sh publish; }
  expect "publish without a token" stopped ""

  # The workflow itself, as text: publish needs every other job except latest-deps.
  workflow="$here/../.github/workflows/ci.yml"
  jobs=$(awk '/^jobs:/ { on = 1; next } on && /^  [a-z][a-z-]*:$/ { sub(":", "", $1); print $1 }' "$workflow" \
    | grep -vx -e publish -e latest-deps | sort | tr '\n' ' ')
  needed=$(awk '/^  publish:$/ { on = 1 } on && /^    needs:/ { gsub(/.*\[|\].*|,/, ""); print; exit }' "$workflow" \
    | tr ' ' '\n' | sort | tr '\n' ' ')
  if [ -n "$jobs" ] && [ "$jobs" = "$needed" ]; then
    passed=$((passed + 1)); echo "pass | the publish job needs every check: $needed"
  else
    failed=$((failed + 1)); echo "FAIL | jobs: $jobs| the publish job needs: $needed"
  fi
fi

echo "$passed passed, $failed failed"
[ "$failed" = 0 ]
