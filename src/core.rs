//! Pure helpers shared by the Wasm entry point and host unit tests.

/// Declared resource path of the regular font (see `build.rs`).
pub const FONT_REGULAR: &str = "fonts/NotoSans-Regular.ttf";
/// Declared resource path of the bold font (see `build.rs`).
pub const FONT_BOLD: &str = "fonts/NotoSans-Bold.ttf";

use satz_wit::{PluginError, bindings::Metadata};
use serde::{Deserialize, Deserializer, de::Error as _};
use serde_json::{Value, json};

/// Guest diagnostic codes.
pub const INPUT: &str = "input";
pub const UNSUPPORTED_FAMILY: &str = "unsupported_family";

/// Font family declared in the SVG and used for every measurement.
pub const FONT_FAMILY: &str = "\"Noto Sans\", sans-serif";
const THEMES: [&str; 11] = [
    "default",
    "base",
    "dark",
    "forest",
    "neutral",
    "neo",
    "neo-dark",
    "redux",
    "redux-dark",
    "redux-color",
    "redux-dark-color",
];

/// The admitted project settings, rechecked in the guest.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "WireSettings")]
pub struct Settings {
    pub format: String,
    pub theme: Option<String>,
    pub background: Option<String>,
    pub scale: u64,
}

// Decode the schema through the SDK's redacting boundary before checking
// the numeric range. Only the latter has a field-specific diagnostic.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireSettings {
    #[serde(default = "default_format", deserialize_with = "read_format")]
    format: String,
    #[serde(default, deserialize_with = "read_theme")]
    theme: Option<String>,
    #[serde(default, deserialize_with = "read_background")]
    background: Option<String>,
    #[serde(default = "default_scale")]
    scale: u64,
}

fn default_format() -> String {
    "svg".into()
}

fn default_scale() -> u64 {
    1
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            format: default_format(),
            theme: None,
            background: None,
            scale: default_scale(),
        }
    }
}

fn read_format<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    match String::deserialize(d)?.as_str() {
        "svg" => Ok("svg".into()),
        "png" => Ok("png".into()),
        _ => Err(D::Error::custom("invalid format")),
    }
}

fn read_theme<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let theme = String::deserialize(d)?;
    if !THEMES.contains(&theme.as_str()) {
        return Err(D::Error::custom("invalid theme"));
    }
    Ok(Some(theme))
}

fn read_background<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let colour = String::deserialize(d)?;
    if colour != "transparent" && rgb(&colour).is_none() {
        return Err(D::Error::custom("invalid background"));
    }
    Ok(Some(colour))
}

impl TryFrom<WireSettings> for Settings {
    type Error = PluginError;

    fn try_from(raw: WireSettings) -> Result<Self, Self::Error> {
        if raw.scale == 0 {
            return Err(PluginError::Coded(
                "invalid_settings",
                "setting `scale` must be a positive integer".into(),
            ));
        }
        Ok(Self {
            format: raw.format,
            theme: raw.theme,
            background: raw.background,
            scale: raw.scale,
        })
    }
}

impl Settings {
    pub fn from_grant(grant: Option<Metadata>) -> Result<Self, PluginError> {
        satz_wit::settings::<WireSettings>(grant)?.try_into()
    }

    #[cfg(test)]
    fn from_json(value: &Value) -> Result<Self, String> {
        satz_wit::metadata::deserialize(satz_wit::metadata::encode_ref(value)?)
    }
}

/// `#rgb` or `#rrggbb` as bytes; `None` for anything else.
pub fn rgb(colour: &str) -> Option<[u8; 3]> {
    let hex = colour.strip_prefix('#')?;
    let digit = |i: usize, width: usize| u8::from_str_radix(hex.get(i..i + width)?, 16).ok();
    match hex.len() {
        3 => Some([digit(0, 1)? * 17, digit(1, 1)? * 17, digit(2, 1)? * 17]),
        6 => Some([digit(0, 2)?, digit(2, 2)?, digit(4, 2)?]),
        _ => None,
    }
}

/// Merman site configuration from the settings: HTML labels off everywhere
/// Merman reads them, strict security, the bundled font, and those keys
/// secured so diagram directives cannot change them.
pub fn merman_config(settings: &Settings) -> Value {
    json!({
        "theme": settings.theme.as_deref().unwrap_or("default"),
        "htmlLabels": false,
        "securityLevel": "strict",
        "fontFamily": FONT_FAMILY,
        "flowchart": {"htmlLabels": false},
        "class": {"htmlLabels": false},
        "secure": [
            "secure", "securityLevel", "startOnLoad", "maxTextSize",
            "suppressErrorRendering", "maxEdges", "htmlLabels", "fontFamily"
        ],
    })
}

/// Actual Info viewport from Merman's public layout-json projection. This
/// family records its viewport bounds but deliberately emits no SVG viewBox.
/// Reject missing/unsupported geometry rather than guessing a default canvas.
pub fn info_viewport(layout: &Value) -> Result<(f64, f64), String> {
    if layout["meta"]["diagram_type"] != "info" {
        return Err("layout geometry does not belong to Info".into());
    }
    let bounds = &layout["layout"]["InfoDiagram"]["bounds"];
    let number = |name: &str| {
        bounds[name]
            .as_f64()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("Info layout has no finite {name}"))
    };
    let (min_x, min_y, max_x, max_y) = (
        number("min_x")?,
        number("min_y")?,
        number("max_x")?,
        number("max_y")?,
    );
    if min_x != 0.0 || min_y != 0.0 || max_x <= min_x || max_y <= min_y {
        return Err("Info layout viewport must have a zero origin and positive extent".into());
    }
    Ok((max_x - min_x, max_y - min_y))
}

/// PNG size for actual viewport geometry and scale, checked before any pixel buffer is
/// allocated. The error names the limit and the computed size.
pub fn png_size(view_w: f64, view_h: f64, scale: u64) -> Result<(u32, u32), String> {
    let side = |value: f64| -> Result<u32, String> {
        let scaled = (value * scale as f64).ceil();
        if !value.is_finite()
            || value <= 0.0
            || scale == 0
            || !scaled.is_finite()
            || scaled <= 0.0
            || scaled > i32::MAX as f64
        {
            return Err(format!(
                "diagram size {view_w}x{view_h}@{scale} is not a positive representable raster size"
            ));
        }
        Ok(scaled as u32)
    };
    let (width, height) = (side(view_w)?, side(view_h)?);
    // tiny-skia uses a signed 32-bit row stride and Vec's actual address range.
    let stride = width
        .checked_mul(4)
        .filter(|row| *row <= i32::MAX as u32)
        .ok_or_else(|| "raster size has an unrepresentable row stride".to_string())?;
    usize::try_from(stride)
        .ok()
        .and_then(|row| row.checked_mul(height as usize))
        .filter(|length| *length <= isize::MAX as usize)
        .ok_or_else(|| "raster size has an unrepresentable allocation length".to_string())?;
    Ok((width, height))
}

/// Width and height of the root `<svg>` element's `viewBox`.
pub fn view_box(svg: &str) -> Option<(f64, f64)> {
    let start = svg.find("<svg")?;
    let tag = &svg[start..start + svg[start..].find('>')?];
    let at = tag.find(" viewBox=\"")? + 10;
    let value = &tag[at..at + tag[at..].find('"')?];
    let parts: Vec<f64> = value
        .split([' ', ','])
        .filter(|p| !p.is_empty())
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    match parts.as_slice() {
        [_, _, w, h] => Some((*w, *h)),
        _ => None,
    }
}

/// The two font resources, or an error naming the missing one.
pub fn fonts(mut resources: Vec<(String, Vec<u8>)>) -> Result<(Vec<u8>, Vec<u8>), String> {
    let mut take = |path: &str| {
        resources
            .iter_mut()
            .find(|(p, _)| p == path)
            .map(|(_, bytes)| std::mem::take(bytes))
            .ok_or_else(|| format!("font resource {path} was not supplied"))
    };
    Ok((take(FONT_REGULAR)?, take(FONT_BOLD)?))
}

/// True for CSS weights that select the bold face.
pub fn is_bold(weight: Option<&str>) -> bool {
    match weight.map(str::trim) {
        Some("bold" | "bolder") => true,
        Some(n) => n.parse::<u32>().is_ok_and(|n| n >= 600),
        None => false,
    }
}

/// Greedy word wrap of each line so no line exceeds `max_width` unless one
/// word alone does.
pub fn wrap_words(text: &str, max_width: f64, width: impl Fn(&str) -> f64) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split(' ').filter(|w| !w.is_empty()) {
            let candidate = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty() && width(&candidate) > max_width {
                lines.push(std::mem::replace(&mut line, word.to_string()));
            } else {
                line = candidate;
            }
        }
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn font_paths_are_the_declared_resources() {
        let meta: Value = serde_json::from_slice(&crate::SATZ_PLUGIN).expect("decode JSON");
        let declared: Vec<&str> = meta["resources"]
            .as_array()
            .expect("expected array")
            .iter()
            .map(|r| r["path"].as_str().expect("expected string"))
            .collect();
        assert_eq!(declared, [FONT_REGULAR, FONT_BOLD]);
        assert_eq!(
            meta["bindings"],
            json!({"compose-code-block":{
                "operation":"render_diagram","claims":["mermaid"],"settings":true,"resources":true
            }})
        );
    }

    #[test]
    fn merman_config_always_turns_html_labels_off() {
        for settings in [
            json!({}),
            json!({"theme": "dark", "background": "#fff", "scale": 3}),
        ] {
            let settings = Settings::from_json(&settings).expect("from_json should succeed");
            let config = merman_config(&settings);
            assert_eq!(config["htmlLabels"], false);
            assert_eq!(config["flowchart"]["htmlLabels"], false);
            assert_eq!(config["class"]["htmlLabels"], false);
            assert_eq!(config["securityLevel"], "strict");
            let secure = config["secure"].as_array().expect("expected array");
            for key in ["htmlLabels", "securityLevel", "secure", "fontFamily"] {
                assert!(secure.contains(&json!(key)), "{key} is not secured");
            }
        }
    }

    #[test]
    fn merman_config_applies_theme_and_bundled_font_only() {
        let settings =
            Settings::from_json(&json!({"theme": "forest"})).expect("from_json should succeed");
        let config = merman_config(&settings);
        assert_eq!(config["theme"], "forest");
        assert_eq!(config["fontFamily"], "\"Noto Sans\", sans-serif");
        assert_eq!(merman_config(&Settings::default())["theme"], "default");
    }

    #[test]
    fn output_format_is_a_guest_setting() {
        for format in ["svg", "png"] {
            let settings =
                Settings::from_json(&json!({"format":format})).expect("from_json should succeed");
            assert_eq!(settings.format, format);
        }
        assert_eq!(Settings::default().format, "svg");
        for bad in [json!("pdf"), json!(null), json!(1)] {
            assert!(Settings::from_json(&json!({"format":bad})).is_err());
        }
    }

    #[test]
    fn settings_are_rechecked_in_the_guest() {
        let s = Settings::from_json(&json!({"background": "transparent", "scale": 2}))
            .expect("from_json should succeed");
        assert_eq!(s.scale, 2);
        assert_eq!(s.background.as_deref(), Some("transparent"));
        assert_eq!(
            Settings::from_json(&json!({}))
                .expect("from json succeeds")
                .scale,
            1
        );
        for bad in [
            json!({"scale": 0}),
            json!({"other": 1}),
            json!([]),
            json!({"theme": 3}),
        ] {
            assert!(Settings::from_json(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn png_size_uses_ceil_without_retired_size_or_pixel_limits() {
        assert_eq!(png_size(100.2, 50.0, 1), Ok((101, 50)));
        assert_eq!(png_size(100.2, 50.0, 2), Ok((201, 100)));
        assert_eq!(png_size(8192.0, 2048.0, 1), Ok((8192, 2048)));
        assert_eq!(png_size(1024.0, 1024.0, 4), Ok((4096, 4096)));
        assert_eq!(png_size(2048.0, 2048.0, 4), Ok((8192, 8192)));
        assert_eq!(png_size(8193.0, 1.0, 1), Ok((8193, 1)));
        assert_eq!(png_size(4097.0, 4096.0, 1), Ok((4097, 4096)));
        assert_eq!(
            Settings::from_json(&json!({"scale": 5}))
                .expect("from json succeeds")
                .scale,
            5
        );
    }

    #[test]
    fn png_size_rejects_actual_invalid_geometry_without_overflow() {
        for (w, h, scale, needle) in [
            (1e300, 1.0, 4, "size"),
            (f64::INFINITY, 1.0, 1, "size"),
            (f64::NAN, 1.0, 1, "size"),
            (-1.0, 1.0, 1, "size"),
            (0.0, 1.0, 1, "size"),
        ] {
            let err = png_size(w, h, scale).expect_err("invalid input must be rejected");
            assert!(err.contains(needle), "{w}x{h}@{scale}: {err}");
        }
    }

    #[test]
    fn view_box_is_read_from_the_root_element() {
        let svg = r#"<svg id="m" viewBox="-8 -8 120.5 64" style="x"><g viewBox="0 0 1 1"/></svg>"#;
        assert_eq!(view_box(svg), Some((120.5, 64.0)));
        assert_eq!(
            view_box(r#"<svg viewBox="0,0,10,20"/>"#),
            Some((10.0, 20.0))
        );
        assert_eq!(view_box("<svg/>"), None);
        assert_eq!(view_box(r#"<svg viewBox="0 0 x 1"/>"#), None);
    }

    #[test]
    fn info_geometry_comes_from_actual_layout_bounds() {
        let info = |bounds: Value| json!({"meta":{"diagram_type":"info"},"layout":{"InfoDiagram":{"bounds":bounds,"version":"12.2.0"}}});
        let layout = info(json!({"min_x":0.0,"min_y":0.0,"max_x":400.0,"max_y":100.0}));
        assert_eq!(info_viewport(&layout), Ok((400.0, 100.0)));
        for bad in [
            json!({}),
            info(json!(null)),
            json!({"meta":{"diagram_type":"other"},"layout":{"InfoDiagram":{"bounds":{"min_x":0,"min_y":0,"max_x":400,"max_y":100}}}}),
            info(json!({"min_x":1,"min_y":0,"max_x":400,"max_y":100})),
            info(json!({"min_x":0,"min_y":1,"max_x":400,"max_y":100})),
            info(json!({"min_x":0,"min_y":0,"max_x":0,"max_y":100})),
            info(json!({"min_x":0,"min_y":0,"max_x":400,"max_y":-1})),
            info(json!({"min_x":0,"min_y":0,"max_x":null,"max_y":100})),
        ] {
            assert!(info_viewport(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn fonts_are_moved_into_their_roles_regardless_of_grant_order() {
        let regular = vec![1, 2];
        let bold = vec![3, 4];
        let addresses = (regular.as_ptr(), bold.as_ptr());
        let (body, heading) = fonts(vec![
            (FONT_BOLD.to_owned(), bold),
            (FONT_REGULAR.to_owned(), regular),
        ])
        .expect("both fonts");
        assert_eq!((body.as_ptr(), heading.as_ptr()), addresses);
        assert_eq!(body, [1, 2]);
        assert_eq!(heading, [3, 4]);
    }

    #[test]
    fn fonts_must_both_be_supplied() {
        let font = |path: &str| (path.to_string(), vec![1, 2, 3]);
        assert!(fonts(vec![font(FONT_REGULAR), font(FONT_BOLD)]).is_ok());
        let err = fonts(vec![font(FONT_REGULAR)]).expect_err("invalid input must be rejected");
        assert!(err.contains(FONT_BOLD), "{err}");
        let err = fonts(vec![font(FONT_BOLD)]).expect_err("invalid input must be rejected");
        assert!(err.contains(FONT_REGULAR), "{err}");
    }
}
