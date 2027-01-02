# Mermaid diagrams for Satz

Render Mermaid code blocks as SVG or PNG during a site build. Merman runs
inside the Wasm sandbox without a diagram server. The module embeds Noto Sans
Regular and Bold for SVG text measurement and PNG rendering.

## Installation

[Verify a release](#verify-a-release) or [build locally](#build-locally).
Both set `MODULE` to the standalone Wasm file. From your site root, run

```sh
satz plugins install --local "$MODULE"
```

Append this table to `satz.toml`. Replace `VERSION` with the version printed
by the installer.

```toml
[[plugins]]
tag = "installed_source"
[plugins.value.key]
tag = "local"
value = { name = "satz-plugin-merman", version = "VERSION" }
[plugins.value.settings]
format = "svg"
```

Use a `mermaid` code block in Markdown or a `[source,mermaid]` block in
AsciiDoc. Run `satz build` and check the diagram and its text alternative.
For raster output, set `format = "png"`. The optional integer `scale`
defaults to 1. Set `background` to `"transparent"` or a hex colour such as
`"#ffffff"`.

## Build locally

For a local build, run these commands from the repository root. Copy the
module before installing because Cargo can hard-link its build output.

```sh
rustup target add wasm32-unknown-unknown
cargo build --locked --release --target wasm32-unknown-unknown
mkdir -p target
export MODULE="$PWD/target/satz-plugin-merman.wasm"
cp "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/satz_plugin_merman.wasm" "$MODULE"
```

For redistribution, run these commands **before** the build above. The
release workflow does this automatically.

```bash
set -e
cargo install cargo-about --locked --version 0.9.3
cargo fetch --locked
mkdir -p target
export SATZ_DEPENDENCY_NOTICES="$PWD/target/THIRD-PARTY.txt"
cargo about generate --frozen --fail about.hbs -o "$SATZ_DEPENDENCY_NOTICES"
```

## Read the notices

The `satz.notices` custom section contains the project licences,
[ELK attribution](ELK.md), [font licence](resources/OFL.txt) and
[font provenance](resources/PROVENANCE.md). Release builds also include
the [Cargo About](https://github.com/EmbarkStudios/cargo-about) report for
the locked Wasm dependencies. To read it without running the module, use LLVM.

```sh
rustup component add llvm-tools-preview
host=$(rustc -vV | sed -n 's/^host: //p')
objcopy="$(rustc --print sysroot)/lib/rustlib/$host/bin/llvm-objcopy"
"$objcopy" --dump-section satz.notices=notices.txt "$MODULE" - > /dev/null
less notices.txt
```

## Verify a release

The signature and build attestation cover `satz-plugin-merman.wasm`.
Unpack the download before verification. Only install the module after
both checks pass. The same signature works on the installed bytes.

Use GitHub CLI and Cosign in an empty directory. Set `TAG` to the release tag
and `COMMIT` to the full commit ID you reviewed. Stop if either check fails.
For the earlier v0.1.0 archive, follow the
[v0.1.0 instructions](https://github.com/satz-rs/satz-plugin-merman/blob/v0.1.0/README.md).

```sh
set -eu
: "${TAG:?Set the reviewed release tag}" "${COMMIT:?Set the reviewed commit ID}"
repo=satz-rs/satz-plugin-merman
workflow="$repo/.github/workflows/artifacts.yml"
file=satz-plugin-merman.wasm
assets=$(gh release view "$TAG" --repo "$repo" --json assets --jq '.assets[].name')
download="$file"
if printf '%s\n' "$assets" | grep -Fxq "$file.gz"; then download="$file.gz"; fi
gh release download "$TAG" --repo "$repo" -p "$download" -p "$file.sigstore.json"
if [ "$download" != "$file" ]; then gzip -dk "$download"; fi
cosign verify-blob --bundle "$file.sigstore.json" \
  --certificate-identity "https://github.com/$workflow@refs/tags/$TAG" \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com "$file"
gh attestation verify "$file" --repo "$repo" \
  --signer-workflow "$workflow" --source-ref "refs/tags/$TAG" \
  --source-digest "$COMMIT" --deny-self-hosted-runners
sha256sum "$download"
export MODULE="$PWD/$file"
```

## Project

[Contributing](CONTRIBUTING.md) · [Accessibility](ACCESSIBILITY.md) ·
[Security](SECURITY.md) · [Code of conduct](CODE_OF_CONDUCT.md)

Licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
