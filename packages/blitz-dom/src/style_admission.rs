//! Inspect author CSS before Stylo discards unsupported declarations. Keep the first refusal per document.

use crate::BaseDocument;
use cssparser::{
    AtRuleParser, CowRcStr, DeclarationParser, ParseError, Parser, ParserState,
    QualifiedRuleParser, RuleBodyItemParser, RuleBodyParser, StyleSheetParser, Token,
};
use std::sync::OnceLock;

const KEYFRAMES: &str = "CSS_KEYFRAMES_REFUSED:write the animation on the timeline in __seek";
const TEXT_STROKE: &str = "STYLE_PROPERTY_REFUSED:use filled text or an outlined SVG path";
const MEDIA_ENVIRONMENT: &str = "CSS_MEDIA_ENVIRONMENT_REFUSED:use width, height, aspect-ratio or orientation: the stage, not the viewer's screen or settings";
const VIEWER: &str = "CSS_VIEWER_SETTING_REFUSED:use explicit colours and color-scheme light: the webview follows the viewer's theme and system colours";
/// The CSS system colours, current and deprecated, and `-webkit-focus-ring-color` (the OS accent on macOS). The
/// webview renderer answers each from the viewer's theme.
pub const SYSTEM_COLOURS: [&str; 43] = [
    "Canvas",
    "CanvasText",
    "LinkText",
    "VisitedText",
    "ActiveText",
    "ButtonFace",
    "ButtonText",
    "ButtonBorder",
    "Field",
    "FieldText",
    "Highlight",
    "HighlightText",
    "SelectedItem",
    "SelectedItemText",
    "Mark",
    "MarkText",
    "GrayText",
    "AccentColor",
    "AccentColorText",
    "ActiveBorder",
    "ActiveCaption",
    "AppWorkspace",
    "Background",
    "ButtonHighlight",
    "ButtonShadow",
    "CaptionText",
    "InactiveBorder",
    "InactiveCaption",
    "InactiveCaptionText",
    "InfoBackground",
    "InfoText",
    "Menu",
    "MenuText",
    "Scrollbar",
    "ThreeDDarkShadow",
    "ThreeDFace",
    "ThreeDHighlight",
    "ThreeDLightShadow",
    "ThreeDShadow",
    "Window",
    "WindowFrame",
    "WindowText",
    "-webkit-focus-ring-color",
];
/// Properties whose values are names or text, where a system colour's word is not a colour.
const NAME_PROPERTIES: [&str; 31] = [
    "font-family",
    "font",
    "animation-name",
    "animation",
    "grid-area",
    "grid-template-areas",
    "grid-row",
    "grid-column",
    "grid-row-start",
    "grid-row-end",
    "grid-column-start",
    "grid-column-end",
    "counter-reset",
    "counter-increment",
    "counter-set",
    "list-style-type",
    "list-style",
    "view-transition-name",
    "view-transition-class",
    "container-name",
    "container",
    "anchor-name",
    "position-anchor",
    "transition-property",
    "transition",
    "will-change",
    "page",
    "timeline-scope",
    "scroll-timeline-name",
    "view-timeline-name",
    "animation-timeline",
];
const MEDIA_ATTRIBUTE: &str =
    "CSS_MEDIA_ATTRIBUTE_REFUSED:use no media attribute, all or screen; put conditions in @media";

#[derive(Clone, Copy)]
pub enum StyleInput {
    Sheet,
    Declarations,
    Property,
    /// The `media` attribute of a style element or a style sheet link: a stage media query list, and, because
    /// Blitz draws the sheet whatever the attribute says, one that means "always" on a screen.
    MediaList,
}

#[derive(Default)]
pub(crate) struct StyleAdmission(OnceLock<&'static str>);

impl BaseDocument {
    pub fn script_style_refusal(&self) -> Option<&'static str> {
        self.font_stylesheets.author_styles.0.get().copied()
    }

    pub fn admit_script_style(&self, input: StyleInput, text: &str) -> Result<(), &'static str> {
        self.font_stylesheets.author_styles.check(input, text)
    }
}

impl StyleAdmission {
    /// Both network stylesheet paths pass no protocol or environment encoding to Stylo.
    pub(crate) fn check_bytes(&self, bytes: &[u8]) {
        let encoding = cssparser::stylesheet_encoding::<CssEncoding>(bytes, None, None);
        let (css, _, _) = encoding.decode(bytes);
        let _ = self.check(StyleInput::Sheet, &css);
    }

    pub(crate) fn check(&self, input: StyleInput, text: &str) -> Result<(), &'static str> {
        let refusal = match input {
            StyleInput::Property => stroke(text),
            StyleInput::Sheet => StyleSheetParser::new(&mut Parser::new(text), &mut Rules)
                .filter_map(Result::ok)
                .flatten()
                .next(),
            StyleInput::Declarations => body(&mut Parser::new(text)),
            StyleInput::MediaList => {
                let media = text.trim_ascii();
                if !stage_media(&mut Parser::new(media), true) {
                    Some(MEDIA_ENVIRONMENT)
                } else if media.is_empty()
                    || media.eq_ignore_ascii_case("all")
                    || media.eq_ignore_ascii_case("screen")
                {
                    None
                } else {
                    Some(MEDIA_ATTRIBUTE)
                }
            }
        };
        match refusal {
            Some(reason) => Err(*self.0.get_or_init(|| reason)),
            None => Ok(()),
        }
    }
}

struct CssEncoding;
impl cssparser::EncodingSupport for CssEncoding {
    type Encoding = &'static encoding_rs::Encoding;
    fn from_label(label: &[u8]) -> Option<Self::Encoding> {
        encoding_rs::Encoding::for_label(label)
    }
    fn utf8() -> Self::Encoding {
        encoding_rs::UTF_8
    }
    fn is_utf16_be_or_le(value: &Self::Encoding) -> bool {
        *value == encoding_rs::UTF_16LE || *value == encoding_rs::UTF_16BE
    }
}

fn stroke(name: &str) -> Option<&'static str> {
    [
        "-webkit-text-stroke",
        "-webkit-text-stroke-width",
        "-webkit-text-stroke-color",
    ]
    .iter()
    .any(|p| name.eq_ignore_ascii_case(p))
    .then_some(TEXT_STROKE)
}

/// A `color-scheme` value the viewer cannot change (S6 addendum 9): `normal`, `light` or `only light`. Anything
/// that includes `dark` follows the viewer's theme in the webview renderer. Also the content of
/// `<meta name=color-scheme>`, which the embedder checks with this same rule.
pub fn admits_color_scheme(value: &str) -> bool {
    let words: Vec<String> = value
        .split_ascii_whitespace()
        .map(str::to_ascii_lowercase)
        .collect();
    matches!(
        words
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .as_slice(),
        [] | ["normal"] | ["light"] | ["only", "light"] | ["light", "only"]
    )
}

fn system_colour(word: &str) -> bool {
    SYSTEM_COLOURS
        .iter()
        .any(|colour| word.eq_ignore_ascii_case(colour))
}

/// A declaration value that reads the viewer's theme (S6 addendum 9): `light-dark()`, or a system colour outside
/// a property of names, at any depth.
fn reads_viewer(input: &mut Parser, names: bool) -> bool {
    let mut found = false;
    while let Ok(token) = input.next() {
        match token.clone() {
            Token::Ident(word) => found |= !names && system_colour(&word),
            Token::Function(name) if name.eq_ignore_ascii_case("light-dark") => found = true,
            Token::Function(_) | Token::ParenthesisBlock | Token::SquareBracketBlock => {
                found |= input
                    .parse_nested_block(|block| Ok::<_, ParseError<()>>(reads_viewer(block, names)))
                    .unwrap_or(false);
            }
            _ => {}
        }
    }
    found
}

/// Whether a colour value outside CSS reads the viewer's theme, with the declaration rule's own tokens: for the
/// embedder's colour attributes (`fill`, `stroke`, `bgcolor` ...), where `light-dark(...)`, `color-mix(in srgb,
/// Canvas 50%, red)`, `rgb(from Canvas r g b)` or a paint fallback `url(#g) Canvas` hide a system colour.
#[cfg(feature = "ahcut")]
pub fn reads_viewer_value(value: &str) -> bool {
    reads_viewer(&mut Parser::new(value), false)
}

/// A media query list that reads only the stage (S6 addendum 7): the types `all`, `screen` and `print`; the features
/// `width`, `height`, `aspect-ratio` and `orientation` with their `min-`/`max-` forms and ranges; and `not`, `only`,
/// `and`, `or` and commas. Anything else (preferences, the screen, input, unknown features) follows the viewer in
/// the webview renderer.
fn stage_media(input: &mut Parser, top: bool) -> bool {
    while let Ok(token) = input.next() {
        let admitted = match token.clone() {
            Token::Ident(name) => {
                let name = name.to_ascii_lowercase();
                matches!(name.as_str(), "not" | "and" | "or")
                    || if top {
                        matches!(name.as_str(), "all" | "screen" | "print" | "only")
                    } else {
                        stage_feature(&name) || matches!(name.as_str(), "portrait" | "landscape")
                    }
            }
            Token::Comma => top,
            Token::ParenthesisBlock => input
                .parse_nested_block(|block| Ok::<_, ParseError<()>>(stage_media(block, false)))
                .unwrap_or(false),
            Token::Function(name) if !top && name.eq_ignore_ascii_case("calc") => input
                .parse_nested_block(|block| Ok::<_, ParseError<()>>(stage_media(block, false)))
                .unwrap_or(false),
            Token::Colon
            | Token::Delim(_)
            | Token::Number { .. }
            | Token::Dimension { .. }
            | Token::Percentage { .. } => !top,
            _ => false,
        };
        if !admitted {
            return false;
        }
    }
    true
}

fn stage_feature(name: &str) -> bool {
    let name = name
        .strip_prefix("min-")
        .or_else(|| name.strip_prefix("max-"))
        .unwrap_or(name);
    matches!(name, "width" | "height" | "aspect-ratio" | "orientation")
}

/// An `@import` prelude: the URL, then an optional `layer` and `supports()`, then a media query list.
fn import_reads_stage(input: &mut Parser) -> bool {
    let _ = input.next();
    loop {
        let state = input.state();
        match input.next().cloned() {
            Ok(Token::Ident(name)) if name.eq_ignore_ascii_case("layer") => {}
            Ok(Token::Function(name))
                if name.eq_ignore_ascii_case("layer") || name.eq_ignore_ascii_case("supports") => {}
            _ => {
                input.reset(&state);
                break;
            }
        }
    }
    stage_media(input, true)
}

#[derive(Clone, Copy)]
enum Prelude {
    Keyframes,
    Environment,
    Other,
}

struct Rules;
type Refusal = Option<&'static str>;
type Parsed<T> = Result<T, ParseError<()>>;

fn body(input: &mut Parser) -> Refusal {
    RuleBodyParser::new(input, &mut Rules)
        .filter_map(Result::ok)
        .flatten()
        .next()
}

fn skip(input: &mut Parser) {
    while input.next().is_ok() {}
}

impl<'i> AtRuleParser<'i> for Rules {
    type Prelude = Prelude;
    type AtRule = Refusal;
    type Error = ();
    fn parse_prelude(&mut self, name: CowRcStr<'i>, input: &mut Parser<'i>) -> Parsed<Prelude> {
        let prelude = if name.eq_ignore_ascii_case("keyframes")
            || name.eq_ignore_ascii_case("-webkit-keyframes")
        {
            Prelude::Keyframes
        } else if (name.eq_ignore_ascii_case("media") && !stage_media(input, true))
            || (name.eq_ignore_ascii_case("import") && !import_reads_stage(input))
        {
            Prelude::Environment
        } else {
            Prelude::Other
        };
        skip(input);
        Ok(prelude)
    }
    fn parse_block(
        &mut self,
        prelude: Prelude,
        _: &ParserState,
        input: &mut Parser<'i>,
    ) -> Parsed<Refusal> {
        let result = match prelude {
            Prelude::Keyframes => Some(KEYFRAMES),
            Prelude::Environment => Some(MEDIA_ENVIRONMENT),
            Prelude::Other => body(input),
        };
        skip(input);
        Ok(result)
    }
    /// A statement such as `@import url(a.css) (prefers-color-scheme: dark);`.
    fn rule_without_block(&mut self, prelude: Prelude, _: &ParserState) -> Result<Refusal, ()> {
        Ok(matches!(prelude, Prelude::Environment).then_some(MEDIA_ENVIRONMENT))
    }
}

impl<'i> QualifiedRuleParser<'i> for Rules {
    type Prelude = ();
    type QualifiedRule = Refusal;
    type Error = ();
    fn parse_prelude(&mut self, input: &mut Parser<'i>) -> Parsed<()> {
        skip(input);
        Ok(())
    }
    fn parse_block(&mut self, _: (), _: &ParserState, input: &mut Parser<'i>) -> Parsed<Refusal> {
        let result = body(input);
        skip(input);
        Ok(result)
    }
}

impl<'i> DeclarationParser<'i> for Rules {
    type Declaration = Refusal;
    type Error = ();
    fn parse_value(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i>,
        _: &ParserState,
    ) -> Parsed<Refusal> {
        // An identifier followed by a colon can also start a nested selector, e.g. a:hover{}.
        // A custom property can contain arbitrary blocks; its tokens are values, never rules.
        let names = NAME_PROPERTIES.iter().any(|p| name.eq_ignore_ascii_case(p));
        let mut viewer = false;
        let mut value = String::new();
        let mut bang = false;
        while let Ok(token) = input.next() {
            match token.clone() {
                Token::CurlyBracketBlock if !name.starts_with("--") => {
                    return Err(ParseError::unexpected_token());
                }
                Token::Ident(word) if bang && word.eq_ignore_ascii_case("important") => {}
                Token::Ident(word) => {
                    viewer |= !names && system_colour(&word);
                    value.push_str(&word);
                    value.push(' ');
                }
                Token::Function(function) if function.eq_ignore_ascii_case("light-dark") => {
                    viewer = true
                }
                Token::Function(_) | Token::ParenthesisBlock | Token::SquareBracketBlock => {
                    viewer |= input
                        .parse_nested_block(|block| {
                            Ok::<_, ParseError<()>>(reads_viewer(block, names))
                        })
                        .unwrap_or(false);
                    value.push_str("? ");
                }
                Token::Delim('!') => bang = true,
                _ => value.push_str("? "),
            }
        }
        viewer |= name.eq_ignore_ascii_case("color-scheme") && !admits_color_scheme(&value);
        Ok(stroke(&name).or(viewer.then_some(VIEWER)))
    }
}

impl<'i> RuleBodyItemParser<'i, Refusal, ()> for Rules {
    fn parse_declarations(&self) -> bool {
        true
    }
    fn parse_qualified(&self) -> bool {
        true
    }
}
