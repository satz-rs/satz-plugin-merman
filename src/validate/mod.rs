//! Merman checks its own output before it returns it.
//!
//! These are the renderer's own guards, not a trust boundary: the host trusts
//! a first-party plugin not to emit what the allowlist forbids, so a failure
//! here means Merman has a bug rather than that something got past the host.

pub mod css;
pub mod png;
pub mod svg;

/// Checks the bytes `render` is about to return, against the format it named.
pub fn check(format: &str, bytes: &[u8]) -> Result<(), String> {
    match format {
        "png" => png::validate(bytes).map(drop),
        _ => svg::validate(bytes),
    }
    .map_err(|cause| format!("rendered {format} output is invalid: {cause}"))
}
