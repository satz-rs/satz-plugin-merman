//! MermanRenderer, FontMeasurer and Rasterizer (Wasm only).
//!
//! Merman renders SVG with HTML labels off and text measured against the two
//! supplied Noto Sans fonts. For PNG the guest checks actual SVG or renderer
//! layout viewport geometry before any pixel buffer exists, then rasterizes with
//! usvg/resvg/tiny-skia using a font database built from the same bytes and
//! an image resolver that refuses every `href`.

use std::sync::Arc;

use merman::svg::{
    MeasurementProfileId, RenderResourcePolicy, SvgOutputPolicy, SvgPipelinePreset,
    TextMeasurementPolicy, TextMeasurementProfile, TextMeasurementProfileIdentity, TextMeasurer,
    TextMetrics, TextStyle, WrapMode,
};
use merman::{
    MermaidEngine, OperationControl, ParseOptions, RenderError, RenderOutput, RenderRequest,
    Renderer, SourcePresentationConfig, SvgEnvironment, SvgRequest,
};
use ttf_parser::Face;

use crate::core::{self, FONT_BOLD, FONT_REGULAR, INPUT, Settings, UNSUPPORTED_FAMILY};

/// A guest error: WIT diagnostic code and message.
pub type GuestError = (&'static str, String);

fn render_svg(
    source: &str,
    settings: &Settings,
    measurer: FontMeasurer,
    needs_viewport: bool,
) -> Result<(String, Option<(f64, f64)>), GuestError> {
    let identity = MeasurementProfileId::new("satz-noto-sans")
        .and_then(|id| TextMeasurementProfileIdentity::new(id, "1"))
        .map_err(|e| (INPUT, e.to_string()))?;
    let profile = TextMeasurementProfile::new(identity, Arc::new(measurer));
    let environment = SvgEnvironment::deterministic()
        .with_resource_policy(RenderResourcePolicy::unbounded_for_trusted_input())
        .with_text_measurement_policy(TextMeasurementPolicy::uniform(profile));
    let pipeline = Some(
        SvgOutputPolicy {
            preset: SvgPipelinePreset::ResvgSafe,
            root_background_color: settings.background.clone(),
            ..Default::default()
        }
        .pipeline(),
    );
    let config = SourcePresentationConfig::from_value(core::merman_config(settings));
    let renderer = Renderer::new()
        .with_presentation_engine(MermaidEngine::new().with_site_config(config))
        .with_parse_options(ParseOptions::strict());
    let request = SvgRequest {
        environment,
        pipeline,
        ..Default::default()
    };
    match renderer.render(RenderRequest::svg(
        source,
        OperationControl::new(),
        request.clone(),
    )) {
        Ok(RenderOutput::Svg(Some(svg))) => {
            let family = svg.evidence().family_id().as_str();
            if family == "error" {
                return Err((
                    UNSUPPORTED_FAMILY,
                    "the internal error-rendering lane is not a supported diagram family".into(),
                ));
            }
            let viewport = if needs_viewport
                && family == "info"
                && core::view_box(svg.svg()).is_none()
            {
                // Query the same pinned renderer/environment for its actual
                // Info viewport; no source parsing or synthetic SVG dimensions.
                match renderer.render(RenderRequest::layout_json(
                    source,
                    OperationControl::new(),
                    request,
                )) {
                    Ok(RenderOutput::LayoutJson(Some(layout))) => Some(
                        core::info_viewport(layout.layout().as_value()).map_err(|e| (INPUT, e))?,
                    ),
                    Ok(_) => {
                        return Err((INPUT, "Info renderer returned no layout geometry".into()));
                    }
                    Err(error) => return Err(classify(error)),
                }
            } else {
                None
            };
            Ok((svg.into_parts().0, viewport))
        }
        Ok(_) => Err((INPUT, "no Mermaid diagram detected".into())),
        Err(error) => Err(classify(error)),
    }
}

fn classify(error: RenderError) -> GuestError {
    match error {
        RenderError::ResourceLimitExceeded(limit) => (INPUT, limit.to_string()),
        RenderError::Parse(diagnostic) => {
            let details = diagnostic.terminal_diagnostic_details();
            let message = diagnostic.terminal_safe_message();
            let family = details
                .diagram_type
                .map_or(String::new(), |family| format!("family {family}: "));
            let code = if details.code.contains("unsupported") || details.code.contains("detect") {
                UNSUPPORTED_FAMILY
            } else {
                INPUT
            };
            (code, format!("{family}{message}"))
        }
        RenderError::NoDiagram => (INPUT, "no Mermaid diagram detected".into()),
        other => (INPUT, other.to_string()),
    }
}

fn rasterize(
    svg: &str,
    viewport: Option<(f64, f64)>,
    settings: &Settings,
    regular: &[u8],
    bold: &[u8],
) -> Result<Vec<u8>, GuestError> {
    if svg.contains("<foreignObject") {
        return Err((
            UNSUPPORTED_FAMILY,
            "this diagram needs HTML labels, which Satz does not render".into(),
        ));
    }
    let (view_w, view_h) = core::view_box(svg).or(viewport).ok_or((
        INPUT,
        "rendered SVG has no actual viewport geometry".to_string(),
    ))?;
    let (width, height) = core::png_size(view_w, view_h, settings.scale).map_err(|e| (INPUT, e))?;
    let mut fonts = usvg::fontdb::Database::new();
    fonts.load_font_data(regular.to_vec());
    fonts.load_font_data(bold.to_vec());
    for set in [
        usvg::fontdb::Database::set_serif_family,
        usvg::fontdb::Database::set_sans_serif_family,
        usvg::fontdb::Database::set_cursive_family,
        usvg::fontdb::Database::set_fantasy_family,
        usvg::fontdb::Database::set_monospace_family,
    ] {
        set(&mut fonts, "Noto Sans");
    }
    let mut options = usvg::Options {
        resources_dir: None,
        font_family: "Noto Sans".into(),
        fontdb: Arc::new(fonts),
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    if viewport.is_some() {
        options.default_size = usvg::Size::from_wh(view_w as f32, view_h as f32).ok_or((
            INPUT,
            "Info viewport is not representable by the rasterizer".into(),
        ))?;
    }
    let tree = usvg::Tree::from_str(svg, &options)
        .map_err(|e| (INPUT, format!("SVG cannot be rasterized: {e}")))?;
    let mut pixmap = tiny_skia::Pixmap::new(width, height)
        .ok_or((INPUT, format!("cannot allocate a {width}x{height} image")))?;
    if let Some([r, g, b]) = settings.background.as_deref().and_then(core::rgb) {
        pixmap.fill(tiny_skia::Color::from_rgba8(r, g, b, 255));
    }
    let size = tree.size();
    let transform = tiny_skia::Transform::from_scale(
        width as f32 / size.width(),
        height as f32 / size.height(),
    );
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    encode_png(&pixmap).map_err(|e| (INPUT, format!("PNG encoding failed: {e}")))
}

/// Lossless PNG with fdeflate (`Compression::Fast`): the same pixels as
/// tiny-skia's own encoder with lower deflate cost. Deterministic for the
/// same pixels; raster and demultiplied RGBA buffers are retained here.
fn encode_png(pixmap: &tiny_skia::Pixmap) -> Result<Vec<u8>, png::EncodingError> {
    let mut rgba = Vec::with_capacity(pixmap.data().len());
    for pixel in pixmap.pixels() {
        let c = pixel.demultiply();
        rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, pixmap.width(), pixmap.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&rgba)?;
    writer.finish()?;
    Ok(out)
}

/// Merman's `TextMeasurer` over the supplied fonts only: glyph advances
/// from the font tables, no shaping, no system fonts.
struct FontMeasurer {
    regular: Face<'static>,
    bold: Face<'static>,
}

impl FontMeasurer {
    fn new(regular: &[u8], bold: &[u8]) -> Result<FontMeasurer, GuestError> {
        // The instance serves one call, so the leaked copies live exactly as long as it.
        let parse = |bytes: &[u8], path: &str| {
            let bytes: &'static [u8] = Box::leak(bytes.to_vec().into_boxed_slice());
            Face::parse(bytes, 0)
                .map_err(|e| (INPUT, format!("font resource {path} does not parse: {e}")))
        };
        Ok(FontMeasurer {
            regular: parse(regular, FONT_REGULAR)?,
            bold: parse(bold, FONT_BOLD)?,
        })
    }

    fn face(&self, style: &TextStyle) -> &Face<'static> {
        if core::is_bold(style.font_weight.as_deref()) {
            &self.bold
        } else {
            &self.regular
        }
    }

    fn line_width(&self, line: &str, style: &TextStyle) -> f64 {
        let face = self.face(style);
        let fallback = face
            .glyph_index('?')
            .and_then(|g| face.glyph_hor_advance(g))
            .unwrap_or(0);
        let units: u64 = line
            .chars()
            .map(|c| {
                let advance = face.glyph_index(c).and_then(|g| face.glyph_hor_advance(g));
                u64::from(advance.unwrap_or(fallback))
            })
            .sum();
        units as f64 * style.font_size / f64::from(face.units_per_em())
    }

    fn line_height(&self, style: &TextStyle) -> f64 {
        let face = self.face(style);
        let units =
            i32::from(face.ascender()) - i32::from(face.descender()) + i32::from(face.line_gap());
        f64::from(units) * style.font_size / f64::from(face.units_per_em())
    }

    fn metrics(&self, lines: &[String], style: &TextStyle) -> TextMetrics {
        let width = lines
            .iter()
            .map(|l| self.line_width(l, style))
            .fold(0.0, f64::max);
        let count = lines.len().max(1);
        TextMetrics {
            width,
            height: self.line_height(style) * count as f64,
            line_count: count,
        }
    }
}

impl TextMeasurer for FontMeasurer {
    fn measure(&self, text: &str, style: &TextStyle) -> TextMetrics {
        let lines: Vec<String> = text.split('\n').map(str::to_string).collect();
        self.metrics(&lines, style)
    }

    fn measure_wrapped(
        &self,
        text: &str,
        style: &TextStyle,
        max_width: Option<f64>,
        _wrap_mode: WrapMode,
    ) -> TextMetrics {
        let Some(max_width) = max_width.filter(|w| w.is_finite() && *w > 0.0) else {
            return self.measure(text, style);
        };
        let lines = core::wrap_words(text, max_width, |line| self.line_width(line, style));
        self.metrics(&lines, style)
    }
}

/// Public render function for the SDK Plugin trait.
///
/// Returns the guest's own [`GuestError`] so the WIT diagnostic code reaches
/// the host: `lib.rs` maps it onto `PluginError::Coded`.
pub fn render(
    source: &str,
    format: Option<&str>,
    settings: &Settings,
    resources: &[(String, Vec<u8>)],
) -> Result<(String, Vec<u8>), GuestError> {
    let format = format.unwrap_or(&settings.format);
    let (regular, bold) = core::fonts(resources).map_err(|e| (INPUT, e))?;
    let measurer = FontMeasurer::new(regular, bold)?;

    let (svg, viewport) = render_svg(source, settings, measurer, format == "png")?;

    let (format, bytes) = match format {
        "svg" => ("svg", svg.into_bytes()),
        "png" => ("png", rasterize(&svg, viewport, settings, regular, bold)?),
        other => return Err((INPUT, format!("format {other:?} is not svg or png"))),
    };
    // The renderer's own guard: a failure here is a Merman bug, not an attack.
    crate::validate::check(format, &bytes).map_err(|e| (INPUT, e))?;
    Ok((format.to_string(), bytes))
}
