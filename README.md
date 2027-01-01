# Mermaid diagrams for Satz

Render Mermaid code blocks as SVG or PNG during a site build. Merman runs
inside the Wasm sandbox without a diagram server. The package supplies
Noto Sans Regular and Bold so rendering does not depend on installed fonts.

## Installation

[Verify a release](#verify-a-release) and extract it. Keep the two font files
beside the module under `package/resources/fonts/`. From your site root, run

```sh
satz plugins install --local "$PWD/satz-plugin-merman/package"
```

Append this table to `satz.toml`, using the installed version.

```toml
[[plugins]]
tag = "installed_source"
[plugins.value.key]
tag = "local"
value = { name = "satz-plugin-merman", version = "0.1.0" }
[plugins.value.settings]
format = "svg"
```

Use a `mermaid` code block in Markdown or a `[source,mermaid]` block in
AsciiDoc. Run `satz build` and check the diagram and its text alternative.
For raster output, set `format = "png"`. The optional integer `scale`
defaults to 1. Set `background` to `"transparent"` or a hex colour such as
`"#ffffff"`.

## Build locally

```sh
rustup target add wasm32-unknown-unknown
cargo build --locked --release --target wasm32-unknown-unknown
mkdir -p target/package/resources/fonts
cp target/wasm32-unknown-unknown/release/satz_plugin_merman.wasm target/package/plugin.wasm
cp resources/NotoSans-*.ttf target/package/resources/fonts/
```

Install `target/package` for local use. To redistribute the build, include
the project licences, `Cargo.lock` and the following notices alongside
`package/`. The release workflow generates these files automatically.

```bash
set -eo pipefail
cargo install cargo-about --locked --version 0.9.3
cargo fetch --locked
mkdir -p target/notices
cp LICENSE-MIT LICENSE-APACHE Cargo.lock target/
cp ELK.md resources/{OFL.txt,PROVENANCE.md} target/notices/
cargo about generate --frozen --fail --format json | jq -erf notices.jq > target/notices/THIRD-PARTY.txt
```

[Cargo About](https://github.com/EmbarkStudios/cargo-about) reads the locked
Wasm dependency graph using [about.toml](about.toml). The report excludes
build and test dependencies. [ELK source attribution](ELK.md), the
[font licence](resources/OFL.txt) and [font provenance](resources/PROVENANCE.md)
travel with the report.

## Verify a release

Use GitHub CLI and Cosign in an empty directory. Set `TAG` to the release tag
and `COMMIT` to the full commit ID you reviewed. Stop if either check fails.

```sh
set -eu
: "${TAG:?Set the reviewed release tag}" "${COMMIT:?Set the reviewed commit ID}"
repo=satz-rs/satz-plugin-merman
workflow="$repo/.github/workflows/artifacts.yml"
file=satz-plugin-merman.tar.gz
gh release download "$TAG" --repo "$repo" -p "$file" -p "$file.sigstore.json"
cosign verify-blob --bundle "$file.sigstore.json" \
  --certificate-identity "https://github.com/$workflow@refs/tags/$TAG" \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com "$file"
gh attestation verify "$file" --repo "$repo" \
  --signer-workflow "$workflow" --source-ref "refs/tags/$TAG" \
  --source-digest "$COMMIT" --deny-self-hosted-runners
sha256sum "$file"
tar -xzf "$file"
```

## Project

[Contributing](CONTRIBUTING.md) · [Accessibility](ACCESSIBILITY.md) ·
[Security](SECURITY.md) · [Code of conduct](CODE_OF_CONDUCT.md)

Licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
