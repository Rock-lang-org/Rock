#!/usr/bin/env bash
# Assemble the GitHub Pages site for deployment: the project homepage at the
# root and the rendered book under book/. Run `mdbook build docs/book` first; the
# result in docs/book/site-dist/ can be served by any static file server.
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
book_dir="$repo_root/docs/book/book"
site_dir="$repo_root/docs/book/site-dist"

if [[ ! -f "$book_dir/index.html" ]]; then
    printf 'assemble-site: %s is missing; run `mdbook build docs/book` first\n' "$book_dir" >&2
    exit 1
fi

rm -rf "$site_dir"
mkdir -p "$site_dir/book"
cp -R "$book_dir/." "$site_dir/book/"
cp "$repo_root/docs/book/site/index.html" "$site_dir/index.html"

if [[ ! -f "$site_dir/index.html" || ! -f "$site_dir/book/index.html" ]]; then
    printf 'assemble-site: the assembled site is incomplete\n' >&2
    exit 1
fi

printf 'assemble-site: wrote %s (homepage at the root, book under book/)\n' "$site_dir"