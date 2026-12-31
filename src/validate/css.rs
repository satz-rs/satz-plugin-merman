//! Static CSS resource validation. Tokens decode CSS escapes before inspection.

use cssparser::{ParseError, Parser, ParserInput, Token};

/// A complete supported same-document reference, with no URL or token tail.
pub(crate) fn fragment(value: &str) -> bool {
    value.strip_prefix('#').is_some_and(|id| {
        !id.is_empty()
            && id.chars().all(|c| {
                !c.is_whitespace()
                    && !c.is_control()
                    && !matches!(c, '#' | '(' | ')' | '\'' | '"' | '<' | '>' | '\\')
            })
    })
}

/// Validate all tokens, including nested blocks, without a work/depth quota.
pub(crate) fn validate(css: &str) -> Result<(), String> {
    let mut input = ParserInput::new(css);
    let mut parser = Parser::new(&mut input);
    tokens(&mut parser).map_err(|error| {
        format!(
            "unsupported or unsafe CSS resource syntax at {}:{} ({:?})",
            error.location.line + 1,
            error.location.column,
            error.kind
        )
    })
}

fn tokens<'i>(parser: &mut Parser<'i, '_>) -> Result<(), ParseError<'i, String>> {
    while !parser.is_exhausted() {
        let start = parser.position();
        let token = parser.next()?.clone();
        match token {
            Token::UnquotedUrl(ref value)
                if fragment(value) && parser.slice_from(start).ends_with(')') => {}
            Token::UnquotedUrl(_)
            | Token::BadUrl(_)
            | Token::BadString(_)
            | Token::AtKeyword(_)
            | Token::CloseParenthesis
            | Token::CloseSquareBracket
            | Token::CloseCurlyBracket => {
                return Err(parser.new_custom_error(format!("forbidden CSS token {token:?}")));
            }
            Token::Ident(ref name)
                if name.eq_ignore_ascii_case("behavior")
                    || name.eq_ignore_ascii_case("-moz-binding") =>
            {
                return Err(parser.new_custom_error("active CSS property".to_string()));
            }
            Token::Function(ref name) if name.eq_ignore_ascii_case("url") => {
                parser.parse_nested_block(|inner| {
                    let value = inner.expect_string_cloned()?;
                    if !fragment(&value) {
                        return Err(
                            inner.new_custom_error("URL is not a local fragment".to_string())
                        );
                    }
                    inner.expect_exhausted()?;
                    Ok(())
                })?;
                if !parser.slice_from(start).ends_with(')') {
                    return Err(parser.new_custom_error("unterminated URL".to_string()));
                }
            }
            Token::Function(ref name) => {
                let allowed = [
                    "rgb",
                    "rgba",
                    "hsl",
                    "hsla",
                    "hwb",
                    "lab",
                    "lch",
                    "oklab",
                    "oklch",
                    "color",
                    "calc",
                    "min",
                    "max",
                    "clamp",
                    "var",
                    "matrix",
                    "matrix3d",
                    "drop-shadow",
                    "blur",
                    "brightness",
                    "contrast",
                    "grayscale",
                    "hue-rotate",
                    "invert",
                    "opacity",
                    "saturate",
                    "sepia",
                    "not",
                    "is",
                    "where",
                    "has",
                    "nth-child",
                    "nth-last-child",
                    "nth-of-type",
                    "nth-last-of-type",
                    "lang",
                    "translate",
                    "translatex",
                    "translatey",
                    "translate3d",
                    "scale",
                    "scalex",
                    "scaley",
                    "rotate",
                    "skew",
                    "skewx",
                    "skewy",
                ];
                if !allowed
                    .iter()
                    .any(|allowed| name.eq_ignore_ascii_case(allowed))
                {
                    return Err(parser.new_custom_error(format!("unsupported CSS function {name}")));
                }
                parser.parse_nested_block(tokens)?;
                if !parser.slice_from(start).ends_with(')') {
                    return Err(parser.new_custom_error("unterminated CSS function".to_string()));
                }
            }
            Token::ParenthesisBlock | Token::SquareBracketBlock | Token::CurlyBracketBlock => {
                let close = match token {
                    Token::ParenthesisBlock => ')',
                    Token::SquareBracketBlock => ']',
                    _ => '}',
                };
                parser.parse_nested_block(tokens)?;
                if !parser.slice_from(start).ends_with(close) {
                    return Err(parser.new_custom_error("unterminated CSS block".to_string()));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_urls_and_escaped_tokens_pass() {
        for value in [
            "a{fill:url(#a)}",
            "a{fill:u\\72l(\\23 a)}",
            "fill:url( '#a' )",
        ] {
            assert!(validate(value).is_ok(), "{value}");
        }
    }

    #[test]
    fn strings_and_normal_presentation_are_data() {
        assert!(validate("a{font-family:'https://example.test';fill:rgb(1,2,3)}").is_ok());
        assert!(validate("a{color:\\72 ed;opacity:calc(1 - 0.2)}").is_ok());
    }

    #[test]
    fn external_url_tokens_are_denied() {
        for value in [
            "url(https://a)",
            "u\\72l('data:image/png,x')",
            "url(file:///x)",
        ] {
            assert!(validate(value).is_err(), "{value}");
        }
    }

    #[test]
    fn imports_and_active_functions_are_denied() {
        for value in [
            "@\\69mport 'x';",
            "@im/**/port 'x'",
            "a{width:expression(1)}",
            "a{fill:image('x')}",
        ] {
            assert!(validate(value).is_err(), "{value}");
        }
    }

    #[test]
    fn a_local_prefix_does_not_authorize_a_tail() {
        for value in [
            "url(#a https://x)",
            "url('#a' 'https://x')",
            "url(#a)b{fill:url(x)}",
            "url(#a",
            "url('#a'",
            "a{fill:url(#a)",
        ] {
            assert!(validate(value).is_err(), "{value}");
        }
    }

    #[test]
    fn fragments_are_complete_and_nonempty() {
        assert!(fragment("#valid-id"));
        for value in ["#", "#a b", "#a)http://x", " #a", "#a\n"] {
            assert!(!fragment(value), "{value:?}");
        }
    }
}
