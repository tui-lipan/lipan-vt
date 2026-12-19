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
After CI passes, publish from the clean release commit with
`cargo publish --locked` and push the matching vX.Y.Z tag. The release job
checks the registry archive's commit and clean state before creating a
GitHub release. For automated publishing, configure a scoped
`CARGO_REGISTRY_TOKEN` in the crates-io environment and restrict deployment
to reviewed version tags. The job uses it if the package is absent.
Update dependent projects after the version becomes available.
