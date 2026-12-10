# Book Highlighting

## Compile Examples

Compile every Rock fence in the root and std READMEs, language reference, and book, plus the sources under
`docs/book/examples`, using the current compiler:

```sh
cargo build --release -p rockc
node docs/book/checks/compile-examples.cjs
```

To recheck a single file after a failure without recompiling the entire book:

```sh
ROCK_DOC_FILTER=README.md node docs/book/checks/compile-examples.cjs
```

The runner rebuilds the std, assembles companion files in the modules and
packages chapters, and builds their library dependencies, including the
cross-crate macro example's library. The HTTP examples require the
`rock_http` checkout and revision documented in the HTTP chapter, at
`../rock_http` by default. Set `ROCK_HTTP_ROOT` to use another checkout location,
or `ROCKC` to select another compiler binary. Missing dependencies fail the check;
they are not skipped.

Intentional rejection examples have a `compile-fail` HTML comment immediately
before their fence naming the required diagnostic. They pass only when the
compiler rejects them with that diagnostic, not when it crashes or reports an
unrelated error. Logs are retained in the temporary directory printed by the
runner. This checks compilation to object files, not runtime behavior or linking.

## Highlighting

The book requires Node.js 22, mdBook 0.5.4, tree-sitter-cli (CI pins
0.26.9), and a C compiler for the Rock parser. The extension's pinned CLI 0.27.0
is also supported. No npm dependencies are needed for the book.

CI pins mdBook 0.5.4 so preprocessors run from the book directory, consistently
with local builds. mdBook 0.4 runs them from the caller's working directory and
cannot use the configured relative command when invoked as `mdbook build docs/book`.

From the repository root:

```sh
cargo install tree-sitter-cli --version 0.26.9 --locked
node docs/book/checks/fetch-grammar.cjs
node --test docs/book/checks/rock-highlight.test.cjs
mdbook build docs/book
node docs/book/checks/verify-book.cjs
```

To preview the book locally after fetching the grammar:

```sh
cd docs/book
mdbook serve --port 3001
```

If the preprocessor reports `Missing Rock AST highlight query`, run
`node checks/fetch-grammar.cjs` from `docs/book`, then retry the build or serve command.

`rock-highlight.cjs` implements the mdBook preprocessor protocol. It batches Rock
fences through the tree-sitter CLI using `queries/highlights.scm`
and `queries/locals.scm` from the standalone
[tree-sitter-rock](https://github.com/rock-lang-org/tree-sitter-rock) repository, against
the real Rock syntax tree. The generated parser C source is ignored, so generation is
required on a fresh checkout. The fetch script checks out the exact commit in
`grammar-revision.txt` under ignored `docs/book/.deps/tree-sitter-rock/` and generates
the parser. Change that pin explicitly to adopt grammar updates; no submodule or
sibling checkout is needed. Grammar and query errors fail the build.

The preprocessor retains tree-sitter capture classes such as `function`,
`operator assignment`, and `variable builtin`. Style these under
`code.language-rock` in `docs/book/theme/rock.css`. Rock token classification must stay
in the AST query, not a JavaScript tokenizer. The `nohighlight` class prevents
mdBook's Highlight.js pass from replacing the spans; the ordinary `pre > code`
structure retains mdBook's copy buttons. Source round-trip checks ensure copied
text has no table line numbers, injected markup, or changed whitespace.

The locals query propagates parameter colors through their lexical scopes,
including captured references and reassignment. Member names and unrelated
body bindings retain their own roles rather than inheriting colors by spelling.

`do` blocks highlight the keyword and `<-` bind arrows and give payload bindings
their own lexical scope. The grammar's `tree-sitter.json` declares the highlights
and locals queries separately; the book uses those declarations rather than
passing locals queries as additional highlight patterns. Regression tests cover
nested blocks and restoration of outer parameter colors after a block ends.

With CLI 0.26.9, a bind such as `value <- source value` currently colors the
right-hand `value` like the new payload binding, even when it refers to an outer
parameter. The locals query records the initializer range; this remaining color
distinction does not affect parsing or the compiler's name resolution.

Enum variants use `constant variant`, separately from their owning types. The
query marks declarations, qualified constructors, and patterns directly. A
per-fence pass resolves AST-captured short value names against that fence's
variant declarations and explicit imports, including forward references. Type
annotations are not candidates, and declarations never leak between examples.

The preprocessor resolves grammar and query paths relative to its script, not
the caller's working directory. mdBook runs the configured command from `docs/book`.
The verifier checks every chapter's rendered Rock blocks against its Markdown
source and checks individual AST captures in the Resource/Drop example.

## Site Assembly

The published site serves the project homepage at the root and the book under
`book/`:

- `docs/book/site/index.html` is the homepage source: one static file with no build
  step of its own. It links to the book with the relative path `book/`.
- `scripts/assemble-site.sh` copies the mdBook output from `docs/book/book/` into
  `docs/book/site-dist/book/` next to the homepage. The book workflow uploads
  `docs/book/site-dist/` to GitHub Pages, and the book's `site-url` in `book.toml`
  is `/Rock/book/` to match.

To preview the assembled site locally after fetching the grammar and building
the book:

```sh
mdbook build docs/book
scripts/assemble-site.sh
python3 -m http.server --directory docs/book/site-dist 3002
```
