# Satz Merman diagram module — notices

The `satz-plugin-merman` module contains third-party code and ships with these notices and licence texts.

## Merman 0.10.0-alpha.1

- Crates: `merman`, `merman-core`, `merman-model`, `merman-render`,
  `merman-markup`, `merman-theme-contract`, `merman-unicode-linebreak`,
  `merman-layout-elk`, `manatee`, `dugong`, `dugong-graphlib`
  (all `=0.10.0-alpha.1`), <https://github.com/Latias94/merman>.
- Licence: MIT OR Apache-2.0 (`MERMAN-LICENSE-MIT.txt`,
  `MERMAN-LICENSE-APACHE.txt`).
- Features compiled in: `svg`, `all-diagrams`, `layout-cytoscape`,
  `layout-elk`. Kept off: `png`, `pdf`, `jpeg`, `native-fonts`,
  `system-fonts`, `experimental-system-font-query`, `system-clock`,
  `system-random`, `system-timezone`, `system-timing`, `math`.

## Eclipse ELK layered layout port (`merman-elk-layered` 0.10.0-alpha.1)

The `layout-elk` feature compiles `merman-elk-layered`, a translation of
Eclipse ELK sources licensed under the Eclipse Public License 2.0
(`EPL-2.0.txt`). Source provenance, as recorded by the crate:

- Eclipse ELK: <https://github.com/eclipse-elk/elk/tree/62d5909f96fad541bc101ad52dabaece6b7eab7e>
- elkjs: <https://github.com/kieler/elkjs/tree/a8304cf79fde75bc2ab1a89d28320f53f8637436>
- Mermaid ELK adapter: <https://github.com/mermaid-js/mermaid/blob/41646dfd43ac83f001b03c70605feb036afae46d/packages/mermaid-layout-elk/src/render.ts>
- Source code of the port: the `merman-elk-layered` 0.10.0-alpha.1 crate on crates.io.

## Rasterizer

`usvg` 0.51.0, `resvg` 0.51.0, `skrifa` 0.50.0, `tiny-skia` 0.12.0 and their dependencies
(Apache-2.0 OR MIT, BSD-3-Clause for tiny-skia), used for PNG output with
fonts loaded only from the supplied resources.

## Fonts

Noto Sans Regular and Bold, release `NotoSans-v2.015` of
<https://github.com/notofonts/latin-greek-cyrillic>, SIL Open Font License
1.1 (`OFL.txt`). See `PROVENANCE.md` for file digests.
