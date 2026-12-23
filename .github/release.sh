#!/usr/bin/env bash
# Publishes the GitHub Release for the tag GITHUB_REF_NAME, from the binaries in the folder given.
# It never changes a release that exists: a second build has other bytes than the SHA256SUMS people already hold.
set -euo pipefail

dist=$1
tag=$GITHUB_REF_NAME
version=${tag#v}

fail() {
  echo "::error::$1"
  exit 1
}

binaries=()
for target in aarch64-apple-darwin aarch64-unknown-linux-musl x86_64-apple-darwin x86_64-unknown-linux-musl; do
  binaries+=("check-$version-$target")
  test -s "$dist/check-$version-$target" || fail "The build for $target is missing. Nothing is published."
done
assets=(NOTICE SHA256SUMS "${binaries[@]}")

# The list also holds drafts, and a failed request exits here. 'gh release view' exits 1 for 'not found' and for an outage.
found=$(gh api --paginate "repos/$GITHUB_REPOSITORY/releases?per_page=100" --jq '
  .[] | select(.tag_name == env.GITHUB_REF_NAME)
  | "\(if .draft then "draft" else "published" end): \([.assets[] | select(.state == "uploaded").name] | sort | join(" "))"
') || fail "GitHub didn't say whether $tag has a release. Nothing is published."

if [ "$found" = "published: ${assets[*]}" ]; then
  echo "::notice::$tag is already published with all its files. Nothing is changed."
  exit 0
elif [ -n "$found" ]; then
  echo "$found"
  fail "$tag already has a release, and it is a draft or its files aren't the expected ones. Nothing is changed."
fi

notes=$(awk -v version="$version" '
  index($0, "## [" version "]") == 1 { found = 1; next }
  found && /^## / { exit }
  found { print }
' CHANGELOG.md)
test -n "$notes" || fail "CHANGELOG.md has no notes for $version. Nothing is published."

cp NOTICE "$dist/"
cd "$dist"
# The spelling of docs/fingerprints.md.
sha256sum "${binaries[@]}" | sed 's/^/sha256:/' | tee SHA256SUMS

options=()
# SemVer: a hyphen marks a pre-release, but not in the build metadata after a plus.
case ${version%%+*} in
  *-*) options+=(--prerelease) ;;
esac

# With files, gh fills a draft first and publishes it last, so a failed upload publishes nothing.
gh release create "$tag" "${assets[@]}" --repo "$GITHUB_REPOSITORY" --title "Checkable CLI $tag" --notes "$notes" --verify-tag "${options[@]}"
