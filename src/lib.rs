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
satz_wit::embed_manifest!();

// A custom section keeps notices accessible without loading them into guest memory.
#[cfg(target_arch = "wasm32")]
#[unsafe(link_section = "satz.notices")]
pub static NOTICES: [u8; include_bytes!(concat!(env!("OUT_DIR"), "/notices.txt")).len()] =
    *include_bytes!(concat!(env!("OUT_DIR"), "/notices.txt"));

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
        let (format, bytes) =
            render::render(&code_block.source, code_block.format.as_deref(), &settings)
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
            used_resources: Vec::new(),
        })
    }
}
#[cfg(target_arch = "wasm32")]
satz_wit::exports!(Merman);
