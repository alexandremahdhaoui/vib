# vib in Rust

The program `vib` of the Rust crate has no command yet.

The Go version in `cmd`, `internal` and `pkg` is the version that users run today. The file `README.md` describes the Go version.

The generator `configgen-gen` writes `src/config/zz_generated_config.rs`. The generator `hexagonal-rust` writes every other file below `src` from `forge-dev.yaml` and `wiring.yaml`. Run `forge build` after a change to one of the two files.
