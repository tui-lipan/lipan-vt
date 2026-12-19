# Contributing

Use Rust 1.96 or later. Keep the emulator safe, single-threaded, headless and
independent of other terminal engines. Reproduce a defect with a small public
observation, including split reads when relevant. Run the following before a PR.

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked
cargo test --locked --all-features
RUSTDOCFLAGS="-D warnings" cargo doc --locked --all-features --no-deps
./qualification/run.sh 2000
```

See [qualification](qualification/) for fuzzing and [benchmarks](benches/standalone-vt/)
for paired trials. Record negative results and any digest disagreements.
Use Conventional Commits and sign off each commit with `git commit -s` under
the [Developer Certificate of Origin](https://developercertificate.org/).
Contributions use MPL-2.0. Describe breaking changes and migration steps.

## Releases

Maintain the version in Cargo.toml independently of tui-lipan. Update the
lockfiles in the root, benchmark, browser, qualification and fuzz packages after a bump.
Run `cargo publish --locked --dry-run` and review the package contents.
A maintainer configures the crates-io environment with a scoped
CARGO_REGISTRY_TOKEN and restricts deployment to reviewed version tags.
Pushing a matching vX.Y.Z tag runs CI, publishes the crate and creates a GitHub
release. Update dependent projects after the version becomes available.
