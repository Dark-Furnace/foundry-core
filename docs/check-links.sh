#!/usr/bin/env bash
set -euo pipefail

cd target/site

find ../../docs/src -name '*.md' ! -name SUMMARY.md | while read -r source; do
  page=${source#../../docs/src/}
  page=${page%.md}.html
  grep -o 'href="[^"]*"' "$page" | cut -d '"' -f 2 | while IFS= read -r link; do
    case "$link" in http:*|https:*|mailto:*|\#*) continue ;; esac
    if [[ ! -f "$(dirname "$page")/${link%%[?#]*}" ]]; then
      echo "::error::Broken link in $page: $link"
      exit 1
    fi
  done
done
for page in ../doc/*/index.html; do
  page=${page#../doc/}
  if ! grep -Fq "href=\"$page\"" index.html; then
    echo "::error file=docs/src/overview.md::Missing crate link: $page"
    exit 1
  fi
done
