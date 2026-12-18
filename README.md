# Decyra Unit

**0.0.1-alpha** · [Apache-2.0](LICENSE)

Decyra Unit compiles and runs a calculation unit locally. A unit declares its inputs,
evaluates formulas, classifiers, matrix filters and fuzzy rules in sequence, then
returns named outputs. The command-line interface prints JSON.

## Run the example

Use Rust 1.100.0 with the components in `rust-toolchain.toml`, a C compiler and
CMake. Cargo fetches the dependencies in `Cargo.lock` on the first build.

```sh
cargo build --locked -p decyra-unit
unit=crates/unit/examples/shop-risk
core="${CARGO_TARGET_DIR:-target}/debug/decyra-unit"
"$core" check "$unit"
"$core" cases "$unit"
"$core" verify-local "$unit"
```

The [shop example](crates/unit/examples/shop-risk) includes two test cases.
`verify-local` compiles the unit in memory, checks the package signature and
compares its results with the saved cases. To write a package and its public
key, run `"$core" build-local "$unit" ./shop-build` with a new destination.
Each local build uses an ephemeral key. Use an independently trusted signing
process for distribution.

## Develop

Run `bash scripts/check.sh` with cargo-nextest and cargo-deny installed.
It checks formatting, Clippy, dependencies, source size and workspace tests,
then repeats the model tests with release optimizations for numerical accuracy.

Run `bash scripts/build-release.sh` with Python 3 and Gitleaks installed to
build and scan the executable. The checked output is
`${CARGO_TARGET_DIR:-target}/dist/decyra-unit`. On macOS the script uses
Apple's strip and codesign tools for local ad hoc signing. Set
`RELEASE_BLOCKLIST` to a file outside the source tree to check additional
restricted strings, one per line. Keep local data and keys outside the checkout.

## Reference

- [Workbench commands and JSON responses](docs/workbench-interface.md)
- [Calculation steps](docs/reference/steps.md)
- [Formula syntax in German](docs/formulas.de.md)
- [Formula example](crates/calc/examples/readable.yaml)

## Compiler scope

The CLI accepts a standalone Calc or an existing stream project. Standalone
compilation constructs a transient stream in memory. No HTTP listener starts
during compilation. The native evaluator supports formulas and model blocks.
The project reader recognizes legacy script declarations for diagnostics.
This distribution cannot execute scripts. Rebuild DCU1 packages from native
sources to produce DCU2 packages.

The project parser uses static key definitions in `crates/authoring/src/schema`.
The optional `project-docs` feature exposes the project Markdown renderers.
Their tests compare strings against the checked-in pages without writing files.

## Code review

Use English names, errors and comments. Give each function one responsibility.
Keep comments to two short sentences and explain only non-obvious decisions.
Start public API documentation with the symbol name.

Keep handwritten Rust files within 300 lines, including tests. Aim for 40 lines
per function. Review longer functions and split any over 80 lines. Count blank
lines and comments. Use rustfmt and Clippy, handle errors early, and keep
sensitive values out of diagnostics.
