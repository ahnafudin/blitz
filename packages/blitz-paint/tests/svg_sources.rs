//! A painted SVG image registers its project row with the paint sink on every path that draws it.
#![cfg(feature = "ahcut")]

use anyrender::{
    AntiAliasing, BoxShadowKind, Filter, Glyph, MaskMode, NonUniformRoundedRect, NormalizedCoord,
    PaintRef, PaintScene, RegisterResourceError, RegisterResourceErrorKind, RenderContext,
    ResourceId, Scene,
};
use blitz_dom::{
    DocumentConfig,
    node::{ImageData, SvgImageData},
};
use blitz_html::HtmlDocument;
use blitz_traits::{
    net::{Bytes, ImageFacts, NetHandler, NetProvider, Request, SvgSource, Url},
    shell::Viewport,
};
use std::{any::Any, sync::Arc};

const SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="blue"/></svg>"#;

const RASTER: ImageFacts = ImageFacts {
    asset: 9,
    width: 10,
    height: 10,
    has_alpha: false,
};

/// Serves every SVG it is asked for. Only `a`-`d` have a project row. `r.png` is a project raster known by its facts.
struct Svgs;

impl NetProvider for Svgs {
    fn image_facts(&self, _: usize, url: &Url) -> Result<Option<ImageFacts>, String> {
        Ok((url.path() == "/r.png").then_some(RASTER))
    }

    fn fetch(&self, _: usize, request: Request, handler: Box<dyn NetHandler>) {
        handler.bytes(request.url.into(), Bytes::from_static(SVG));
    }

    fn image_source(&self, _: usize, url: &Url) -> Option<u32> {
        match url.path() {
            "/a.svg" => Some(1),
            "/b.svg" => Some(2),
            "/c.svg" => Some(3),
            "/d.svg" => Some(4),
            _ => None,
        }
    }
}

/// A sink that keeps the row of every `SvgSource` registered with it, and which of them are still registered.
/// It also binds project rasters, whose registrations the caller releases once per frame.
#[derive(Default)]
struct Sources {
    painted: Vec<u32>,
    live: Vec<ResourceId>,
    rasters: Vec<u32>,
}

impl RenderContext for Sources {
    fn try_register_custom_resource(
        &mut self,
        resource: Box<dyn Any>,
    ) -> Result<ResourceId, RegisterResourceError> {
        if let Some(facts) = resource.downcast_ref::<ImageFacts>() {
            self.rasters.push(facts.asset);
            return Ok(ResourceId::new());
        }
        let source = resource
            .downcast::<SvgSource>()
            .map_err(|_| RegisterResourceErrorKind::UnsupportedResourceKind)?;
        let id = ResourceId::new();
        self.painted.push(source.asset);
        self.live.push(id);
        Ok(id)
    }

    fn unregister_resource(&mut self, resource_id: ResourceId) {
        self.live.retain(|id| *id != resource_id);
    }
}

impl PaintScene for Sources {
    fn reset(&mut self) {}

    fn push_layer(
        &mut self,
        _fill: peniko::Fill,
        _blend: impl Into<peniko::BlendMode>,
        _alpha: f32,
        _transform: kurbo::Affine,
        _clip: &impl kurbo::Shape,
        _filter: Option<Arc<Filter>>,
        _backdrop_filter: Option<Arc<Filter>>,
    ) {
    }

    fn push_mask_layer(
        &mut self,
        _fill: peniko::Fill,
        _mode: MaskMode,
        _transform: kurbo::Affine,
        _clip: &impl kurbo::Shape,
    ) {
    }

    fn push_clip_layer(
        &mut self,
        _fill: peniko::Fill,
        _transform: kurbo::Affine,
        _clip: &impl kurbo::Shape,
    ) {
    }

    fn pop_layer(&mut self) {}

    fn stroke<'a>(
        &mut self,
        _style: &kurbo::Stroke,
        _transform: kurbo::Affine,
        _brush: impl Into<PaintRef<'a>>,
        _brush_transform: Option<kurbo::Affine>,
        _shape: &impl kurbo::Shape,
        _anti_aliasing: AntiAliasing,
    ) {
    }

    fn fill<'a>(
        &mut self,
        _style: peniko::Fill,
        _transform: kurbo::Affine,
        _brush: impl Into<PaintRef<'a>>,
        _brush_transform: Option<kurbo::Affine>,
        _shape: &impl kurbo::Shape,
        _anti_aliasing: AntiAliasing,
    ) {
    }

    fn draw_glyphs<'a, 's: 'a>(
        &'s mut self,
        _font: &'a peniko::FontData,
        _font_size: f32,
        _hint: bool,
        _normalized_coords: &'a [NormalizedCoord],
        _embolden: kurbo::Vec2,
        _style: impl Into<peniko::StyleRef<'a>>,
        _brush: impl Into<PaintRef<'a>>,
        _brush_alpha: f32,
        _transform: kurbo::Affine,
        _glyph_transform: Option<kurbo::Affine>,
        _glyphs: impl Iterator<Item = Glyph>,
        _anti_aliasing: AntiAliasing,
    ) {
    }

    fn draw_box_shadow(
        &mut self,
        _transform: kurbo::Affine,
        _box_shape: &NonUniformRoundedRect,
        _offset: kurbo::Vec2,
        _spread: f64,
        _std_dev: f64,
        _color: peniko::Color,
        _kind: BoxShadowKind,
    ) {
    }
}

/// A page whose SVG images reach the element, background and mask paths, settled with its images loaded.
fn page() -> HtmlDocument {
    load(
        r#"<!doctype html><style>
        body{margin:0} img,div{display:block;width:10px;height:10px}
        #bg{background-image:url(b.svg)} #masked{background:red;mask-image:url(c.svg)}
        </style><img id="first" src="a.svg"><div id="bg"></div><div id="masked"></div>
        <img id="again" src="a.svg"><svg id="inline" width="10" height="10"><rect width="10" height="10"/></svg>
        <img id="hidden" src="d.svg" style="display:none"><img id="unlisted" src="plain.svg">"#,
    )
}

fn load(html: &str) -> HtmlDocument {
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            base_url: Some("https://assets.invalid/".into()),
            viewport: Some(Viewport {
                window_size: (100, 100),
                ..Viewport::default()
            }),
            net_provider: Some(Arc::new(Svgs)),
            ..DocumentConfig::default()
        },
    );
    doc.resolve(0.0);
    doc.handle_messages();
    doc.resolve(0.0);
    doc
}

fn svg_of(doc: &HtmlDocument, id: &str) -> SvgImageData {
    let node = doc.get_element_by_id(id).unwrap();
    match doc
        .get_node(node)
        .unwrap()
        .element_data()
        .unwrap()
        .image_data()
    {
        Some(ImageData::Svg(svg)) => svg.clone(),
        other => panic!("{id} holds {other:?}"),
    }
}

#[test]
fn the_provider_names_the_row_of_each_fetched_svg_and_an_inline_svg_has_none() {
    let doc = page();
    for (id, row) in [
        ("first", Some(1)),
        ("again", Some(1)),
        ("hidden", Some(4)),
        ("unlisted", None),
        ("inline", None),
    ] {
        assert_eq!(svg_of(&doc, id).source, row, "{id}");
    }
}

#[test]
fn each_paint_path_registers_the_row_in_paint_order_and_releases_it() {
    let mut doc = page();
    let mut sink = Sources::default();
    blitz_paint::try_paint_scene(&mut sink, &mut doc, 1.0, 100, 100, 0, 0).unwrap();
    // The element image, the background layer, the mask layer, then the same image again. The hidden image,
    // the unlisted one and the inline SVG register nothing.
    assert_eq!(sink.painted, [1, 2, 3, 1]);
    assert!(sink.live.is_empty(), "a registration outlived its paint");
}

#[test]
fn a_sink_without_sources_still_paints_every_svg() {
    let mut doc = page();
    let mut scene = Scene::new();
    blitz_paint::try_paint_scene(&mut scene, &mut doc, 1.0, 100, 100, 0, 0).unwrap();
    assert!(!scene.commands.is_empty());
}

#[test]
fn a_page_with_a_project_raster_registers_each_svg_row_once_in_its_binding_paint() {
    // A project raster makes the painter walk the page once through a null painter before it binds the raster
    // and paints into the sink. Only the sink's paint registers the SVG row.
    let mut doc = load(
        r#"<!doctype html><style>body{margin:0} img{display:block;width:10px;height:10px}</style>
        <img src="r.png"><img src="a.svg">"#,
    );
    let mut sink = Sources::default();
    blitz_paint::try_paint_scene(&mut sink, &mut doc, 1.0, 100, 100, 0, 0).unwrap();
    assert_eq!(sink.rasters, [RASTER.asset]);
    assert_eq!(sink.painted, [1]);
    assert!(sink.live.is_empty(), "a registration outlived its paint");
}
