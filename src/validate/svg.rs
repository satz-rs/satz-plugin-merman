//! SvgValidator: streaming check of guest SVG output against the
//! static allowlist.
//!
//! Nothing is expanded: a DOCTYPE, a processing instruction or an entity
//! other than the five predefined ones and numeric character references
//! fails. Resource references must be complete same-document `#id` fragments.
//! Inert URL label text remains data.

use quick_xml::XmlVersion;
use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::name::{NamespaceResolver, ResolveResult};
use quick_xml::reader::Reader;

/// Static SVG elements Merman emits. `feImage` is the one filter primitive
/// left out: it loads an image.
const ELEMENTS: &[&str] = &[
    "svg",
    "g",
    "defs",
    "symbol",
    "use",
    "path",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "text",
    "tspan",
    "textPath",
    "marker",
    "linearGradient",
    "radialGradient",
    "stop",
    "pattern",
    "clipPath",
    "mask",
    "filter",
    "title",
    "desc",
    "style",
    "feBlend",
    "feColorMatrix",
    "feComponentTransfer",
    "feComposite",
    "feConvolveMatrix",
    "feDiffuseLighting",
    "feDisplacementMap",
    "feDistantLight",
    "feDropShadow",
    "feFlood",
    "feFuncA",
    "feFuncB",
    "feFuncG",
    "feFuncR",
    "feGaussianBlur",
    "feMerge",
    "feMergeNode",
    "feMorphology",
    "feOffset",
    "fePointLight",
    "feSpecularLighting",
    "feSpotLight",
    "feTile",
    "feTurbulence",
];

/// Canonical SVG/XLink bindings; the reserved xml namespace is handled separately.
const NAMESPACES: [&str; 2] = ["http://www.w3.org/2000/svg", "http://www.w3.org/1999/xlink"];
const XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";

const PREDEFINED_ENTITIES: [&str; 5] = ["lt", "gt", "amp", "apos", "quot"];

fn unsafe_svg(cause: String) -> String {
    format!("unsafe SVG: {cause}")
}

fn xml_characters(text: &str) -> bool {
    text.chars().all(|c| matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}'))
}

/// Validate reference syntax only where SVG interprets a resource value.
fn bound_to(result: ResolveResult<'_>, expected: &str) -> bool {
    matches!(result, ResolveResult::Bound(namespace) if namespace.0 == expected)
}

fn namespace_uri(name: &str) -> Result<&'static str, String> {
    match name {
        "xmlns" => Ok(NAMESPACES[0]),
        "xmlns:xlink" => Ok(NAMESPACES[1]),
        "xmlns:xml" => Ok(XML_NAMESPACE),
        _ => Err(unsafe_svg(format!("unsupported namespace `{name}`"))),
    }
}

fn check_attributes(
    element: &BytesStart<'_>,
    namespaces: &NamespaceResolver,
) -> Result<(), String> {
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|e| unsafe_svg(format!("malformed attribute: {e}")))?;
        let name = attribute.key.as_ref().to_string();
        if attribute.value.contains('<') {
            return Err(unsafe_svg("raw < in XML attribute".into()));
        }
        let value = attribute
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|e| unsafe_svg(format!("attribute `{name}` has an undefined entity: {e}")))?;
        if !xml_characters(&value) {
            return Err(unsafe_svg("invalid XML attribute character".into()));
        }
        let lower = name.to_ascii_lowercase();
        if lower.starts_with("on") || name == "xml:base" {
            return Err(unsafe_svg(format!(
                "active attribute `{name}` is not allowed"
            )));
        }
        if name == "xmlns" || name.starts_with("xmlns:") {
            let expected = namespace_uri(&name)?;
            if value != expected {
                return Err(unsafe_svg(format!(
                    "namespace `{name}` has a wrong binding"
                )));
            }
        } else if name.contains(':') {
            let expected = match name.as_str() {
                "xlink:href" => NAMESPACES[1],
                "xml:space" | "xml:lang" => XML_NAMESPACE,
                _ => {
                    return Err(unsafe_svg(format!(
                        "unsupported attribute namespace `{name}`"
                    )));
                }
            };
            if !bound_to(namespaces.resolve_attribute(attribute.key).0, expected) {
                return Err(unsafe_svg(format!(
                    "attribute `{name}` has no in-scope namespace binding"
                )));
            }
        }
        if name == "href" || name == "xlink:href" {
            if !super::css::fragment(&value) {
                return Err(unsafe_svg(format!(
                    "`{name}` is not a complete #id fragment"
                )));
            }
        } else if matches!(
            lower.as_str(),
            "style"
                | "fill"
                | "stroke"
                | "filter"
                | "clip-path"
                | "mask"
                | "cursor"
                | "marker"
                | "marker-start"
                | "marker-mid"
                | "marker-end"
        ) {
            check_css(&name, &value)?;
        }
    }
    Ok(())
}

fn check_css(origin: &str, css: &str) -> Result<(), String> {
    super::css::validate(css)
        .map_err(|cause| unsafe_svg(format!("{origin}: {cause}; invalid url( or CSS syntax")))
}

/// A character or predefined entity reference; anything else fails.
fn check_reference(reference: &BytesRef<'_>) -> Result<String, String> {
    let content = reference.xml10_content();
    if PREDEFINED_ENTITIES.contains(&content.as_ref()) {
        return Ok(match content.as_ref() {
            "lt" => "<",
            "gt" => ">",
            "amp" => "&",
            "apos" => "'",
            _ => "\"",
        }
        .to_string());
    }
    match reference.resolve_char_ref() {
        Ok(Some(c)) => Ok(c.to_string()),
        _ => Err(unsafe_svg(format!("entity `&{content};` is not allowed"))),
    }
}

/// Walk state: element stack and the text of an open `<style>`.
#[derive(Default)]
struct Walk {
    depth: usize,
    root_seen: bool,
    style: Option<String>,
    namespaces: NamespaceResolver,
    namespace_scopes: Vec<usize>,
}

impl Walk {
    fn declarations(&mut self, element: &BytesStart<'_>) -> Result<(), String> {
        let mut introduced = BytesStart::new("scope");
        for attribute in element.attributes() {
            let attribute =
                attribute.map_err(|e| unsafe_svg(format!("malformed attribute: {e}")))?;
            let name = attribute.key.as_ref();
            if name != "xmlns" && !name.starts_with("xmlns:") {
                continue;
            }
            let expected = namespace_uri(name)?;
            let value = attribute
                .normalized_value(XmlVersion::Implicit1_0)
                .map_err(|e| {
                    unsafe_svg(format!("namespace `{name}` has an undefined entity: {e}"))
                })?;
            if value != expected {
                return Err(unsafe_svg(format!(
                    "namespace `{name}` has a wrong binding"
                )));
            }
            let resolved = match name {
                "xmlns" => self.namespaces.resolve_element(element.name()).0,
                "xmlns:xlink" => {
                    self.namespaces
                        .resolve_attribute(quick_xml::name::QName("xlink:href"))
                        .0
                }
                _ => {
                    self.namespaces
                        .resolve_attribute(quick_xml::name::QName("xml:lang"))
                        .0
                }
            };
            if !bound_to(resolved, expected) {
                introduced.push_attribute((name, expected));
            }
        }
        if introduced.attributes().next().is_some() {
            // The upstream resolver tracks scope in u16. Push only actual changes
            // to our closed canonical namespace set, rather than document depth.
            // Only default SVG and xlink can introduce bindings; reserved xml
            // is implicit. Redundant declarations cannot alter those bindings.
            // This preserves unrestricted XML depth and upstream name resolution.
            self.namespaces
                .push(&introduced)
                .map_err(|e| unsafe_svg(format!("namespace: {e}")))?;
            self.namespace_scopes.push(self.depth + 1);
        }
        Ok(())
    }

    fn close_namespace_scope(&mut self, depth: usize) {
        if self.namespace_scopes.last() == Some(&depth) {
            self.namespaces.pop();
            self.namespace_scopes.pop();
        }
    }

    fn open(&mut self, element: &BytesStart<'_>) -> Result<(), String> {
        if self.style.is_some() {
            return Err(unsafe_svg("elements inside style are not supported".into()));
        }
        let name = element.name().as_ref().to_string();
        if self.depth == 0 && (self.root_seen || name != "svg") {
            return Err(unsafe_svg(format!(
                "root element must be one `svg`, found `{name}`"
            )));
        }
        self.root_seen = true;
        if !ELEMENTS.contains(&name.as_str()) {
            return Err(unsafe_svg(format!("element `{name}` is not allowed")));
        }
        self.declarations(element)?;
        if !bound_to(
            self.namespaces.resolve_element(element.name()).0,
            NAMESPACES[0],
        ) {
            return Err(unsafe_svg(format!(
                "element `{name}` has no SVG namespace binding"
            )));
        }
        check_attributes(element, &self.namespaces)
    }

    fn empty(&mut self, element: &BytesStart<'_>) -> Result<(), String> {
        self.open(element)?;
        self.close_namespace_scope(self.depth + 1);
        Ok(())
    }

    fn enter(&mut self, element: &BytesStart<'_>) -> Result<(), String> {
        self.open(element)?;
        self.depth += 1;

        if element.name().as_ref() == "style" {
            self.style = Some(String::new());
        }
        Ok(())
    }

    fn leave(&mut self) -> Result<(), String> {
        self.close_namespace_scope(self.depth);
        self.depth -= 1;
        match self.style.take() {
            Some(css) => check_css("<style> element", &css),
            None => Ok(()),
        }
    }

    fn text(&mut self, text: &str) -> Result<(), String> {
        if self.depth == 0 && !text.chars().all(|c| matches!(c, ' ' | '\t' | '\n' | '\r')) {
            return Err(unsafe_svg("text outside SVG root".into()));
        }
        if !xml_characters(text) {
            return Err(unsafe_svg("invalid XML character".into()));
        }
        if let Some(css) = self.style.as_mut() {
            css.push_str(text);
        }
        Ok(())
    }
}

/// Checks complete guest SVG bytes, without structural policy quotas.
pub(crate) fn validate(bytes: &[u8]) -> Result<(), String> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| unsafe_svg(format!("output is not UTF-8 at byte {}", e.valid_up_to())))?;
    let mut reader = Reader::from_str(text);
    reader.config_mut().check_comments = true;
    let mut walk = Walk::default();
    // Supported upstream configuration disables its default binding quota.
    walk.namespaces.set_max_namespace_bindings(usize::MAX);
    let mut first = true;
    loop {
        let event = reader
            .read_event()
            .map_err(|e| unsafe_svg(format!("malformed XML: {e}")))?;
        match event {
            Event::Start(element) => walk.enter(&element)?,
            Event::Empty(element) => walk.empty(&element)?,
            Event::End(_) => walk.leave()?,
            Event::Text(text) => walk.text(&text.xml10_content())?,
            Event::CData(data) => {
                if walk.depth == 0 {
                    return Err(unsafe_svg("CDATA outside SVG root".into()));
                }
                walk.text(&data)?;
            }
            Event::GeneralRef(reference) => {
                if walk.depth == 0 {
                    return Err(unsafe_svg("reference outside SVG root".into()));
                }
                walk.text(&check_reference(&reference)?)?;
            }
            Event::Comment(value) => {
                if !xml_characters(&value) {
                    return Err(unsafe_svg("invalid XML comment character".into()));
                }
            }
            Event::Decl(value) => {
                if !first
                    || value.version().is_err()
                    || value.version().is_ok_and(|v| v.as_ref() != "1.0")
                {
                    return Err(unsafe_svg(
                        "invalid XML declaration position or version".into(),
                    ));
                }
                let declaration = BytesStart::from_content(value.as_ref(), 3);
                let mut last = 0;
                for attribute in declaration.attributes() {
                    let attribute = attribute
                        .map_err(|e| unsafe_svg(format!("malformed XML declaration: {e}")))?;
                    let index = match attribute.key.as_ref() {
                        "version" if attribute.value == "1.0" => 1,
                        "encoding" if attribute.value.eq_ignore_ascii_case("utf-8") => 2,
                        "standalone" if attribute.value == "yes" || attribute.value == "no" => 3,
                        _ => {
                            return Err(unsafe_svg("unsupported XML declaration attribute".into()));
                        }
                    };
                    if index <= last {
                        return Err(unsafe_svg("invalid XML declaration order".into()));
                    }
                    last = index;
                }
            }
            Event::PI(_) => return Err(unsafe_svg("processing instruction is not allowed".into())),
            Event::DocType(_) => return Err(unsafe_svg("DOCTYPE is not allowed".into())),
            Event::Eof => break,
        }
        first = false;
    }
    if !walk.root_seen {
        return Err(unsafe_svg("output has no root `svg` element".into()));
    }
    if walk.depth != 0 {
        return Err(unsafe_svg("malformed XML: unclosed elements".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Merman-shaped flowchart SVG: style, markers, gradients, text labels.
    const MERMAN_LIKE: &str = r##"<svg id="m" width="100%" xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" class="flowchart" style="max-width: 120px; background-color: transparent;" viewBox="0 0 120 80" role="graphics-document document" aria-roledescription="flowchart-v2"><style>#m{font-family:"Noto Sans",sans-serif;font-size:16px;fill:#333;}#m .edge{stroke:url(#grad);}</style><g><marker id="m_arrow" viewBox="0 0 10 10" refX="5" refY="5" markerWidth="8" markerHeight="8" orient="auto"><path d="M 0 0 L 10 5 L 0 10 z" class="arrowMarkerPath"/></marker><defs><linearGradient id="grad"><stop offset="0" stop-color="#fff"/></linearGradient><filter id="f"><feGaussianBlur stdDeviation="2"/><feOffset dx="1"/></filter></defs><g class="nodes"><rect x="1" y="1" width="50" height="30" filter="url(#f)" style="fill:#ECECFF;stroke:#9370DB"/><text x="25" y="20"><tspan>A &amp; B &#65;</tspan></text><use href="#m_arrow" xlink:href="#m_arrow"/></g><title>t</title><desc>d</desc></g></svg>"##;

    fn fails(svg: &str, needle: &str) {
        let cause = validate(svg.as_bytes()).expect_err(svg);
        assert!(cause.contains(needle), "{svg}: {cause} lacks {needle}");
    }

    fn wrap(body: &str) -> String {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 1 1">{body}</svg>"#
        )
    }

    #[test]
    fn merman_shaped_svg_passes() {
        assert_eq!(validate(MERMAN_LIKE.as_bytes()), Ok(()));
        assert_eq!(
            validate(format!("<?xml version=\"1.0\"?>{MERMAN_LIKE}").as_bytes()),
            Ok(())
        );
    }

    #[test]
    fn every_forbidden_element_fails_naming_it() {
        for element in [
            "script",
            "foreignObject",
            "image",
            "feImage",
            "a",
            "iframe",
            "animate",
            "set",
            "animateMotion",
            "animateTransform",
        ] {
            fails(&wrap(&format!("<{element}/>")), &format!("`{element}`"));
            fails(&wrap(&format!("<g><{element}></{element}></g>")), element);
        }
        fails(&wrap("<svg:script/>"), "svg:script");
        fails("<html/>", "root");
    }

    #[test]
    fn event_handler_attributes_fail() {
        fails(&wrap(r#"<rect onclick="x()"/>"#), "onclick");
        fails(&wrap(r#"<rect ONLOAD="x()"/>"#), "ONLOAD");
    }

    #[test]
    fn doctype_processing_instruction_and_custom_entities_fail() {
        fails(
            &format!("<!DOCTYPE svg [<!ENTITY x \"y\">]>{}", wrap("")),
            "DOCTYPE",
        );
        fails(&wrap("<?evil data?>"), "processing instruction");
        fails(&wrap("<text>&x;</text>"), "entity");
        fails(&wrap(r#"<rect class="&x;"/>"#), "entity");
    }

    #[test]
    fn references_must_be_same_document_fragments() {
        for attr in ["href", "xlink:href"] {
            fails(&wrap(&format!(r#"<use {attr}="other.svg#a"/>"#)), attr);
            fails(&wrap(&format!(r#"<use {attr}=" #a"/>"#)), attr);
        }
        fails(&wrap(r#"<rect fill="url(other.svg#g)"/>"#), "url(");
        fails(&wrap(r#"<rect fill="url('x')"/>"#), "url(");
        assert_eq!(
            validate(wrap(r#"<rect fill="url('#g')" mask="url(#m)"/>"#).as_bytes()),
            Ok(())
        );
    }

    #[test]
    fn resource_values_fail_in_any_case_or_spacing() {
        for value in [
            "javascript:alert(1)",
            "JaVaScRiPt:alert(1)",
            "java\tscript:x",
            "java&#10;script:x",
            "&#x6a;avascript:x",
            "data:text/html,x",
            "DATA :x",
            "http://example.com/x",
            "HTTPS://example.com/x",
            "ht tps://example.com",
        ] {
            fails(&wrap(&format!(r#"<use href="{value}"/>"#)), "href");
        }
    }

    #[test]
    fn only_the_two_svg_namespaces_may_name_http() {
        assert_eq!(
            validate(br#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"/>"#),
            Ok(())
        );
        fails(r#"<svg xmlns="http://example.com/ns"/>"#, "xmlns");
        fails(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:h="http://www.w3.org/1999/xhtml"/>"#,
            "xmlns:h",
        );
    }

    #[test]
    fn style_elements_and_attributes_reject_imports_urls_and_expressions() {
        for css in [
            "@import 'x.css';",
            "@IMPORT url(#a);",
            "a{background:url(http://x/y.png)}",
            "a{background:url( 'x.png' )}",
            "a{width:expression(alert(1))}",
        ] {
            fails(&wrap(&format!("<style>{css}</style>")), "style");
            fails(&wrap(&format!("<style><![CDATA[{css}]]></style>")), "style");
            let attr = css.replace('\'', "&apos;");
            fails(&wrap(&format!(r#"<rect style="{attr}"/>"#)), "style");
        }
        assert_eq!(
            validate(wrap("<style>a{fill:url(#g)}</style>").as_bytes()),
            Ok(())
        );
    }

    #[test]
    fn valid_depth_element_count_and_attribute_data_above_retired_limits_pass() {
        let nested =
            |depth: usize| format!("{}{}", "<g>".repeat(depth - 1), "</g>".repeat(depth - 1));
        assert_eq!(validate(wrap(&nested(300)).as_bytes()), Ok(()));
        assert_eq!(validate(wrap(&"<g/>".repeat(1_000_001)).as_bytes()), Ok(()));
        let ok = "a".repeat(65_537);
        assert_eq!(
            validate(wrap(&format!(r#"<rect class="{ok}"/>"#)).as_bytes()),
            Ok(())
        );
    }

    #[test]
    fn valid_output_above_retired_64_mib_passes() {
        let big = wrap(&format!("<text>{}</text>", "a".repeat(67_108_865)));
        assert_eq!(validate(big.as_bytes()), Ok(()));
    }

    #[test]
    fn malformed_or_non_utf8_output_fails() {
        fails(
            r#"<svg xmlns="http://www.w3.org/2000/svg"><g></svg>"#,
            "XML",
        );
        assert!(validate(b"<svg xmlns=\"http://www.w3.org/2000/svg\">\xff</svg>").is_err());
        fails("", "root");
    }

    #[test]
    fn inert_url_labels_and_decoded_safe_css_are_data() {
        for body in [
            r#"<text aria-label="https://example.test">https://example.test/a</text>"#,
            r#"<style>a{fill:u\72l(\23 grad);color:\72 ed;}</style>"#,
            r#"<rect fill="url( '#grad' )"/>"#,
        ] {
            assert_eq!(validate(wrap(body).as_bytes()), Ok(()), "{body}");
        }
    }

    #[test]
    fn encoded_css_and_incomplete_local_fragments_cannot_load_resources() {
        for css in [
            r#"a{fill:u\72l(https://evil.test/x)}"#,
            r#"@\69mport 'https://evil.test/x';"#,
            "a{fill:url(#id https://evil.test/x)}",
            "a{fill:url('#id' 'https://evil.test/x')}",
            "a{fill:url(#id} ",
            "@im/**/port 'x';",
        ] {
            assert!(
                validate(wrap(&format!("<style>{css}</style>")).as_bytes()).is_err(),
                "{css}"
            );
        }
        for reference in ["#a b", "#a)https://evil.test", "#", "#a\n"] {
            assert!(
                validate(wrap(&format!(r#"<use href="{reference}"/>"#)).as_bytes()).is_err(),
                "{reference}"
            );
        }
    }

    #[test]
    fn namespace_bindings_and_document_structure_are_not_just_strings() {
        for text in [
            r#"<svg xmlns="http://www.w3.org/1999/xlink"/>"#,
            r#"<svg xmlns:xlink="http://www.w3.org/2000/svg"/>"#,
            r#"<svg xmlns:other="http://www.w3.org/2000/svg"/>"#,
            r#"text<svg xmlns="http://www.w3.org/2000/svg"/>"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg"/>text"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg"/><?xml version="1.0"?>"#,
        ] {
            assert!(validate(text.as_bytes()).is_err(), "{text}");
        }
    }

    #[test]
    fn malformed_comments_controls_and_late_declarations_fail() {
        for text in [
            "<svg><!-- bad--comment --></svg>",
            "<!--comment--><?xml version=\"1.0\"?><svg/>",
            " \n<?xml version=\"1.0\"?><svg/>",
            "<svg class=\"bad\u{1}character\"/>",
            "<svg class=\"&#1;\"/>",
            "<svg class=\"raw<value\"/>",
            "<svg><!--\u{1}--></svg>",
            "<![CDATA[ ]]><svg/>",
            "&#32;<svg/>",
            "<?xml version=\"1.0\" unexpected=\"x\"?><svg/>",
            "<?xml version=\"1.0\" version=\"1.0\"?><svg/>",
            "<?xml version=\"1.0\" encoding=\"UTF-16\"?><svg/>",
        ] {
            let namespaced = text.replace("<svg", r#"<svg xmlns="http://www.w3.org/2000/svg""#);
            assert!(validate(namespaced.as_bytes()).is_err(), "{text:?}");
        }
    }

    #[test]
    fn standalone_svg_requires_svg_namespace_and_in_scope_attribute_bindings() {
        for text in [
            r##"<svg/>"##,
            r##"<svg><g xmlns="http://www.w3.org/2000/svg"/></svg>"##,
            r##"<svg xmlns="http://www.w3.org/2000/svg"><use xlink:href="#a"/></svg>"##,
            r##"<svg xmlns="http://www.w3.org/2000/svg"><g xmlns:xlink="http://www.w3.org/1999/xlink"><use xlink:href="#a"/></g><use xlink:href="#a"/></svg>"##,
            r##"<svg xmlns="http://www.w3.org/2000/svg"><use xmlns:xlink="http://www.w3.org/1999/xlink" xlink:href="#a"/><use xlink:href="#a"/></svg>"##,
        ] {
            assert!(validate(text.as_bytes()).is_err(), "{text}");
        }
    }

    #[test]
    fn namespace_scope_inheritance_self_declarations_and_attribute_order_are_valid() {
        for text in [
            r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"><g><use xlink:href="#a"/></g><use xlink:href="#b"/></svg>"##,
            r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"><g xmlns:xlink="http://www.w3.org/1999/xlink"><use xlink:href="#a"/></g><use xmlns:xlink="http://www.w3.org/1999/xlink" xlink:href="#b"/><use xlink:href="#c"/></svg>"##,
            r##"<svg xmlns="http://www.w3.org/2000/svg"><g xmlns:xlink="http://www.w3.org/1999/xlink"><use xlink:href="#a"/><g><use xlink:href="#b"/></g></g></svg>"##,
            r##"<svg xmlns="http://www.w3.org/2000/svg"><use xlink:href="#a" xmlns:xlink="http://www.w3.org/1999/xlink"/><g><use xmlns:xlink="http://www.w3.org/1999/xlink" xlink:href="#b"/></g></svg>"##,
            r##"<svg xmlns="http://www.w3.org/2000/sv&#103;" xmlns:xlink="http://www.w3.org/1999/xlin&#107;"><use xlink:href="&#35;a"/><text xml:space="preserve" xml:lang="e&#110;">A &amp; B</text></svg>"##,
            r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xml="http://www.w3.org/XML/1998/namespace"><text xml:lang="en" xml:space="preserve">label</text></svg>"##,
        ] {
            assert_eq!(validate(text.as_bytes()), Ok(()), "{text}");
        }
    }

    #[test]
    fn xml_base_and_rebound_reserved_prefixes_cannot_change_resource_resolution() {
        for text in [
            r##"<svg xmlns="http://www.w3.org/2000/svg" xml:base="https://example.test/"><use href="#a"/></svg>"##,
            r##"<svg xmlns="http://www.w3.org/2000/svg"><g xml:base="../external.svg"><use href="#a"/></g></svg>"##,
            r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xml="https://example.test/"><text xml:lang="en"/></svg>"##,
        ] {
            assert!(validate(text.as_bytes()).is_err(), "{text}");
        }
    }

    #[test]
    fn namespace_validation_does_not_add_a_document_depth_or_binding_quota() {
        let text = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg">{}<use xlink:href="#a" xmlns:xlink="http://www.w3.org/1999/xlink"/>{}</svg>"##,
            r#"<g xmlns="http://www.w3.org/2000/svg">"#.repeat(65_536),
            "</g>".repeat(65_536)
        );
        assert_eq!(validate(text.as_bytes()), Ok(()));
    }
}
