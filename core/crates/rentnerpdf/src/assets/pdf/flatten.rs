//! Letterheads in documents with a standard (PDF/A, PDF/UA-1). The PDF output
//! does not embed pages of other PDFs there, because it cannot check what they
//! contain. Instead, the PDF writer draws the page again with the output's own
//! drawing API (`crate::pdf::letterhead`), and the output validates it like the
//! rest of the document. `rentnerpdf-interpret` reads the page and passes its
//! content to a device: paths, glyph outlines (text becomes shapes),
//! images converted to sRGB, gradients, patterns and masks.
//!
//! Before anything is drawn, [`survey`] walks the page with a device that
//! only counts what the redraw writes: path elements against the letterhead
//! budget (`maxLetterheadParseBytes`) and image and shading pixels against
//! the image budgets. It also notes fonts the interpreter cannot load, because
//! their text would be missing from the redrawn page.
//!
//! This module holds what the survey and the writer share, so both make
//! the same decisions: the page's device space, how a shading is drawn
//! (a native gradient or a sampled texture) and how a tiling pattern's
//! cell is built.

mod replay;

pub(crate) use replay::{Pending, Recorder, ReplayCache};

use std::collections::HashSet;
use std::ops::RangeInclusive;
use std::sync::{Arc, Mutex, PoisonError};

use rentnerpdf_interpret::encode::{EncodedShadingPattern, EncodedShadingType, texture_dimensions};
use rentnerpdf_interpret::font::{Glyph, GlyphRun};
use rentnerpdf_interpret::gradient::SvgGradient;
use rentnerpdf_interpret::pattern::{Pattern, TilingPattern};
use rentnerpdf_interpret::util::TransformExt;
use rentnerpdf_interpret::{
    BlendMode, CacheKey, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, InterpreterWarning, Paint, RenderContent, SoftMask,
    interpret_page,
};

use rentnerpdf_interpret::syntax::Pdf;
use rentnerpdf_pdf::geometry::{Affine, BezPath, Rect, Shape};

use crate::error::{Error, ErrorCode};

/// Pixels per point of a shading drawn as a texture (144 dpi), reduced for
/// large areas so one texture has at most [`MAX_TEXTURE_PIXELS`].
const TEXTURE_SCALE: f64 = 2.0;
const MAX_TEXTURE_PIXELS: f64 = 4_000_000.0;
/// How far the redraw follows soft masks, pattern cells and Type 3 glyphs
/// into each other.
pub(crate) const MAX_DEPTH: u32 = 16;
/// Copies of a tiling pattern's content per axis that one cell may need
/// when the content is larger than the step.
const MAX_TILE_COPIES: i32 = 8;
/// Estimated bytes the redraw writes per path element and per drawing
/// operation.
const PATH_ELEMENT_WORK: u64 = 24;
const OPERATION_WORK: u64 = 64;

/// The page's device space: points, origin top left, y down, with its
/// rotation and crop box applied, as the letterhead is laid out
/// ([`crate::assets::PdfAsset::pages`]).
pub(crate) fn page_box(width: f32, height: f32) -> Rect {
    Rect::new(0.0, 0.0, f64::from(width), f64::from(height))
}

/// What the interpreter reported while it interpreted a page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Reports {
    /// A font could not be loaded; its text is missing.
    pub(crate) font: bool,
    /// An image could not be decoded; it is missing.
    pub(crate) image: bool,
}

/// Interprets page `index` into `device`, clipped to the page box. Fonts
/// that are not embedded and CMaps that are not in the file are not
/// resolved: they are reported instead of being substituted.
pub(crate) fn interpret<'a>(pdf: &'a Pdf, index: usize, device: &mut impl Device<'a>) -> Reports {
    let reports = Arc::new(Mutex::new(Reports::default()));
    let Some(page) = pdf.pages().get(index) else {
        return Reports::default();
    };
    let sink = Arc::clone(&reports);
    let settings = InterpreterSettings {
        font_resolver: Arc::new(|_| None),
        cmap_resolver: Arc::new(|_| None),
        warning_sink: Arc::new(move |warning| {
            let mut reports = sink.lock().unwrap_or_else(PoisonError::into_inner);
            match warning {
                InterpreterWarning::UnsupportedFont => reports.font = true,
                InterpreterWarning::ImageDecodeFailure => reports.image = true,
                _ => {}
            }
        }),
        render_content: RenderContent::PAGE,
    };
    let (width, height) = page.render_dimensions();
    let bounds = page_box(width, height);
    let cache = InterpreterCache::new();
    let mut context = Context::new(
        page.initial_transform(true).to_kurbo(),
        bounds,
        &cache,
        page.xref(),
        settings,
    );
    device.push_clip_rect(&bounds);
    interpret_page(page, &mut context, device);
    device.pop_clip();
    *reports.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The device-space bounding box of a path drawn with `transform`; strokes
/// add their width.
pub(crate) fn device_bbox(path: &BezPath, transform: Affine, stroke_width: Option<f32>) -> Rect {
    let mut bbox = path.bounding_box();
    if let Some(width) = stroke_width {
        let half = f64::from(width.abs()) / 2.0;
        bbox = bbox.inflate(half, half);
    }
    transform.transform_rect_bbox(bbox)
}

/// How a shading pattern is drawn over a device-space area.
pub(crate) enum ShadingPlan {
    /// An axial or radial shading close enough to a gradient with stops.
    Native(SvgGradient),
    /// Sampled into an RGBA texture of `width` × `height` pixels covering
    /// `bbox` at `scale` pixels per point.
    Texture {
        bbox: Rect,
        scale: f32,
        width: u32,
        height: u32,
    },
    /// Nothing of it is visible.
    Empty,
}

impl ShadingPlan {
    /// Plans `shading` over `area` (device space), within the page box.
    pub(crate) fn new(shading: &EncodedShadingPattern, area: Rect, page: Rect) -> Self {
        let bbox = area.intersect(page);
        if !(bbox.width() > 0.0 && bbox.height() > 0.0) {
            return Self::Empty;
        }
        match &shading.shading_type {
            EncodedShadingType::Dummy(_) => return Self::Empty,
            EncodedShadingType::RadialAxial(gradient) => {
                if let Some(native) = gradient.as_svg_gradient(shading, bbox, 0.01) {
                    return Self::Native(native);
                }
            }
            EncodedShadingType::FunctionBased(_) | EncodedShadingType::Sampled(_) => {}
        }
        let area = bbox.width() * bbox.height();
        let scale = TEXTURE_SCALE.min((MAX_TEXTURE_PIXELS / area).sqrt()) as f32;
        let (width, height) = texture_dimensions(bbox, scale);
        Self::Texture {
            bbox,
            scale,
            width,
            height,
        }
    }

    pub(crate) fn pixels(&self) -> u64 {
        match self {
            Self::Texture { width, height, .. } => u64::from(*width) * u64::from(*height),
            Self::Native(_) | Self::Empty => 0,
        }
    }
}

/// One cell of a tiling pattern: `step` wide and high in pattern space,
/// starting at the content's lower corner, with the copies of the content
/// that reach into it when the content is larger than the step.
pub(crate) struct TilePlan {
    pub(crate) origin: (f64, f64),
    pub(crate) step: (f64, f64),
    pub(crate) columns: RangeInclusive<i32>,
    pub(crate) rows: RangeInclusive<i32>,
}

impl TilePlan {
    /// `None` for a step of zero or a content that would need more than
    /// [`MAX_TILE_COPIES`] copies per axis.
    pub(crate) fn new(pattern: &TilingPattern<'_>) -> Option<Self> {
        let bbox = pattern.bbox.abs();
        let step = (
            f64::from(pattern.x_step).abs(),
            f64::from(pattern.y_step).abs(),
        );
        if !(step.0 > 1e-6 && step.1 > 1e-6 && bbox.is_finite()) {
            return None;
        }
        let copies = |extent: f64, step: f64| -> Option<RangeInclusive<i32>> {
            let first = (-extent / step).floor() + 1.0;
            (first >= f64::from(-MAX_TILE_COPIES)).then_some(first as i32..=0)
        };
        Some(Self {
            origin: (bbox.x0, bbox.y0),
            step,
            columns: copies(bbox.width(), step.0)?,
            rows: copies(bbox.height(), step.1)?,
        })
    }

    /// The transforms from the content's pattern space into the cell, one
    /// per copy.
    pub(crate) fn copies(&self) -> impl Iterator<Item = Affine> + '_ {
        self.rows.clone().flat_map(move |row| {
            self.columns.clone().map(move |column| {
                Affine::translate((
                    f64::from(column) * self.step.0 - self.origin.0,
                    f64::from(row) * self.step.1 - self.origin.1,
                ))
            })
        })
    }

    /// From the cell's space to device space.
    pub(crate) fn to_device(&self, pattern: &TilingPattern<'_>) -> Affine {
        pattern.matrix * Affine::translate(self.origin)
    }
}

/// Why a page cannot be redrawn as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Problem {
    /// A font is not embedded or cannot be read.
    Font,
    /// Soft masks, patterns or Type 3 glyphs nest deeper than [`MAX_DEPTH`].
    Depth,
    /// A tiling pattern's content is many times larger than its step.
    Tiles,
}

impl Problem {
    /// The error for a letterhead page with this problem in a document
    /// with `standard`.
    pub(crate) fn error(self, standard: &str) -> Error {
        match self {
            Self::Font => Error::new(
                ErrorCode::StandardViolation,
                format!(
                    "{standard} needs every font of a letterhead embedded: the letterhead PDF \
                     uses a font without its font program (or one that cannot be read), so its \
                     text cannot be drawn; embed the fonts when you export the letterhead"
                ),
            ),
            Self::Depth => Error::new(
                ErrorCode::LimitExceeded,
                format!(
                    "the letterhead PDF nests soft masks, patterns or Type 3 glyphs more than \
                     {MAX_DEPTH} levels deep"
                ),
            ),
            Self::Tiles => Error::new(
                ErrorCode::LimitExceeded,
                "a tiling pattern of the letterhead PDF is many times larger than its step",
            ),
        }
    }
}

/// What redrawing a page costs and whether it can be redrawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Facts {
    /// Estimated bytes of drawing operations.
    pub(crate) work: u64,
    /// Pixels of images and shading textures, each counted where drawn.
    pub(crate) pixels: u64,
    /// The largest image, in pixels.
    pub(crate) largest_image: u64,
    pub(crate) problem: Option<Problem>,
}

/// Counts what redrawing page `index` writes. Stops counting (and
/// following masks, patterns and Type 3 glyphs) beyond `cap` work; the
/// result's `work` is then above the cap.
pub(crate) fn survey<'a>(
    pdf: &Pdf,
    index: usize,
    cap: u64,
    cache: &'a ReplayCache,
) -> (Facts, Option<Pending<'a>>) {
    let Some(page) = pdf.pages().get(index) else {
        return (Facts::default(), None);
    };
    let (width, height) = page.render_dimensions();
    // Without these resources, solid gray/RGB paints cannot use a custom
    // profile, transfer function or nested form's color space. Type 3 glyphs
    // and inline images disqualify the recording in their device callbacks.
    let resources = page.resources();
    let plain = resources.color_spaces.is_empty()
        && resources.ext_g_states.is_empty()
        && resources.x_objects.is_empty()
        && resources.patterns.is_empty()
        && resources.shadings.is_empty()
        && resources.properties.is_empty();
    let claim = plain.then(|| cache.claim(index)).flatten();
    let mut survey = Survey {
        recording: claim
            .as_ref()
            .map(|claim| claim.start_with_limit(usize::try_from(cap).unwrap_or(usize::MAX))),
        facts: Facts::default(),
        cap,
        depth: 0,
        page: page_box(width, height),
        seen_masks: HashSet::new(),
        seen_tiles: HashSet::new(),
    };
    let reports = interpret(pdf, index, &mut survey);
    if reports.font && survey.facts.problem.is_none() {
        survey.facts.problem = Some(Problem::Font);
    }
    let pending = if !survey.over() && !reports.font && !reports.image {
        claim
            .zip(survey.recording)
            .map(|(claim, recording)| Pending(claim, recording))
    } else {
        None
    };
    (survey.facts, pending)
}

/// The counting device.
struct Survey {
    recording: Option<Recorder>,
    facts: Facts,
    cap: u64,
    depth: u32,
    page: Rect,
    /// Soft masks and pattern cells are built once per redraw.
    seen_masks: HashSet<u128>,
    seen_tiles: HashSet<(u128, bool)>,
}

impl Survey {
    fn over(&self) -> bool {
        self.facts.work > self.cap || self.facts.problem.is_some()
    }

    fn record(&mut self, op: impl FnOnce(&mut Recorder) -> Option<()>) {
        if self.over()
            || self
                .recording
                .as_mut()
                .is_some_and(|recorder| op(recorder).is_none())
        {
            self.recording = None;
        }
    }

    fn charge(&mut self, work: u64) {
        self.facts.work = self.facts.work.saturating_add(work);
    }

    fn path(&mut self, path: &BezPath) {
        let elements = u64::try_from(path.elements().len()).unwrap_or(u64::MAX);
        self.charge(
            elements
                .saturating_mul(PATH_ELEMENT_WORK)
                .saturating_add(OPERATION_WORK),
        );
    }

    fn pixels(&mut self, pixels: u64) {
        self.facts.pixels = self.facts.pixels.saturating_add(pixels);
    }

    /// Runs `nested` one level deeper, or notes the depth problem.
    fn nested(&mut self, nested: impl FnOnce(&mut Self)) {
        if self.depth >= MAX_DEPTH {
            self.facts.problem.get_or_insert(Problem::Depth);
            return;
        }
        self.depth += 1;
        nested(self);
        self.depth -= 1;
    }

    fn mask<'a>(&mut self, mask: Option<&SoftMask<'a>>) {
        let Some(mask) = mask else {
            return;
        };
        let key = mask.cache_key();
        if self.over() || !self.seen_masks.insert(key) {
            return;
        }
        self.charge(OPERATION_WORK);
        self.nested(|survey| mask.interpret(survey));
    }

    fn paint<'a>(&mut self, paint: &Paint<'a>, area: impl FnOnce() -> Rect, is_stroke: bool) {
        let Paint::Pattern(pattern) = paint else {
            return;
        };
        match pattern.as_ref() {
            Pattern::Shading(shading) => {
                let plan = ShadingPlan::new(&shading.encode(), area(), self.page);
                self.pixels(plan.pixels());
            }
            Pattern::Tiling(tiling) => {
                let key = (tiling.cache_key(), is_stroke);
                if self.over() || !self.seen_tiles.insert(key) {
                    return;
                }
                let Some(plan) = TilePlan::new(tiling) else {
                    if tiling.x_step != 0.0 && tiling.y_step != 0.0 {
                        self.facts.problem.get_or_insert(Problem::Tiles);
                    }
                    return;
                };
                self.nested(|survey| {
                    for copy in plan.copies() {
                        tiling.interpret(survey, copy, is_stroke);
                    }
                });
            }
        }
    }

    fn draw<'a>(&mut self, path: &BezPath, props: &DrawProps<'a>, draw_mode: &DrawMode) {
        if self.over() || matches!(draw_mode, DrawMode::Invisible) {
            return;
        }
        self.path(path);
        self.record(|recorder| {
            let Paint::Color(color) = &props.paint else {
                return None;
            };
            if !matches!(color.color_space().num_components(), 1 | 3) {
                return None;
            }
            recorder.path(path, props, draw_mode)
        });
        self.mask(props.soft_mask.as_ref());
        if matches!(draw_mode, DrawMode::Fill(_) | DrawMode::FillAndStroke(..)) {
            self.paint(
                &props.paint,
                || device_bbox(path, props.transform, None),
                false,
            );
        }
        if let DrawMode::Stroke(stroke) | DrawMode::FillAndStroke(_, stroke) = draw_mode {
            self.paint(
                &props.paint,
                || device_bbox(path, props.transform, Some(stroke.line_width)),
                true,
            );
        }
    }
}

impl<'a> Device<'a> for Survey {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, draw_mode: &DrawMode) {
        self.draw(path, &props, draw_mode);
    }

    fn push_clip_path(&mut self, clip_path: &ClipPath) {
        if !self.over() {
            self.path(&clip_path.path);
            self.record(|recorder| recorder.clip(clip_path));
        }
    }

    fn push_transparency_group(
        &mut self,
        opacity: f32,
        mask: Option<SoftMask<'a>>,
        blend_mode: BlendMode,
    ) {
        if !self.over() {
            self.charge(OPERATION_WORK);
            if mask.is_some() {
                self.recording = None;
            } else {
                self.record(|recorder| recorder.group(opacity, blend_mode));
            }
            self.mask(mask.as_ref());
        }
    }

    fn draw_glyph_run(
        &mut self,
        glyph_run: &GlyphRun<'_, 'a>,
        props: DrawProps<'a>,
        draw_mode: &DrawMode,
    ) {
        if self.over() || matches!(draw_mode, DrawMode::Invisible) {
            return;
        }
        let mut outlines = BezPath::new();
        for glyph in glyph_run.glyphs() {
            match &**glyph {
                Glyph::Outline(outline) => {
                    outlines.extend(glyph.transform() * outline.outline());
                }
                Glyph::Type3(type3) => {
                    self.recording = None;
                    if self.over() {
                        return;
                    }
                    self.nested(|survey| {
                        type3.interpret(survey, props.transform, glyph.transform(), &props.paint);
                    });
                }
            }
        }
        if !outlines.elements().is_empty() {
            self.draw(&outlines, &props, draw_mode);
        }
    }

    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        self.recording = None;
        if self.over() {
            return;
        }
        let pixels = u64::from(image.width()) * u64::from(image.height());
        self.facts.largest_image = self.facts.largest_image.max(pixels);
        self.pixels(pixels);
        self.charge(OPERATION_WORK);
        self.mask(props.soft_mask.as_ref());
        // A stencil mask painted with a pattern fills the image's area with
        // it; the paint is only known after decoding (at the smallest size).
        if let Image::Stencil(stencil) = &image {
            let mut paint = None;
            stencil.with_stencil(
                |_, found| {
                    if let Paint::Pattern(_) = found {
                        paint = Some(found.clone());
                    }
                },
                Some((1, 1)),
            );
            if let Some(paint) = paint {
                let area = props.transform.transform_rect_bbox(Rect::new(
                    0.0,
                    0.0,
                    f64::from(image.width()),
                    f64::from(image.height()),
                ));
                self.paint(&paint, || area, false);
            }
        }
    }

    fn pop_clip(&mut self) {
        self.record(Recorder::pop_clip);
    }

    fn pop_transparency_group(&mut self) {
        self.record(Recorder::pop_group);
    }
}
