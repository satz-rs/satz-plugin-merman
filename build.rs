use satz_wit::build::Plugin;
use std::{env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    Plugin::builder(env!("CARGO_PKG_NAME"))
        .code_block(["mermaid"])
        .named("render_diagram")
        .settings()
        .build()?;

    // Always distribute the font licence with the embedded fonts. Release
    // builds also supply Cargo About's report for the locked dependencies.
    let mut notices = [
        include_str!("resources/OFL.txt"),
        include_str!("resources/PROVENANCE.md"),
        include_str!("ELK.md"),
        include_str!("LICENSE-MIT"),
        include_str!("LICENSE-APACHE"),
    ]
    .join("\n\n");
    println!("cargo:rerun-if-env-changed=SATZ_DEPENDENCY_NOTICES");
    if let Some(report) = env::var_os("SATZ_DEPENDENCY_NOTICES") {
        let path = PathBuf::from(report);
        println!("cargo:rerun-if-changed={}", path.display());
        let text = fs::read_to_string(path)?;
        if !text.contains("merman-elk-layered ") || text.contains("<copyright holders>") {
            return Err("incomplete dependency notices".into());
        }
        notices.push_str("\n\n");
        notices.push_str(&text);
    }
    fs::write(
        PathBuf::from(env::var("OUT_DIR")?).join("notices.txt"),
        notices,
    )?;
    Ok(())
}
