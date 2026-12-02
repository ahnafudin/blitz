//! With `ahcut`: CSSOM View's `offsetParent` for an absolute box, the moves that frozen style sheets admit
//! and refuse, the `src` property as the `src` attribute, and the device-* media and autofocus refusals.
#![cfg(feature = "ahcut")]

use blitz_dom::{Document, DocumentConfig};
use blitz_traits::net::{NetHandler, NetProvider, Request};
use blitz_traits::shell::{ColorScheme, Viewport};
use blitz_vibey_script::ScriptDocument;
use std::sync::{Arc, Mutex};

const HEAD_SHEET: &str =
    "#free,#held{position:absolute}#wrap{position:relative}#hidden{display:none}";

#[test]
fn geometry_reads_and_a_tween_rebuild_can_reuse_the_rendered_svg_allowance() {
    let budget = blitz_dom::SvgImageBudget::new(
        blitz_dom::SvgImageLimits {
            source_bytes: 4096,
            raster_pixels: 16,
            raster_edge: 4,
            nesting: 2,
        },
        5,
    );
    // A 1x1 PNG uses four RGBA bytes, more than half the remaining allowance.
    let html = r#"<!doctype html><svg style="display:block" width="32" height="16" xmlns="http://www.w3.org/2000/svg"><rect id="outer" width="3" height="2"/><svg width="16" height="16"><image width="4" height="4" href="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+j6B8AAAAASUVORK5CYII="/><rect id="box" width="4" height="4"/></svg></svg>"#;
    let mut doc = ScriptDocument::from_html(
        html,
        DocumentConfig {
            viewport: Some(Viewport::new(128, 64, 1.0, ColorScheme::Light)),
            svg_image_budget: Some(budget.clone()),
            ..DocumentConfig::default()
        },
    );
    doc.execute_scripts();
    doc.eval(
        "const outer = document.getElementById('outer'), box = document.getElementById('box')",
    );
    assert_eq!(observe(&mut doc, "outer.getBBox().width"), "3");
    assert_eq!(observe(&mut doc, "box.getBBox().width"), "4");
    doc.eval("box.setAttribute('width', '6')");
    assert_eq!(observe(&mut doc, "box.getBBox().width"), "6");
    assert_eq!(observe(&mut doc, "box.getCTM().a"), "1");
    doc.eval("box.setAttribute('width', '8')");
    doc.inner_mut().resolve(0.0);
    assert_eq!(budget.refusal(), None);
}

#[test]
fn nested_svg_geometry_uses_its_viewport_and_excludes_transforms_above_it() {
    let mut doc = ScriptDocument::from_html(
        r#"<!doctype html><svg style="display:block" width="80" height="40" viewBox="0 0 40 20">
        <g transform="scale(3)"><svg x="3" y="2" width="50%" height="50%" viewBox="0 0 10 5">
        <g transform="translate(1 1)"><rect id="box" width="30%" height="2"/></g>
        </svg></g></svg>"#,
        DocumentConfig {
            viewport: Some(Viewport::new(128, 64, 1.0, ColorScheme::Light)),
            ..DocumentConfig::default()
        },
    );
    doc.execute_scripts();
    assert_eq!(
        observe(&mut doc, "document.getElementById('box').getBBox().width"),
        "3"
    );
    assert_eq!(
        observe(
            &mut doc,
            "(() => { const m = document.getElementById('box').getCTM(); return [m.a,m.d,m.e,m.f] })()"
        ),
        "[2,2,5,4]"
    );
}

#[test]
fn a_nested_svg_viewport_itself_returns_a_tagged_geometry_refusal() {
    let mut doc = ScriptDocument::from_html(
        r#"<!doctype html><svg width="32" height="16"><svg id="inside" width="16" height="8"><rect width="2" height="2"/></svg></svg>"#,
        DocumentConfig {
            viewport: Some(Viewport::new(128, 64, 1.0, ColorScheme::Light)),
            ..DocumentConfig::default()
        },
    );
    doc.execute_scripts();
    let expected =
        "SVG_NESTED_VIEWPORT_GEOMETRY_REFUSED:query a child graphic or the outer SVG element";
    for method in ["getBBox", "getCTM"] {
        doc.eval(&format!("document.getElementById('inside').{method}()"));
        let errors = doc.take_uncaught_errors();
        assert_eq!(errors.len(), 1, "{method}");
        assert_eq!(errors[0].refusal.as_deref(), Some(expected), "{method}");
        assert!(errors[0].message.contains(expected), "{method}");
    }
}

#[test]
fn checked_style_ingress_preserves_the_first_refusal_even_after_script_catches_it() {
    const MOTION: &str = "CSS_KEYFRAMES_REFUSED:write the animation on the timeline in __seek";
    const STROKE: &str = "STYLE_PROPERTY_REFUSED:use filled text or an outlined SVG path";
    for (sheet, inline, write, expected) in [
        (
            "@media print{@supports(display:grid){@\\6b eyframes unused{to{opacity:1}}}}",
            "",
            "",
            Some(MOTION),
        ),
        (
            "@-webkit-keyframes unused{from{opacity:0}}",
            "",
            "",
            Some(MOTION),
        ),
        (
            "a:hover{-WEBKIT-TEXT-STROKE-COLOR:blue}",
            "",
            "",
            Some(STROKE),
        ),
        ("", "-webkit-text-stroke:1px red", "", Some(STROKE)),
        (
            "",
            "",
            "el.style.webkitTextStrokeWidth='1px';el.style.cssText='color:red'",
            Some(STROKE),
        ),
        (
            "",
            "",
            "el.style.setProperty('-webkit-text-stroke','1px red')",
            Some(STROKE),
        ),
        (
            "",
            "",
            "el.style.cssText='-webkit-text-stroke-color:blue'",
            Some(STROKE),
        ),
        (
            "p{color:blue}",
            "",
            "document.styleSheets[0].cssRules[0].style.webkitTextStrokeWidth='2px'",
            Some(STROKE),
        ),
        (
            "p{color:blue}",
            "",
            "document.styleSheets[0].insertRule('@keyframes unused{}',0)",
            Some(MOTION),
        ),
        (
            "@keyframes unused{}",
            "",
            "el.style.webkitTextStroke='1px red'",
            Some(MOTION),
        ),
        (
            "/* @keyframes fake {} */ p{content:'-webkit-text-stroke:1px';--shape:{ @keyframes fake{} };color:blue}",
            "",
            "el.style.color='navy'",
            None,
        ),
    ] {
        let page =
            format!("<!doctype html><style>{sheet}</style><p id='el' style='{inline}'>text</p>");
        let mut doc = ScriptDocument::from_html(&page, DocumentConfig::default());
        doc.execute_scripts();
        doc.eval(&format!(
            "const el=document.getElementById('el');try{{{write}}}catch(e){{}}"
        ));
        assert_eq!(
            doc.inner().script_style_refusal(),
            expected,
            "sheet={sheet}, inline={inline}, write={write}"
        );
    }
}

const MEDIA_ENVIRONMENT: &str = "CSS_MEDIA_ENVIRONMENT_REFUSED:use width, height, aspect-ratio or orientation: the stage, not the viewer's screen or settings";
const MEDIA_ATTRIBUTE: &str =
    "CSS_MEDIA_ATTRIBUTE_REFUSED:use no media attribute, all or screen; put conditions in @media";

/// A media query may read only the stage: the webview renderer answers preferences, the screen and input from the
/// viewer. Refused at any depth and in an `@import`; the stage features, `print` and the logic stay admitted.
#[test]
fn only_stage_media_queries_are_admitted() {
    for (head, write, expected) in [
        (
            "<style>@media (prefers-color-scheme: dark){p{color:red}}</style>",
            "",
            Some(MEDIA_ENVIRONMENT),
        ),
        (
            "<style>@media (hover: hover){p{color:red}}</style>",
            "",
            Some(MEDIA_ENVIRONMENT),
        ),
        (
            "<style>@media (min-resolution: 2dppx){p{color:red}}</style>",
            "",
            Some(MEDIA_ENVIRONMENT),
        ),
        (
            "<style>@media (device-width: 100px){p{color:red}}</style>",
            "",
            Some(MEDIA_ENVIRONMENT),
        ),
        (
            "<style>@media screen and (MIN-DEVICE-ASPECT-RATIO: 1/1){p{color:red}}</style>",
            "",
            Some(MEDIA_ENVIRONMENT),
        ),
        (
            "<style>@supports (display:grid){@layer a{@media (any-pointer: fine){p{color:red}}}}</style>",
            "",
            Some(MEDIA_ENVIRONMENT),
        ),
        (
            "<style>@media (\\64 evice-width: 1px){p{color:red}}</style>",
            "",
            Some(MEDIA_ENVIRONMENT),
        ),
        (
            "<style>p{@media (color){color:red}}</style>",
            "",
            Some(MEDIA_ENVIRONMENT),
        ),
        (
            "<style>@media tv{p{color:red}}</style>",
            "",
            Some(MEDIA_ENVIRONMENT),
        ),
        (
            "<style>@media (unknown-feature){p{color:red}}</style>",
            "",
            Some(MEDIA_ENVIRONMENT),
        ),
        (
            "<style>@media (width: env(safe-area-inset-left)){p{color:red}}</style>",
            "",
            Some(MEDIA_ENVIRONMENT),
        ),
        (
            "<style>@import url(a.css) (prefers-reduced-motion: reduce);</style>",
            "",
            Some(MEDIA_ENVIRONMENT),
        ),
        (
            "<style>@media (min-width: 100px) and (max-height: 50px), print{p{color:red}} @media screen and (orientation: landscape){p{color:red}} @media not all and (aspect-ratio: 16/9){p{color:red}} @media (400px <= width <= 700px){p{color:red}} @media only screen and (width: calc(100px + 1em)){p{color:red}}</style>",
            "",
            None,
        ),
        (
            "<style>@import url(a.css) layer(x) supports(display: grid) screen; .prefers-color-scheme{--x: hover} /* @media (hover) */</style>",
            "",
            None,
        ),
    ] {
        let page = format!("<!doctype html><head>{head}</head><p id='el'>text</p>");
        let mut doc = ScriptDocument::from_html(&page, DocumentConfig::default());
        doc.execute_scripts();
        doc.eval(&format!("try{{{write}}}catch(e){{}}"));
        assert_eq!(
            doc.inner().script_style_refusal(),
            expected,
            "head={head}, write={write}"
        );
    }
}

/// Blitz draws a style sheet whatever its owner's `media` says, so the attribute must be a stage media query list
/// that means "always" on a screen: absent, empty, `all` or `screen`. On a style element and a style sheet link,
/// in the markup and when a script sets it.
#[test]
fn a_media_attribute_other_than_all_or_screen_is_refused() {
    for (head, write, expected) in [
        (
            "<style media='print'>p{color:red}</style>",
            "",
            Some(MEDIA_ATTRIBUTE),
        ),
        (
            "<style media='(min-width: 1px)'>p{color:red}</style>",
            "",
            Some(MEDIA_ATTRIBUTE),
        ),
        (
            "<style media='(prefers-color-scheme: dark)'>p{color:red}</style>",
            "",
            Some(MEDIA_ENVIRONMENT),
        ),
        (
            "<link rel='stylesheet' href='a.css' media='print'>",
            "",
            Some(MEDIA_ATTRIBUTE),
        ),
        (
            "<link rel='stylesheet' href='a.css' media='(device-width: 1px)'>",
            "",
            Some(MEDIA_ENVIRONMENT),
        ),
        (
            "",
            "const s=document.createElement('style');s.setAttribute('media','screen and (device-height: 1px)')",
            Some(MEDIA_ENVIRONMENT),
        ),
        ("<style media=' Screen '>p{color:red}</style>", "", None),
        ("<style media='ALL'>p{color:red}</style>", "", None),
        ("<style media=''>p{color:red}</style>", "", None),
        ("<style>p{color:red}</style>", "", None),
        (
            "<link rel='stylesheet' href='a.css' media='screen'>",
            "",
            None,
        ),
        ("<link rel='icon' href='a.png' media='print'>", "", None),
    ] {
        let page = format!("<!doctype html><head>{head}</head><p id='el'>text</p>");
        let mut doc = ScriptDocument::from_html(&page, DocumentConfig::default());
        doc.execute_scripts();
        doc.eval(&format!("try{{{write}}}catch(e){{}}"));
        assert_eq!(
            doc.inner().script_style_refusal(),
            expected,
            "head={head}, write={write}"
        );
    }
}

/// The webview renderer answers `light-dark()`, `color-scheme` with `dark` and every system colour from the viewer's
/// theme, so each is refused in a sheet, a style attribute and a script's inline style write; `color-scheme`
/// `normal`, `light` and `only light`, a system colour's word in a name, and plain colours stay admitted.
#[test]
fn viewer_settings_outside_media_queries_are_refused() {
    const VIEWER: &str = "CSS_VIEWER_SETTING_REFUSED:use explicit colours and color-scheme light: the webview follows the viewer's theme and system colours";
    for (head, inline, write, expected) in [
        (
            "<style>p{color:light-dark(red, blue)}</style>",
            "",
            "",
            Some(VIEWER),
        ),
        (
            "<style>:root{color-scheme: light dark}</style>",
            "",
            "",
            Some(VIEWER),
        ),
        (
            "<style>:root{color-scheme: only dark}</style>",
            "",
            "",
            Some(VIEWER),
        ),
        ("<style>p{color:Canvas}</style>", "", "", Some(VIEWER)),
        (
            "<style>p{background:linear-gradient(HIGHLIGHT, red)}</style>",
            "",
            "",
            Some(VIEWER),
        ),
        (
            "<style>p{border:1px solid buttontext}</style>",
            "",
            "",
            Some(VIEWER),
        ),
        (
            "<style>p{--accent: AccentColor}</style>",
            "",
            "",
            Some(VIEWER),
        ),
        (
            "<style>@media (width > 1px){p{outline-color:Mark}}</style>",
            "",
            "",
            Some(VIEWER),
        ),
        (
            "<style>p{outline-color:-webkit-focus-ring-color}</style>",
            "",
            "",
            Some(VIEWER),
        ),
        ("", "color:CanvasText", "", Some(VIEWER)),
        ("", "", "el.style.color='GrayText'", Some(VIEWER)),
        (
            "",
            "",
            "el.style.setProperty('background', 'light-dark(#fff, #000)')",
            Some(VIEWER),
        ),
        (
            "<style>:root{color-scheme: light} p{color-scheme: only light !IMPORTANT} div{color-scheme: normal} p{color:red;background:#123;font-family:Menu;animation-name:Highlight}</style>",
            "",
            "el.style.color='rgb(1, 2, 3)'",
            None,
        ),
    ] {
        let page =
            format!("<!doctype html><head>{head}</head><p id='el' style='{inline}'>text</p>");
        let mut doc = ScriptDocument::from_html(&page, DocumentConfig::default());
        doc.execute_scripts();
        doc.eval(&format!(
            "const el=document.getElementById('el');try{{{write}}}catch(e){{}}"
        ));
        assert_eq!(
            doc.inner().script_style_refusal(),
            expected,
            "head={head}, inline={inline}, write={write}"
        );
    }
    // The embedder's colour attributes go through the same tokens.
    for (value, viewer) in [
        ("Canvas", true),
        ("light-dark(red, blue)", true),
        ("color-mix(in srgb, Canvas 50%, red)", true),
        ("rgb(from Canvas r g b)", true),
        ("url(#g) Canvas", true),
        ("-WEBKIT-FOCUS-RING-COLOR", true),
        ("#123456", false),
        ("url(#Canvas)", false),
        ("rebeccapurple", false),
    ] {
        assert_eq!(blitz_dom::reads_viewer_value(value), viewer, "{value}");
    }
    for (value, admitted) in [
        ("normal", true),
        (" Light ", true),
        ("only light", true),
        ("light only", true),
        ("", true),
        ("dark", false),
        ("light dark", false),
        ("only dark", false),
    ] {
        assert_eq!(blitz_dom::admits_color_scheme(value), admitted, "{value}");
    }
}

/// A browser focuses an `autofocus` element when it is mounted. A frame must not depend on focus, so the document
/// keeps the refusal instead, focuses nothing and queues no event: a focus handler that would remove its element and
/// leave a mark never runs.
#[test]
fn an_autofocus_element_is_refused_and_never_focused() {
    const FOCUS: &str = "FOCUS_API_REFUSED:toggle a class in __seek instead of moving focus";
    let mut parsed = ScriptDocument::from_html(
        "<!doctype html><body><div id='a' tabindex='0' autofocus></div></body>",
        DocumentConfig::default(),
    );
    parsed.execute_scripts();
    let _ = parsed.poll(None);
    assert_eq!(parsed.inner().focus_refusal(), Some(FOCUS));
    assert_eq!(parsed.inner().focus_node(), None);

    let mut inserted = ScriptDocument::from_html(
        "<!doctype html><body><div id='host'></div></body>",
        DocumentConfig::default(),
    );
    inserted.execute_scripts();
    assert_eq!(inserted.inner().focus_refusal(), None);
    inserted.eval(
        "const el = document.createElement('div'); el.setAttribute('tabindex', '0'); el.setAttribute('autofocus', '');
         el.addEventListener('focus', () => { globalThis.mark = 1; el.remove(); });
         document.getElementById('host').appendChild(el);",
    );
    let _ = inserted.poll(None);
    assert_eq!(inserted.inner().focus_refusal(), Some(FOCUS));
    assert_eq!(inserted.inner().focus_node(), None);
    assert_eq!(
        observe(
            &mut inserted,
            "[globalThis.mark === undefined, document.getElementById('host').children.length]"
        ),
        "[true,1]"
    );
}

/// Local time is UTC whatever the machine's time zone, and `Temporal.Now` reads the document clock. Only a lane on a
/// machine outside UTC (the PC, UTC+7) can fail the first three without the hook; every lane runs them.
#[test]
fn local_time_is_utc_and_temporal_reads_the_document_clock() {
    let mut doc = ScriptDocument::from_html_with_virtual_epoch(
        "<!doctype html><p>time</p>",
        DocumentConfig::default(),
        1_700_000_000_000,
    )
    .expect("a virtual epoch");
    doc.execute_scripts();
    assert_eq!(observe(&mut doc, "new Date().getTimezoneOffset()"), "0");
    assert_eq!(observe(&mut doc, "new Date(0).getHours()"), "0");
    assert!(observe(&mut doc, "new Date(0).toString()").contains("GMT+0000"));
    assert_eq!(observe(&mut doc, "Temporal.Now.timeZoneId()"), "\"UTC\"");
    assert_eq!(
        observe(
            &mut doc,
            "Temporal.Now.instant().epochMilliseconds === Date.now()"
        ),
        "true"
    );
}

fn document() -> ScriptDocument {
    let html = format!(
        r#"<!doctype html><html><head><style>{HEAD_SHEET}</style></head><body><div id="free"></div><div id="wrap"><div id="held"></div></div><div id="hidden"><div id="inside"></div></div><div id="holder"><style>#plain{{color:red}}</style></div><div id="plain"></div><svg width="10" height="10"><g id="g" style="position:absolute"></g></svg></body></html>"#
    );
    let mut doc = ScriptDocument::from_html(&html, DocumentConfig::default());
    doc.execute_scripts();
    assert!(doc.take_js_errors().is_empty());
    doc
}

#[test]
fn a_script_inserted_by_script_is_refused_at_the_call_before_the_tree_changes() {
    let mut doc = ScriptDocument::from_html(
        "<!doctype html><body><div id='plain'></div></body>",
        DocumentConfig::default(),
    );
    doc.execute_scripts();
    for write in [
        "body.appendChild(script)",
        "body.insertBefore(script, keep)",
        "body.replaceChild(script, keep)",
        "body.append('left', script)",
        "body.prepend(script)",
        "body.replaceChildren(script)",
        "keep.replaceWith(script)",
        "keep.before(script)",
        "keep.after(script)",
        "keep.innerHTML='<strong></strong><ScRiPt>0</ScRiPt>'",
    ] {
        let result = observe(
            &mut doc,
            &format!(
                "(()=>{{const body=document.body,keep=document.getElementById('plain'),script=document.createElement('script'); const before=body.innerHTML;try{{{write};return 'accepted'}}catch(e){{return [String(e),body.innerHTML===before,script.parentNode===null]}}}})()"
            ),
        );
        assert_eq!(
            result,
            r#"["TypeError: SCRIPT_INSERT_REFUSED:declare the script in the initial HTML",true,true]"#,
            "{write}"
        );
    }
    assert_eq!(
        observe(
            &mut doc,
            "(()=>{const el=document.getElementById('plain');el.innerHTML=\"<!-- <script> --><textarea><script></textarea><span title='<script>'>ok</span>\";return el.querySelector('span').textContent})()"
        ),
        r#""ok""#
    );
    assert_eq!(
        observe(
            &mut doc,
            "(()=>{const el=document.createElement('div'),s=document.createElement('script');el.after(s);return s.parentNode===null})()"
        ),
        "true"
    );
}

#[test]
fn repeated_nodes_move_to_the_end_and_fragments_empty_on_their_first_use() {
    let mut doc = document();
    let observed = observe(
        &mut doc,
        r#"(()=>{
        const target=document.createElement('div'), fragment=document.createDocumentFragment();
        const [a,b,c]=['a','b','c'].map(name=>document.createElement(name));
        const order=()=>Array.from(target.children,n=>n.localName).join('');
        fragment.append(a,b); target.append(fragment,c,fragment); const first=order();
        target.replaceChildren(a,b,a); const second=order();
        fragment.append(a,b); target.replaceChildren(b,fragment,c); const third=order();
        fragment.append(a,b); target.replaceChildren(fragment,{toString(){a.remove();return 'text'}});
        return [first,second,third,order(),target.textContent,fragment.childNodes.length];
    })()"#,
    );
    assert_eq!(observed, r#"["abc","ba","bac","b","text",0]"#);
}

#[test]
fn reflected_html_strings_and_direction_track_the_content_attribute() {
    let mut doc = ScriptDocument::from_html(
        "<!doctype html><head><link rel='icon' media='print'></head><body></body>",
        DocumentConfig::default(),
    );
    doc.execute_scripts();
    assert_eq!(
        observe(
            &mut doc,
            r#"(()=>{
        const img=document.createElement('img'), link=document.querySelector('link');
        img.lang='en-GB'; img.alt='a picture'; img.dir='RtL';
        const dir=[img.dir,img.getAttribute('dir')]; img.setAttribute('dir','no');
        const a=document.createElement('a'), s=document.createElement('source'); a.rel='help'; s.media='screen';
        return [img.lang,img.getAttribute('alt'),dir,img.dir,a.getAttribute('rel'),s.getAttribute('media'),link.rel,link.media];
    })()"#
        ),
        r#"["en-GB","a picture",["rtl","RtL"],"","help","screen","icon","print"]"#
    );
}

#[test]
fn reflected_html_booleans_use_presence_and_integers_follow_their_idl_ranges() {
    let mut doc = document();
    assert_eq!(
        observe(
            &mut doc,
            r#"(()=>{
        const make=t=>document.createElement(t), d=make('details'),ol=make('ol'),li=make('li'),td=make('td'),col=make('col');
        d.open='false';const b=[d.open,d.getAttribute('open')];d.open=false;
        ol.reversed=true;const initial=ol.start;ol.setAttribute('start','  -3items');li.value=-8.9;
        td.colSpan=2000;td.rowSpan=0;col.setAttribute('span','+12cols');
        const sizes=[td.colSpan,td.getAttribute('colspan'),td.rowSpan,col.span];td.rowSpan=-1;
        return [b,d.hasAttribute('open'),ol.reversed,initial,ol.start,li.value,li.getAttribute('value'),sizes,td.rowSpan];
    })()"#
        ),
        r#"[[true,""],false,true,1,-3,-8,"-8",[1000,"2000",0,12],1]"#
    );
}

#[test]
fn href_assignment_on_an_unrelated_element_remains_an_ordinary_property() {
    let mut doc = document();
    assert_eq!(
        observe(
            &mut doc,
            "(()=>{const d=document.createElement('div'),a=document.createElement('a');const before='href' in d;const val={marker:3};d.href=val;a.href='https://assets.invalid/a';return [before,d.href===val,d.getAttribute('href'),a.getAttribute('href')]})()"
        ),
        r#"[false,true,null,"https://assets.invalid/a"]"#
    );
}

#[test]
fn reflected_properties_preserve_element_interfaces_and_connected_stylesheet_freeze() {
    let mut doc = ScriptDocument::from_html(
        "<!doctype html><head><link rel='stylesheet'></head><body></body>",
        DocumentConfig::default(),
    );
    doc.execute_scripts();
    assert_eq!(
        observe(
            &mut doc,
            r#"(()=>{
        const div=document.createElement('div'),svg=document.createElementNS('http://www.w3.org/2000/svg','svg');
        const link=document.querySelector('link'),detached=document.createElement('link');
        detached.rel='icon'; let thrown;
        try {link.rel='icon'} catch(e) {thrown=String(e).includes('STYLESHEET_REBUILD_REQUIRED')}
        return [div instanceof HTMLElement,svg instanceof Element,svg instanceof HTMLElement,
            'dir' in svg,'lang' in svg,typeof svg.getBBox,'classList' in svg,
            detached.getAttribute('rel'),link.rel,thrown];
    })()"#
        ),
        r#"[true,true,false,false,false,"function",true,"icon","stylesheet",true]"#
    );
}

#[test]
fn geometry_bootstraps_after_the_element_interfaces() {
    let mut doc = document();
    assert_eq!(
        observe(
            &mut doc,
            r#"(()=>{
        const rect=Element.prototype.getBoundingClientRect;
        const html=document.documentElement, svg=document.getElementById('g');
        return [Object.getPrototypeOf(HTMLElement.prototype)===Element.prototype,
            rect.call(html) instanceof DOMRect,rect.call(svg) instanceof DOMRect,
            svg.getBBox() instanceof DOMRect];
    })()"#
        ),
        "[true,true,true,true]"
    );
}

#[test]
fn base_href_resolves_against_the_document_url_even_after_another_base() {
    let config = DocumentConfig {
        base_url: Some("https://assets.invalid/project/index.html".into()),
        ..DocumentConfig::default()
    };
    let mut doc = ScriptDocument::from_html(
        "<!doctype html><head><base href='https://elsewhere.invalid/'><base id='next' href='images/'></head>",
        config,
    );
    doc.execute_scripts();
    assert_eq!(
        observe(
            &mut doc,
            "[document.getElementById('next').href, document.createElement('base').href]"
        ),
        r#"["https://assets.invalid/project/images/","https://assets.invalid/project/index.html"]"#
    );
}

#[test]
fn every_connected_link_keeps_its_attributes_and_names_the_html_remedy() {
    let mut doc = ScriptDocument::from_html(
        "<!doctype html><link rel='icon' media='print' style='color:red'>",
        DocumentConfig::default(),
    );
    doc.execute_scripts();
    for write in [
        "link.rel='help'",
        "link.href='other.ico'",
        "link.media='screen'",
        "link.setAttribute('title','late')",
        "link.removeAttribute('media')",
        "link.style.color='blue'",
        "link.style.removeProperty('color')",
    ] {
        let result = observe(
            &mut doc,
            &format!(
                "(()=>{{const link=document.querySelector('link'),before=link.outerHTML;try{{{write};return 'accepted'}}catch(e){{return [String(e),link.outerHTML===before]}}}})()"
            ),
        );
        assert_eq!(
            result,
            r#"["TypeError: STYLESHEET_REBUILD_REQUIRED:set link attributes in the HTML, not from script",true]"#,
            "{write}"
        );
    }
}

#[test]
fn linked_and_imported_css_use_the_stylesheet_encoding_for_admission() {
    struct Sheets;
    impl NetProvider for Sheets {
        fn fetch(&self, _: usize, request: Request, handler: Box<dyn NetHandler>) {
            let bytes = match request.url.path() {
                "/root.css" => b"@import 'motion.css';".to_vec(),
                "/motion.css" => std::iter::once(0xfeffu16)
                    .chain("@keyframes unused{to{opacity:1}}".encode_utf16())
                    .flat_map(u16::to_le_bytes)
                    .collect(),
                path => panic!("unexpected URL {path}"),
            };
            handler.bytes(request.url.into(), bytes.into());
        }
    }
    let config = DocumentConfig {
        base_url: Some("https://assets.invalid/".into()),
        net_provider: Some(Arc::new(Sheets)),
        ..Default::default()
    };
    let mut doc = ScriptDocument::from_html(
        "<!doctype html><head><link rel='stylesheet' href='root.css'></head><body>text</body>",
        config,
    );
    doc.inner_mut().resolve(0.);
    assert_eq!(
        doc.inner().script_style_refusal(),
        Some("CSS_KEYFRAMES_REFUSED:write the animation on the timeline in __seek")
    );
}

/// What an expression gives, as JSON; what it throws, as `ERROR <text>`.
fn observe(doc: &mut ScriptDocument, expression: &str) -> String {
    doc.eval(&format!(
        "try {{ __blitz_send_message(String(JSON.stringify(({expression})))); }} catch (e) {{ __blitz_send_message('ERROR ' + String(e)); }}"
    ));
    assert!(doc.take_js_errors().is_empty());
    let mut messages = doc.take_messages();
    assert_eq!(messages.len(), 1);
    messages.remove(0)
}

/// An absolute box that no positioned ancestor holds answers `body`; one in a positioned wrapper, the wrapper;
/// an absolute element that was never laid out (a child of an inline `<svg>`), nothing.
#[test]
fn offset_parent_of_an_absolute_box_is_the_nearest_positioned_ancestor_or_body() {
    let mut doc = document();
    assert_eq!(
        observe(
            &mut doc,
            "['free','held','g'].map(id=>{const o=document.getElementById(id).offsetParent;return o===document.body?'body':o&&o.id})"
        ),
        r#"["body","wrap",null]"#
    );
}

/// A move is refused only when the subtree that moves holds a `<style>` or a `<link>`, or when it would land
/// inside one. A plain subtree lands anywhere else, under `html` and beside an element that holds a style
/// sheet; every refusal comes before anything changed.
#[test]
fn a_move_is_refused_only_when_it_touches_a_style_sheet() {
    let mut doc = document();
    assert_eq!(
        observe(
            &mut doc,
            "(()=>{const p=document.getElementById('plain'),h=document.getElementById('holder');document.documentElement.appendChild(p);const under=p.parentNode===document.documentElement;document.body.insertBefore(p,h);return [under,p.parentNode===document.body,p.nextElementSibling===h]})()"
        ),
        "[true,true,true]"
    );
    for moving in [
        "document.documentElement.appendChild(h)",
        "document.body.insertBefore(h,document.body.firstChild)",
        "document.body.removeChild(h)",
        "document.getElementById('plain').before(h)",
        "h.remove()",
        "h.replaceWith(document.createElement('p'))",
        "document.querySelector('style').appendChild(document.createTextNode('x'))",
        "document.body.insertBefore(document.createTextNode('x'),document.querySelector('style').firstChild)",
    ] {
        let thrown = observe(
            &mut doc,
            &format!("(()=>{{const h=document.getElementById('holder');{moving}}})()"),
        );
        assert!(
            thrown.starts_with("ERROR TypeError: STYLESHEET_REBUILD_REQUIRED"),
            "{moving}: {thrown}"
        );
    }
    assert_eq!(
        observe(
            &mut doc,
            "(h=>[h.parentNode===document.body,h.previousElementSibling.id,document.querySelectorAll('style').length,document.querySelector('style').textContent])(document.getElementById('holder'))"
        ),
        format!(r#"[true,"plain",2,"{HEAD_SHEET}"]"#)
    );
}

/// Remembers every URL it is asked for and serves none.
struct Asked(Mutex<Vec<String>>);

#[test]
fn a_detached_image_can_decode_validated_facts_and_reselect_in_its_load_handler() {
    use blitz_traits::net::{ImageFacts, Url};
    struct FactsOnly;
    impl NetProvider for FactsOnly {
        fn fetch(&self, _: usize, request: Request, _: Box<dyn NetHandler>) {
            panic!("unexpected byte request for {}", request.url);
        }

        fn image_facts(&self, _: usize, url: &Url) -> Result<Option<ImageFacts>, String> {
            let width = match url.path() {
                "/first.png" => 8,
                "/last.png" => 3,
                path => return Err(format!("unexpected image {path}")),
            };
            Ok(Some(ImageFacts {
                asset: width,
                width,
                height: 6,
                has_alpha: false,
            }))
        }
    }
    let config = DocumentConfig {
        base_url: Some("https://ahcut.invalid/".into()),
        net_provider: Some(Arc::new(FactsOnly)),
        ..DocumentConfig::default()
    };
    let mut doc = ScriptDocument::from_html_with_virtual_epoch(
        r#"<!doctype html><script>
        const img = new Image(40, 50), log = [];
        img.onload = event => {
            log.push([event.target === img, img.complete, img.naturalWidth, img.naturalHeight]);
            if (img.naturalWidth === 8) {
                const old = img.decode();
                img.src = 'last.png';
                old.catch(e => log.push(e.name));
            }
        };
        img.src = 'first.png';
        </script>"#,
        config,
        0,
    )
    .unwrap();
    doc.execute_scripts();
    doc.poll(None);
    doc.poll(None);
    assert_eq!(
        observe(&mut doc, "log"),
        r#"[[true,true,8,6],"EncodingError",[true,true,3,6]]"#
    );
}

impl NetProvider for Asked {
    fn fetch(&self, _doc_id: usize, request: Request, handler: Box<dyn NetHandler>) {
        let url = request.url.to_string();
        self.0.lock().unwrap().push(url.clone());
        handler.error(url, "nothing is served".into());
    }
}

/// `img.src = url` writes the `src` attribute and asks for the image as `setAttribute('src', url)` does: at
/// once on an element of the document, at the insertion of a new one. It reads back resolved; `srcset` is
/// reflected as it is written. An element whose interface has no `src` keeps a plain property.
#[test]
fn the_src_property_is_the_src_attribute_and_starts_the_same_load() {
    let asked = Arc::new(Asked(Mutex::new(Vec::new())));
    let config = DocumentConfig {
        base_url: Some("https://ahcut.invalid/page/index.html".to_owned()),
        net_provider: Some(asked.clone()),
        ..DocumentConfig::default()
    };
    let mut doc = ScriptDocument::from_html(
        r#"<!doctype html><html><body><img id="a"><img id="b"><div id="d"></div></body></html>"#,
        config,
    );
    doc.execute_scripts();
    assert!(doc.take_js_errors().is_empty());
    assert_eq!(
        observe(
            &mut doc,
            "['img','source','video','div'].map(tag=>{const el=document.createElement(tag);return ['src' in el,'srcset' in el]})"
        ),
        "[[true,true],[true,true],[true,false],[false,false]]"
    );
    assert_eq!(
        observe(
            &mut doc,
            "(()=>{const [a,b,d]=['a','b','d'].map(id=>document.getElementById(id));const before=[a.src,d.src];a.setAttribute('src','one.png');b.src='two.png';const late=document.createElement('img');late.src='three.png';document.body.appendChild(late);b.srcset='two.png 2x';d.src='four.png';return [before,a.src,b.src,b.getAttribute('src'),late.getAttribute('src'),b.srcset,b.getAttribute('srcset'),d.src,d.getAttribute('src')]})()"
        ),
        r#"[["",null],"https://ahcut.invalid/page/one.png","https://ahcut.invalid/page/two.png","two.png","three.png","two.png 2x","two.png 2x","four.png",null]"#
    );
    assert_eq!(
        *asked.0.lock().unwrap(),
        ["one.png", "two.png", "three.png"]
            .map(|file| format!("https://ahcut.invalid/page/{file}"))
    );
}
