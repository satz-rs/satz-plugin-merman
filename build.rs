use satz_wit::build::Plugin;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    Plugin::builder(env!("CARGO_PKG_NAME"))
        .code_block(["mermaid"])
        .named("render_diagram")
        .settings()
        .resources()
        .resource_from(
            "fonts/NotoSans-Regular.ttf",
            "resources/NotoSans-Regular.ttf",
        )
        .resource_from("fonts/NotoSans-Bold.ttf", "resources/NotoSans-Bold.ttf")
        .build()
}
