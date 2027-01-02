# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0](https://github.com/satz-rs/satz-plugin-merman/compare/v0.1.0...v0.2.0) - 2027-01-02

### Features

- distribute the Wasm plugin as a signed gzip download ([#6](https://github.com/satz-rs/satz-plugin-merman/pull/6))
- embed Noto Sans and ship Merman as a standalone Wasm plugin ([#4](https://github.com/satz-rs/satz-plugin-merman/pull/4))

### Fixes

- sign and attest the raw Wasm module ([#7](https://github.com/satz-rs/satz-plugin-merman/pull/7))

## [0.1.0](https://github.com/satz-rs/satz-plugin-merman/releases/tag/v0.1.0) - 2027-01-02

### Features

- render Mermaid diagrams in Satz with Merman

### Fixes

- replace the unmaintained font parser and update rendering dependencies ([#2](https://github.com/satz-rs/satz-plugin-merman/pull/2))

### Other changes

- render dependency notices with the native cargo-about template
- generate Merman dependency notices from the locked Wasm graph
- target main for checks, coverage and releases
- upload Rust coverage to Codecov
