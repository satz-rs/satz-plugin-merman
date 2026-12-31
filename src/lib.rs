//! Satz first-party `diagram` plugin for the typed code block operation.
//!
//! Renders Mermaid source with Merman inside a Wasm guest that imports
//! nothing. `core` holds the pure helpers and also compiles for the host so
//! they have host unit tests.

pub mod core;
/// Merman's own output guards. Compiles for the host so they have host tests.
pub mod validate;

#[cfg(target_arch = "wasm32")]
mod render;

#[cfg(target_arch = "wasm32")]
use satz_wit::{PluginError, bindings::*};
#[cfg(target_arch = "wasm32")]
use sha2::Digest;
satz_wit::embed_manifest!();
#[cfg(target_arch = "wasm32")]
struct Merman;
#[cfg(target_arch = "wasm32")]
fn diagram_alt(text: &str) -> String {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("%%"))
        .find(|comment| !comment.starts_with('{'))
        .map(str::trim)
        .filter(|comment| !comment.is_empty())
        .unwrap_or("Diagram")
        .to_owned()
}

#[cfg(target_arch = "wasm32")]
impl Merman {
    fn execute(call: Operation) -> Result<Reply, PluginError> {
        let settings = core::Settings::from_grant(call.settings)?;
        let Input::Compose(code_block) = call.input else {
            return Err("code block required".into());
        };
        let mut resources = Vec::new();
        for resource in call.resources.ok_or("missing fonts")? {
            if sha2::Sha256::digest(&resource.bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
                != resource.digest
            {
                return Err("resource digest mismatch".into());
            }
            resources.push((resource.path, resource.bytes));
        }
        let (format, bytes) = render::render(
            &code_block.source,
            code_block.format.as_deref(),
            &settings,
            &resources,
        )
        .map_err(|(code, message)| PluginError::Coded(code, message))?;
        let format = match format.as_str() {
            "svg" => ImageFormat::Svg,
            "png" => ImageFormat::Png,
            _ => return Err("invalid image format".into()),
        };
        Ok(Reply {
            output: Output::CodeBlock(Presentation::Rendered(Image {
                alt: diagram_alt(&code_block.source),
                bytes,
                format,
            })),
            used_resources: vec![core::FONT_REGULAR.into(), core::FONT_BOLD.into()],
        })
    }
}
#[cfg(target_arch = "wasm32")]
satz_wit::exports!(Merman);
