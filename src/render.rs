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
use skrifa::Font;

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
    regular: FontBytes,
    bold: FontBytes,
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
    fonts.load_font_source(usvg::fontdb::Source::Binary(regular));
    fonts.load_font_source(usvg::fontdb::Source::Binary(bold));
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
        ..Default::default()
    };
    if viewport.is_some() {
        options.default_size = usvg::Size::from_wh(view_w as f32, view_h as f32).ok_or((
            INPUT,
            "Info viewport is not representable by the rasterizer".into(),
        ))?;
    }
    let resolvers = usvg::Resolvers {
        font: &usvg::FontdbResolver::new(move || fonts),
        image_href: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _, _| None),
            resolve_string: Box::new(|_, _, _| None),
        },
    };
    let tree = usvg::Tree::from_str(svg, &options, &resolvers)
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
    regular: Font,
    bold: Font,
}

// Share the two buffers supplied by the host between measurement and rasterization.
type FontBytes = Arc<dyn AsRef<[u8]> + Send + Sync>;

impl FontMeasurer {
    fn new(regular: &FontBytes, bold: &FontBytes) -> Result<Self, GuestError> {
        let parse = |bytes: &FontBytes, path: &str| {
            Font::new(Arc::clone(bytes), 0)
                .filter(|f| f.metrics().h_line().is_some() && f.charmap().has_unicode())
                .ok_or_else(|| {
                    (
                        INPUT,
                        format!(
                            "font resource {path} lacks usable font metrics or Unicode mappings"
                        ),
                    )
                })
        };
        Ok(Self {
            regular: parse(regular, FONT_REGULAR)?,
            bold: parse(bold, FONT_BOLD)?,
        })
    }

    fn face(&self, style: &TextStyle) -> &Font {
        if core::is_bold(style.font_weight.as_deref()) {
            &self.bold
        } else {
            &self.regular
        }
    }

    fn line_width(&self, line: &str, style: &TextStyle) -> f64 {
        let face = self.face(style);
        let map = face.charmap();
        let metrics = face.glyph_metrics();
        let fallback = map.map_unicode('?');
        let units: f64 = line
            .chars()
            .filter_map(|ch| map.map_unicode(ch).or(fallback))
            .map(|glyph| f64::from(metrics.h_advance(glyph)))
            .sum();
        units * style.font_size / f64::from(face.units_per_em())
    }

    fn line_height(&self, style: &TextStyle) -> f64 {
        let face = self.face(style);
        let line = face
            .metrics()
            .h_line()
            .expect("checked when the font was loaded");
        let units = line.ascender - line.descender + line.line_gap;
        units.to_f64() * style.font_size / f64::from(face.units_per_em())
    }

    fn metrics<'a>(&self, lines: impl Iterator<Item = &'a str>, style: &TextStyle) -> TextMetrics {
        let mut width = 0.0_f64;
        let mut count = 0;
        for line in lines {
            width = width.max(self.line_width(line, style));
            count += 1;
        }
        let count = count.max(1);
        TextMetrics {
            width,
            height: self.line_height(style) * count as f64,
            line_count: count,
        }
    }
}

impl TextMeasurer for FontMeasurer {
    fn measure(&self, text: &str, style: &TextStyle) -> TextMetrics {
        self.metrics(text.split('\n'), style)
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
        self.metrics(lines.iter().map(String::as_str), style)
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
    resources: Vec<(String, Vec<u8>)>,
) -> Result<(String, Vec<u8>), GuestError> {
    let format = format.unwrap_or(&settings.format);
    let (regular, bold) = core::fonts(resources).map_err(|e| (INPUT, e))?;
    let regular: FontBytes = Arc::new(regular);
    let bold: FontBytes = Arc::new(bold);
    let measurer = FontMeasurer::new(&regular, &bold)?;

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
