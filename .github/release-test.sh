#!/usr/bin/env bash
# Runs release.sh with a 'gh' that only records what it is asked. Needs jq.
set -uo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
failures=0

mkdir "$work/bin"
cat > "$work/bin/gh" <<'EOF'
#!/usr/bin/env bash
if [ "$1" = api ]; then
  test -f "$FAKE/releases.json" || { echo "gh: HTTP 502" >&2; exit 1; }
  while [ "$1" != --jq ]; do shift; done
  exec jq -r "$2" "$FAKE/releases.json"
fi
printf '%s\n' "$@" >> "$FAKE/written"
test ! -f "$FAKE/refuse"
EOF
chmod +x "$work/bin/gh"

# release <tag> <releases as JSON, or 'outage'> [target whose build is missing]
# With refuse=1, GitHub refuses the new release.
release() {
  local target
  rm -rf "$work/run"
  mkdir -p "$work/run/dist"
  cd "$work/run" || exit 1
  echo notice > NOTICE
  printf '## [Unreleased]\n\nnot yet\n\n## [%s] - 2026-01-01\n\nthe notes\n\n## [0.0.1] - 2025-01-01\n\nold\n' "${1#v}" > CHANGELOG.md
  for target in $targets; do
    [ "$target" = "${3-}" ] || echo "$target" > "dist/check-${1#v}-$target"
  done
  [ "$2" = outage ] || echo "$2" > releases.json
  [ -z "${refuse-}" ] || touch refuse
  FAKE=$work/run PATH=$work/bin:$PATH GITHUB_REPOSITORY=o/r GITHUB_REF_NAME=$1 "$repo/.github/release.sh" dist > output 2>&1
  code=$?
}

expect() {
  if [ "$2" = "$3" ]; then
    echo "ok   $1"
  else
    printf 'FAIL %s\n  expected: %s\n  got:      %s\n' "$1" "$2" "$3"
    cat output
    failures=$((failures + 1))
  fi
}

written() { if [ -f written ]; then echo written; else echo nothing; fi; }
prerelease() { grep -cx -- --prerelease written; }

# on_github <tag> <draft> <file>...
on_github() {
  local tag=$1 draft=$2
  shift 2
  printf '%s\n' "$@" | jq -Rn --arg tag "$tag" --argjson draft "$draft" \
    '[{tag_name: $tag, draft: $draft, assets: [inputs | {name: ., state: "uploaded"}]}]'
}

targets=$(sed -n 's/.*{ target: \([^,]*\),.*/\1/p' "$repo/.github/workflows/release.yml")
files() { echo SHA256SUMS NOTICE; for target in $targets; do echo "check-${1#v}-$target"; done; }

for tag in v0.2.0 v1.0.0+build-7; do
  release $tag '[]'
  expect "$tag is published" "0 written" "$code $(written)"
  expect "$tag is stable" 0 "$(prerelease)"
done
for tag in v0.2.0-beta v0.2.0-beta.1 v1.0.0-rc.1+build.7; do
  release $tag '[]'
  expect "$tag is published" "0 written" "$code $(written)"
  expect "$tag is a pre-release" 1 "$(prerelease)"
done

release v0.2.0 '[]'
expect "the release has every file" "$(files v0.2.0 | xargs -n1 | sort)" "$(grep -xE 'NOTICE|SHA256SUMS|check-.*' written | sort)"
expect "SHA256SUMS matches the binaries" 4 "$(cd dist && sed 's/^sha256://' SHA256SUMS | sha256sum -c 2>/dev/null | grep -c ': OK$')"
expect "SHA256SUMS is spelled as in docs/fingerprints.md" 4 "$(grep -cE '^sha256:[0-9a-f]{64}  check-' dist/SHA256SUMS)"
expect "it creates this tag's release" "release create v0.2.0" "$(head -3 written | xargs)"
expect "the tag must exist" 1 "$(grep -cx -- --verify-tag written)"
expect "the notes are this version's" "the notes" "$(grep -x 'the notes\|not yet\|old' written)"

release v0.2.0 "$(on_github v0.2.0-beta.1 false $(files v0.2.0-beta.1))"
expect "another tag's release doesn't count" "0 written" "$code $(written)"

release v0.2.0 "$(on_github v0.2.0 false $(files v0.2.0))"
expect "a complete release stays as it is" "0 nothing" "$code $(written)"
release v0.2.0 "$(on_github v0.2.0 false $(files v0.2.0 | grep -v x86_64-apple))"
expect "a release without one binary stays as it is" "1 nothing" "$code $(written)"
release v0.2.0 "$(on_github v0.2.0 false $(files v0.2.0) | jq '.[0].assets[0].state = "starter"')"
expect "a release with a half-uploaded file stays as it is" "1 nothing" "$code $(written)"
release v0.2.0 "$(on_github v0.2.0 true $(files v0.2.0))"
expect "a draft stays as it is" "1 nothing" "$code $(written)"

refuse=1
release v0.2.0 '[]'
expect "a refused release fails the run" 1 "$code"
refuse=
expect "the workflow publishes with release.sh alone" "run: .github/release.sh dist" "$(grep -E 'release\.sh|gh (release|api)' "$repo/.github/workflows/release.yml" | xargs)"

release v0.2.0 outage
expect "nothing is published when GitHub doesn't answer" "1 nothing" "$code $(written)"
for target in $targets; do
  release v0.2.0 '[]' "$target"
  expect "nothing is published without $target" "1 nothing" "$code $(written)"
done

exit $((failures > 0))
