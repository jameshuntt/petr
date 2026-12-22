#!/bin/sh
# Decides whether this run may publish, and publishes. Called by .github/workflows/ci.yml.
#
#   scripts/release.sh lint      the selection in release.list fits the manifests (every push)
#   scripts/release.sh check     all conditions for a publication; prints the plan, publishes nothing
#   scripts/release.sh publish   the same conditions again, then cargo publish in the listed order
#
# Conditions, all of them:
#   - a push of a tag vX.Y.Z; no branch, no pull request, no schedule
#   - every job that the publish job needs has succeeded (NEEDS_JSON)
#   - every crate marked publish in release.list has exactly the version X.Y.Z
#   - CHANGELOG.md has one heading for X.Y.Z, and it is "## X.Y.Z (YYYY-MM-DD)"
#   - the list is in dependency order, and nothing in it needs a held crate
#
# A version that is on crates.io already is skipped, so a run that stopped half way is resumed by
# running the failed job again. Any other irregularity stops the run.
#
# Needs jq and curl. scripts/release_test.sh tests this file with a cargo that publishes nothing.
set -eu
cd "$(dirname "$0")/.."

die() {
  echo "release: $*" >&2
  exit 1
}

mode=${1:-}
case "$mode" in
  lint | check | publish) ;;
  *) die "usage: scripts/release.sh lint|check|publish" ;;
esac

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' HUP INT TERM

# ---- the selection -------------------------------------------------------------------------------

cargo metadata --no-deps --format-version 1 > "$tmp/metadata" || die "cargo metadata failed"
sed -e 's/#.*//' scripts/release.list | awk 'NF' > "$tmp/list"

names() { awk -v word="$1" '$1 == word { print $2 }' "$tmp/list"; }
word_of() { awk -v name="$1" '$2 == name { print $1 }' "$tmp/list"; }
version_of() {
  jq -r --arg n "$1" '.packages[] | select(.name == $n) | .version' "$tmp/metadata"
}

awk 'NF != 2 || ($1 != "publish" && $1 != "unchanged" && $1 != "held") { print; bad = 1 } END { exit bad }' \
  "$tmp/list" || die "release.list: a line is not 'publish|unchanged|held NAME'"
twice=$(awk '{ print $2 }' "$tmp/list" | sort | uniq -d)
[ -z "$twice" ] || die "release.list names a crate twice: $twice"

# publish = false is an empty list of registries in the metadata
jq -r '.packages[] | select(.publish != []) | .name' "$tmp/metadata" | sort > "$tmp/publishable"
awk '{ print $2 }' "$tmp/list" | sort > "$tmp/listed"
missing=$(comm -23 "$tmp/publishable" "$tmp/listed")
[ -z "$missing" ] || die "not in release.list:" $missing
extra=$(comm -13 "$tmp/publishable" "$tmp/listed")
[ -z "$extra" ] || die "in release.list, but no publishable crate of this workspace:" $extra

selected=$(names publish)
[ -n "$selected" ] || die "release.list selects no crate"

version=""
earlier=" "
for c in $selected; do
  v=$(version_of "$c")
  [ -n "$version" ] || version=$v
  [ "$v" = "$version" ] || die "the selected crates differ in version: $c is $v, not $version"
  # Every dependency inside this repository that the published manifest keeps. A dev-dependency
  # without a version is dropped by cargo and does not count.
  jq -r --arg n "$c" '.packages[] | select(.name == $n) | .dependencies[]
    | select(.path != null) | select(.kind != "dev" or .req != "*") | .name' "$tmp/metadata" > "$tmp/deps"
  for d in $(cat "$tmp/deps"); do
    case "$(word_of "$d")" in
      publish)
        case "$earlier" in
          *" $d "*) ;;
          *) die "wrong order in release.list: $c needs $d, which has to come before it" ;;
        esac
        ;;
      unchanged) ;;
      held) die "$c needs $d, which is held" ;;
      *) die "$c needs $d, which is not published" ;;
    esac
  done
  earlier="$earlier$c "
done

if [ "$mode" = lint ]; then
  echo "release.list fits the manifests: $version:" $selected
  exit 0
fi

# ---- the event, the tag, the checks, the changelog -----------------------------------------------

[ "${GITHUB_EVENT_NAME:-}" = push ] || die "event '${GITHUB_EVENT_NAME:-}' does not publish; only a tag push does"
printf '%s\n' "${GITHUB_REF:-}" \
  | grep -Eqx 'refs/tags/v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)' \
  || die "'${GITHUB_REF:-}' is not a tag vX.Y.Z"
tag=${GITHUB_REF#refs/tags/}

printf '%s' "${NEEDS_JSON:-}" \
  | jq -e -s 'length == 1 and (.[0] | type == "object" and length > 0 and all(.[]; .result == "success"))' \
    > /dev/null 2>&1 || die "not every required check succeeded"

[ "$tag" = "v$version" ] || die "tag $tag, but the selected crates have version $version"

# Every heading for this version, whatever follows it. Exactly one, and dated.
tr -d '\r' < CHANGELOG.md | awk -v v="$version" '$1 == "##" && $2 == v' > "$tmp/headings"
count=$(awk 'END { print NR }' "$tmp/headings")
[ "$count" = 1 ] || die "CHANGELOG.md has $count headings '## $version ...'; it needs one"
grep -Eq '^## [0-9.]+ \([0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])\)[[:space:]]*$' "$tmp/headings" \
  || die "CHANGELOG.md says '$(cat "$tmp/headings")'; a release needs '## $version (YYYY-MM-DD)'"

# ---- what crates.io has --------------------------------------------------------------------------

# 200: it is there. 404: it is not. Everything else is no answer, and stops the run.
on_crates_io() {
  status=$(curl -s --retry 3 -o /dev/null -w '%{http_code}' \
    -A "github.com/${GITHUB_REPOSITORY:-unknown} CI" "https://crates.io/api/v1/crates/$1") || true
  case "$status" in
    200) return 0 ;;
    404) return 1 ;;
    *) die "crates.io gave no usable answer for $1 (status '$status')" ;;
  esac
}

for c in $(names unchanged); do
  v=$(version_of "$c")
  on_crates_io "$c/$v" || die "$c is marked unchanged, but $v is not on crates.io"
done

plan=""
for c in $selected; do
  if on_crates_io "$c/$version"; then
    echo "$c $version is on crates.io already; skipped"
  else
    echo "$c $version will be published"
    plan="$plan $c"
  fi
done
held=$(names held)
[ -z "$held" ] || echo "held, not published:" $held

if [ "$mode" = check ]; then
  if [ -n "$plan" ]; then answer=yes; else answer=no; fi
  echo "publish=$answer"
  [ -z "${GITHUB_OUTPUT:-}" ] || echo "publish=$answer" >> "$GITHUB_OUTPUT"
  exit 0
fi

# ---- publish -------------------------------------------------------------------------------------

[ -n "$plan" ] || exit 0
[ -n "${CARGO_REGISTRY_TOKEN:-}" ] || die "no token from trusted publishing"
for c in $plan; do
  # Trusted publishing can only be set up for a crate that exists. An owner publishes the first
  # version of a new name by hand; after that, run the failed job again and it goes on from here.
  on_crates_io "$c" || die "$c is a new name on crates.io; an owner has to publish its first version"
  cargo publish -p "$c" --locked \
    || die "publishing $c failed; nothing after it was tried. Running the job again resumes here"
done
