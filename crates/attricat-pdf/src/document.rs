//! The PDF writer: pages of text, vector drawing and images, with the fonts
//! embedded as subsets (Type0, Identity-H), so text in any script the fonts
//! cover prints and copies correctly.
//!
//! Coordinates are points measured from a page's top-left corner.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use miniz_oxide::deflate::compress_to_vec_zlib;

use crate::image::Image;
use crate::ttf::Font;

const HEADER: &[u8] = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n";
/// Objects 1 to 3 are the catalog, the page tree and the font dictionary.
const FIRST_FONT_OBJECT: u32 = 4;
/// A font takes five objects: file, descriptor, CID font, ToUnicode, Type0.
const OBJECTS_PER_FONT: u32 = 5;

/// A page's size in points.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PageSize {
    pub width: f64,
    pub height: f64,
}

impl PageSize {
    pub const A4: Self = Self::new(595.28, 841.89);
    pub const LETTER: Self = Self::new(612.0, 792.0);

    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }

    /// A size in millimetres, such as a label's.
    pub fn mm(width: f64, height: f64) -> Self {
        Self::new(mm(width), mm(height))
    }

    pub fn landscape(self) -> Self {
        Self::new(self.width.max(self.height), self.width.min(self.height))
    }
}

/// Millimetres in points.
pub fn mm(value: f64) -> f64 {
    value * 72.0 / 25.4
}

/// An RGB colour with components from 0 to 1.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Color {
    pub r: f64,
    pub g: f64,
    pub b: f64,
}

impl Color {
    pub const BLACK: Self = Self::gray(0.0);
    pub const WHITE: Self = Self::gray(1.0);

    /// A gray level: 0 is black, 1 white.
    pub const fn gray(level: f64) -> Self {
        Self::rgb(level, level, level)
    }

    pub const fn rgb(r: f64, g: f64, b: f64) -> Self {
        Self { r, g, b }
    }

    /// A colour from `0xRRGGBB`.
    pub fn hex(value: u32) -> Self {
        let part = |shift: u32| f64::from((value >> shift) & 0xff) / 255.0;
        Self::rgb(part(16), part(8), part(0))
    }

    fn operator(self, gray: &str, rgb: &str) -> String {
        if self.r == self.g && self.g == self.b {
            format!("{} {gray} ", num(self.r))
        } else {
            format!("{} {} {} {rgb} ", num(self.r), num(self.g), num(self.b))
        }
    }

    fn fill(self) -> String {
        self.operator("g", "rg")
    }

    fn stroke(self) -> String {
        self.operator("G", "RG")
    }
}

/// A line's width in points, its colour, and an optional dash pattern.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stroke {
    pub width: f64,
    pub color: Color,
    pub dash: Option<(f64, f64)>,
}

impl Stroke {
    pub const fn solid(width: f64, color: Color) -> Self {
        Self {
            width,
            color,
            dash: None,
        }
    }

    pub const fn dashed(width: f64, color: Color, on: f64, off: f64) -> Self {
        Self {
            width,
            color,
            dash: Some((on, off)),
        }
    }
}

/// One of a document's fonts, by the order it was added to [`Fonts`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Face(pub u8);

impl Face {
    /// The faces of [`Fonts::plex`].
    pub const REGULAR: Self = Self(0);
    pub const BOLD: Self = Self(1);
    pub const MONO: Self = Self(2);
}

/// The fonts a document may use. Only the glyphs of faces a document
/// actually draws with are embedded.
#[derive(Default)]
pub struct Fonts {
    faces: Vec<(String, Font)>,
}

impl Fonts {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a TrueType font (with `glyf` outlines) under its PostScript
    /// name, such as `IBMPlexSans-Regular`.
    pub fn add(&mut self, name: &str, data: &'static [u8]) -> Result<Face, String> {
        if self.faces.len() >= 16 {
            return Err("a document has at most 16 fonts".into());
        }
        let name: String = name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        if name.is_empty() {
            return Err("a font needs a name".into());
        }
        self.faces.push((name, Font::parse(data)?));
        Ok(Face(self.faces.len() as u8 - 1))
    }

    /// IBM Plex Sans Regular and SemiBold and IBM Plex Mono Regular, as
    /// [`Face::REGULAR`], [`Face::BOLD`] and [`Face::MONO`]. They cover
    /// Latin (including Central European), Cyrillic and Greek text.
    #[cfg(feature = "plex")]
    pub fn plex() -> Self {
        static SANS: &[u8] = include_bytes!("../fonts/IBMPlexSans-Regular.ttf");
        static BOLD: &[u8] = include_bytes!("../fonts/IBMPlexSans-SemiBold.ttf");
        static MONO: &[u8] = include_bytes!("../fonts/IBMPlexMono-Regular.ttf");
        let mut fonts = Self::new();
        for (name, data) in [
            ("IBMPlexSans-Regular", SANS),
            ("IBMPlexSans-SemiBold", BOLD),
            ("IBMPlexMono-Regular", MONO),
        ] {
            fonts.add(name, data).expect("the bundled fonts parse");
        }
        fonts
    }

    pub fn len(&self) -> usize {
        self.faces.len()
    }

    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    /// The font of a face. Panics for a face that was never added.
    pub fn font(&self, face: Face) -> &Font {
        &self.faces[usize::from(face.0)].1
    }

    /// The width of one line of text in points.
    pub fn width(&self, face: Face, text: &str, size: f64) -> f64 {
        self.font(face).width(text, size)
    }
}

/// An image added to a document, to draw on its pages.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ImageId(usize);

/// What has been written of a document that is produced in several steps,
/// such as one step per operation batch. It holds byte offsets and the
/// glyphs used so far, never page content, so it stays small enough for a
/// checkpoint: about 20 bytes a page as JSON, plus 10 for each distinct
/// character.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct StreamState {
    /// Bytes written so far.
    length: u64,
    /// The offset of each object after the reserved ones, in number order.
    objects: Vec<u64>,
    /// The object numbers of the pages.
    pages: Vec<u32>,
    /// For each face, the glyphs used and a character each stands for.
    used: Vec<BTreeMap<u16, u32>>,
    title: Option<String>,
}

impl StreamState {
    /// Bytes written so far: the size of the file up to here.
    pub fn length(&self) -> u64 {
        self.length
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }
}

struct Page {
    size: PageSize,
    ops: String,
    images: BTreeSet<usize>,
}

/// A PDF document being drawn.
///
/// [`finish`](Self::finish) returns the whole file. To produce a long
/// document in steps, [`flush`](Self::flush) each step's pages, keep the
/// returned [`StreamState`], continue from it with [`resume`](Self::resume),
/// and write the end of the file with [`close`]. The same pages drawn from
/// the same state always give the same bytes.
pub struct Document<'f> {
    fonts: &'f Fonts,
    pages: Vec<Page>,
    images: Vec<Image>,
    state: StreamState,
}

fn num(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if rounded == rounded.trunc() {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded}")
    }
}

fn first_free(fonts: &Fonts) -> u32 {
    FIRST_FONT_OBJECT + OBJECTS_PER_FONT * fonts.len() as u32
}

fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
    let compressed = compress_to_vec_zlib(data, 6);
    let mut out = format!(
        "<< {dict} /Filter /FlateDecode /Length {} >>\nstream\n",
        compressed.len()
    )
    .into_bytes();
    out.extend_from_slice(&compressed);
    out.extend_from_slice(b"\nendstream");
    out
}

fn object(out: &mut Vec<u8>, number: u32, body: &[u8]) {
    out.extend_from_slice(format!("{number} 0 obj\n").as_bytes());
    out.extend_from_slice(body);
    out.extend_from_slice(b"\nendobj\n");
}

impl<'f> Document<'f> {
    pub fn new(fonts: &'f Fonts) -> Self {
        Self::resume(fonts, StreamState::default())
    }

    /// Continues a document from the state a [`flush`](Self::flush)
    /// returned. `fonts` must be the same fonts in the same order.
    pub fn resume(fonts: &'f Fonts, mut state: StreamState) -> Self {
        state.used.resize(fonts.len(), BTreeMap::new());
        Self {
            fonts,
            pages: Vec::new(),
            images: Vec::new(),
            state,
        }
    }

    pub fn fonts(&self) -> &'f Fonts {
        self.fonts
    }

    /// The document's title in the file's properties.
    pub fn set_title(&mut self, title: &str) {
        self.state.title = Some(title.to_owned());
    }

    /// Adds a page and returns its index among the pages not yet flushed.
    pub fn add_page(&mut self, size: PageSize) -> usize {
        self.pages.push(Page {
            size,
            ops: String::new(),
            images: BTreeSet::new(),
        });
        self.pages.len() - 1
    }

    /// The pages added since the document was created or resumed.
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    #[cfg(test)]
    pub(crate) fn ops(&self, page: usize) -> &str {
        &self.pages[page].ops
    }

    pub fn page_size(&self, page: usize) -> PageSize {
        self.pages[page].size
    }

    fn stroke_state(out: &mut String, stroke: Stroke) {
        let _ = write!(out, "{} w {}", num(stroke.width), stroke.color.stroke());
        match stroke.dash {
            Some((on, off)) => {
                let _ = write!(out, "[{} {}] 0 d ", num(on), num(off));
            }
            None => out.push_str("[] 0 d "),
        }
    }

    /// One line of text with its left end at `x` and its baseline at `y`.
    /// Characters the face has no glyph for print as `?`; line breaks and
    /// tabs print as spaces.
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        page: usize,
        face: Face,
        size: f64,
        x: f64,
        y: f64,
        text: &str,
        color: Color,
    ) {
        let font = self.fonts.font(face);
        let used = &mut self.state.used[usize::from(face.0)];
        let mut hex = String::with_capacity(text.len() * 4);
        for c in text.chars() {
            let c = if c.is_control() { ' ' } else { c };
            let gid = font.glyph(c);
            used.entry(gid).or_insert(if font.has_glyph(c) {
                c as u32
            } else {
                '?' as u32
            });
            let _ = write!(hex, "{gid:04X}");
        }
        if hex.is_empty() {
            return;
        }
        let page = &mut self.pages[page];
        let _ = writeln!(
            page.ops,
            "BT {}/F{} {} Tf {} {} Td <{hex}> Tj ET",
            color.fill(),
            face.0,
            num(size),
            num(x),
            num(page.size.height - y)
        );
    }

    /// Text shortened with an ellipsis to fit `max_width`.
    #[allow(clippy::too_many_arguments)]
    pub fn text_fit(
        &mut self,
        page: usize,
        face: Face,
        size: f64,
        x: f64,
        y: f64,
        text: &str,
        max_width: f64,
        color: Color,
    ) {
        let fitted = crate::layout::fit(self.fonts.font(face), size, text, max_width);
        self.text(page, face, size, x, y, &fitted, color);
    }

    /// Text with its right end at `right`.
    #[allow(clippy::too_many_arguments)]
    pub fn text_right(
        &mut self,
        page: usize,
        face: Face,
        size: f64,
        right: f64,
        y: f64,
        text: &str,
        color: Color,
    ) {
        let width = self.fonts.width(face, text, size);
        self.text(page, face, size, right - width, y, text, color);
    }

    /// Text centred on `cx`.
    #[allow(clippy::too_many_arguments)]
    pub fn text_center(
        &mut self,
        page: usize,
        face: Face,
        size: f64,
        cx: f64,
        y: f64,
        text: &str,
        color: Color,
    ) {
        let width = self.fonts.width(face, text, size);
        self.text(page, face, size, cx - width / 2.0, y, text, color);
    }

    pub fn line(&mut self, page: usize, x1: f64, y1: f64, x2: f64, y2: f64, stroke: Stroke) {
        let page = &mut self.pages[page];
        let height = page.size.height;
        Self::stroke_state(&mut page.ops, stroke);
        let _ = writeln!(
            page.ops,
            "{} {} m {} {} l S",
            num(x1),
            num(height - y1),
            num(x2),
            num(height - y2)
        );
    }

    /// A rectangle with its top-left corner at `x`, `y`.
    #[allow(clippy::too_many_arguments)]
    pub fn rect(
        &mut self,
        page: usize,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        fill: Option<Color>,
        stroke: Option<Stroke>,
    ) {
        let page = &mut self.pages[page];
        let height = page.size.height;
        if let Some(stroke) = stroke {
            Self::stroke_state(&mut page.ops, stroke);
        }
        if let Some(color) = fill {
            page.ops.push_str(&color.fill());
        }
        let paint = match (fill.is_some(), stroke.is_some()) {
            (true, true) => "B",
            (true, false) => "f",
            (false, true) => "S",
            (false, false) => "n",
        };
        let _ = writeln!(
            page.ops,
            "{} {} {} {} re {paint}",
            num(x),
            num(height - y - h),
            num(w),
            num(h)
        );
    }

    /// Diagonal hatching inside a rectangle.
    #[allow(clippy::too_many_arguments)]
    pub fn hatch(
        &mut self,
        page: usize,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        spacing: f64,
        stroke: Stroke,
    ) {
        if w <= 0.0 || h <= 0.0 || spacing <= 0.0 {
            return;
        }
        let page = &mut self.pages[page];
        let height = page.size.height;
        let _ = writeln!(
            page.ops,
            "q {} {} {} {} re W n",
            num(x),
            num(height - y - h),
            num(w),
            num(h)
        );
        Self::stroke_state(&mut page.ops, stroke);
        let mut offset = -h;
        while offset < w {
            let _ = writeln!(
                page.ops,
                "{} {} m {} {} l S",
                num(x + offset),
                num(height - y - h),
                num(x + offset + h),
                num(height - y)
            );
            offset += spacing;
        }
        page.ops.push_str("Q\n");
    }

    pub fn circle(
        &mut self,
        page: usize,
        cx: f64,
        cy: f64,
        r: f64,
        fill: Option<Color>,
        stroke: Option<Stroke>,
    ) {
        let page = &mut self.pages[page];
        let k = 0.5523 * r;
        let y = page.size.height - cy;
        if let Some(stroke) = stroke {
            Self::stroke_state(&mut page.ops, stroke);
        }
        if let Some(color) = fill {
            page.ops.push_str(&color.fill());
        }
        let paint = match (fill.is_some(), stroke.is_some()) {
            (true, true) => "B",
            (true, false) => "f",
            (false, true) => "S",
            (false, false) => "n",
        };
        let _ = write!(page.ops, "{} {} m ", num(cx + r), num(y));
        for [x1, y1, x2, y2, x3, y3] in [
            [cx + r, y + k, cx + k, y + r, cx, y + r],
            [cx - k, y + r, cx - r, y + k, cx - r, y],
            [cx - r, y - k, cx - k, y - r, cx, y - r],
            [cx + k, y - r, cx + r, y - k, cx + r, y],
        ] {
            let _ = write!(
                page.ops,
                "{} {} {} {} {} {} c ",
                num(x1),
                num(y1),
                num(x2),
                num(y2),
                num(x3),
                num(y3)
            );
        }
        let _ = writeln!(page.ops, "{paint}");
    }

    /// Adds an image, to draw with [`image`](Self::image) on any page added
    /// before the next flush.
    pub fn add_image(&mut self, image: Image) -> ImageId {
        self.images.push(image);
        ImageId(self.images.len() - 1)
    }

    /// The width and height of an added image in pixels.
    pub fn image_size(&self, image: ImageId) -> (u32, u32) {
        let image = &self.images[image.0];
        (image.width, image.height)
    }

    /// Draws an image stretched to the rectangle whose top-left corner is
    /// at `x`, `y`.
    pub fn image(&mut self, page: usize, image: ImageId, x: f64, y: f64, w: f64, h: f64) {
        let page = &mut self.pages[page];
        page.images.insert(image.0);
        let _ = writeln!(
            page.ops,
            "q {} 0 0 {} {} {} cm /Im{} Do Q",
            num(w),
            num(h),
            num(x),
            num(page.size.height - y - h),
            image.0
        );
    }

    /// Writes the pages added so far, and the file's header before the
    /// first of them, and returns those bytes with the state to
    /// [`resume`](Self::resume) from or to [`close`] the file with.
    pub fn flush(self) -> (Vec<u8>, StreamState) {
        let Self {
            fonts,
            pages,
            images,
            mut state,
        } = self;
        let mut out = Vec::new();
        if state.length == 0 {
            out.extend_from_slice(HEADER);
        }
        let base = state.length;
        let first = first_free(fonts);
        let put = |out: &mut Vec<u8>, state: &mut StreamState, body: &[u8]| -> u32 {
            let number = first + state.objects.len() as u32;
            state.objects.push(base + out.len() as u64);
            object(out, number, body);
            number
        };
        let mut image_objects: BTreeMap<usize, u32> = BTreeMap::new();
        for page in &pages {
            let mut xobjects = String::new();
            for &index in &page.images {
                let number = match image_objects.get(&index) {
                    Some(&number) => number,
                    None => {
                        let number = put(&mut out, &mut state, &images[index].object());
                        image_objects.insert(index, number);
                        number
                    }
                };
                let _ = write!(xobjects, "/Im{index} {number} 0 R ");
            }
            let content = put(&mut out, &mut state, &stream("", page.ops.as_bytes()));
            let resources = if xobjects.is_empty() {
                "<< /Font 3 0 R >>".to_owned()
            } else {
                format!("<< /Font 3 0 R /XObject << {xobjects}>> >>")
            };
            let number = put(
                &mut out,
                &mut state,
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources {resources} /Contents {content} 0 R >>",
                    num(page.size.width),
                    num(page.size.height)
                )
                .as_bytes(),
            );
            state.pages.push(number);
        }
        state.length = base + out.len() as u64;
        (out, state)
    }

    /// The whole file, for a document that was never flushed; otherwise the
    /// rest of it.
    pub fn finish(self) -> Vec<u8> {
        let fonts = self.fonts;
        let (mut out, state) = self.flush();
        out.extend_from_slice(&close(fonts, state));
        out
    }
}

/// The end of a document produced in steps: its fonts, page tree and
/// cross-reference table, to write after every [`Document::flush`].
pub fn close(fonts: &Fonts, state: StreamState) -> Vec<u8> {
    let mut out = Vec::new();
    if state.length == 0 {
        out.extend_from_slice(HEADER);
    }
    let base = state.length;
    let first = first_free(fonts);
    let mut reserved: Vec<u64> = Vec::new();
    let mut put = |out: &mut Vec<u8>, body: &[u8]| {
        reserved.push(base + out.len() as u64);
        object(out, reserved.len() as u32, body);
    };

    put(&mut out, b"<< /Type /Catalog /Pages 2 0 R >>");
    let kids: Vec<String> = state.pages.iter().map(|n| format!("{n} 0 R")).collect();
    put(
        &mut out,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            kids.len()
        )
        .as_bytes(),
    );
    let mut font_dictionary = String::from("<< ");
    for index in 0..fonts.len() {
        if state.used.get(index).is_some_and(|used| !used.is_empty()) {
            let type0 = FIRST_FONT_OBJECT + OBJECTS_PER_FONT * index as u32 + 4;
            let _ = write!(font_dictionary, "/F{index} {type0} 0 R ");
        }
    }
    font_dictionary.push_str(">>");
    put(&mut out, font_dictionary.as_bytes());

    for (index, (base_name, font)) in fonts.faces.iter().enumerate() {
        let used = state.used.get(index).filter(|used| !used.is_empty());
        let Some(used) = used else {
            for _ in 0..OBJECTS_PER_FONT {
                put(&mut out, b"null");
            }
            continue;
        };
        let file = FIRST_FONT_OBJECT + OBJECTS_PER_FONT * index as u32;
        let (descriptor, cid, to_unicode) = (file + 1, file + 2, file + 3);
        let gids: BTreeSet<u16> = used.keys().copied().collect();
        let subset = font.subset(&gids);
        let name = format!("AAAAA{}+{base_name}", (b'A' + index as u8) as char);
        let scale = 1000.0 / f64::from(font.units_per_em);
        put(
            &mut out,
            &stream(&format!("/Length1 {}", subset.len()), &subset),
        );
        let b = font.bbox.map(|v| num(f64::from(v) * scale));
        put(
            &mut out,
            format!(
                "<< /Type /FontDescriptor /FontName /{name} /Flags 32 /FontBBox [{} {} {} {}] /ItalicAngle 0 /Ascent {} /Descent {} /CapHeight {} /StemV 80 /FontFile2 {file} 0 R >>",
                b[0],
                b[1],
                b[2],
                b[3],
                num(f64::from(font.ascent) * scale),
                num(f64::from(font.descent) * scale),
                num(f64::from(font.ascent) * scale * 0.7),
            )
            .as_bytes(),
        );
        let widths: String = gids
            .iter()
            .map(|&g| format!("{g} [{}]", num(font.advance(g))))
            .collect::<Vec<_>>()
            .join(" ");
        put(
            &mut out,
            format!(
                "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor} 0 R /DW 1000 /W [{widths}] /CIDToGIDMap /Identity >>"
            )
            .as_bytes(),
        );
        let mut cmap = String::from(
            "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
        );
        for chunk in used.iter().collect::<Vec<_>>().chunks(100) {
            let _ = writeln!(cmap, "{} beginbfchar", chunk.len());
            for (gid, c) in chunk {
                let _ = writeln!(cmap, "<{gid:04X}> <{}>", utf16_hex(char_of(**c)));
            }
            cmap.push_str("endbfchar\n");
        }
        cmap.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
        put(&mut out, &stream("", cmap.as_bytes()));
        put(
            &mut out,
            format!(
                "<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /DescendantFonts [{cid} 0 R] /ToUnicode {to_unicode} 0 R >>"
            )
            .as_bytes(),
        );
    }
    debug_assert_eq!(reserved.len() as u32 + 1, first);

    let mut offsets = reserved;
    offsets.extend_from_slice(&state.objects);
    let mut info = String::new();
    if let Some(title) = &state.title {
        let number = offsets.len() as u32 + 1;
        offsets.push(base + out.len() as u64);
        let hex: String = title.chars().map(utf16_hex).collect();
        object(
            &mut out,
            number,
            format!("<< /Title <FEFF{hex}> >>").as_bytes(),
        );
        info = format!(" /Info {number} 0 R");
    }

    let xref = base + out.len() as u64;
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1);
    for offset in &offsets {
        let _ = writeln!(table, "{offset:010} 00000 n ");
    }
    let _ = write!(
        table,
        "trailer\n<< /Size {} /Root 1 0 R{info} >>\nstartxref\n{xref}\n%%EOF\n",
        offsets.len() + 1
    );
    out.extend_from_slice(table.as_bytes());
    out
}

fn char_of(code: u32) -> char {
    char::from_u32(code).unwrap_or('?')
}

fn utf16_hex(c: char) -> String {
    let mut units = [0u16; 2];
    c.encode_utf16(&mut units)
        .iter()
        .map(|unit| format!("{unit:04X}"))
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Checks the cross-reference table: every entry points at its object.
    /// Returns the number of objects.
    pub(crate) fn check_xref(bytes: &[u8]) -> usize {
        assert!(bytes.starts_with(b"%PDF-1.7"));
        assert!(bytes.ends_with(b"%%EOF\n"));
        let find = |needle: &[u8]| {
            bytes
                .windows(needle.len())
                .rposition(|w| w == needle)
                .unwrap()
        };
        let start = find(b"startxref\n") + 10;
        let end = start + bytes[start..].iter().position(|&b| b == b'\n').unwrap();
        let xref_at: usize = std::str::from_utf8(&bytes[start..end])
            .unwrap()
            .parse()
            .unwrap();
        assert!(bytes[xref_at..].starts_with(b"xref"));
        let table = String::from_utf8_lossy(&bytes[xref_at..]).into_owned();
        let mut count = 0;
        for (index, line) in table
            .lines()
            .skip(3)
            .take_while(|l| l.ends_with(" n "))
            .enumerate()
        {
            let offset: usize = line[..10].parse().unwrap();
            assert!(
                bytes[offset..].starts_with(format!("{} 0 obj\n", index + 1).as_bytes()),
                "object {}",
                index + 1
            );
            count += 1;
        }
        assert!(table.contains(&format!("/Size {}", count + 1)));
        count
    }

    fn contains(bytes: &[u8], needle: &str) -> bool {
        bytes.windows(needle.len()).any(|w| w == needle.as_bytes())
    }

    fn sample_page(doc: &mut Document, label: &str) {
        let page = doc.add_page(PageSize::A4);
        doc.text(page, Face::BOLD, 18.0, 36.0, 60.0, label, Color::BLACK);
        doc.rect(
            page,
            36.0,
            80.0,
            200.0,
            30.0,
            Some(Color::hex(0xf2f2f2)),
            Some(Stroke::solid(1.0, Color::BLACK)),
        );
        doc.hatch(
            page,
            236.0,
            80.0,
            50.0,
            30.0,
            4.0,
            Stroke::solid(0.4, Color::gray(0.5)),
        );
        doc.circle(
            page,
            100.0,
            200.0,
            6.0,
            Some(Color::rgb(0.8, 0.1, 0.1)),
            None,
        );
        doc.line(
            page,
            36.0,
            230.0,
            300.0,
            230.0,
            Stroke::dashed(0.5, Color::BLACK, 3.0, 2.0),
        );
    }

    #[test]
    fn writes_a_document_whose_offsets_point_at_its_objects() {
        let fonts = Fonts::plex();
        let mut doc = Document::new(&fonts);
        doc.set_title("Karta cięcia");
        sample_page(&mut doc, "Karta cięcia — zażółć gęślą jaźń");
        let bytes = doc.finish();
        // 3 reserved, 15 font slots, content and page, the properties.
        assert_eq!(check_xref(&bytes), 3 + 15 + 2 + 1);
        assert!(contains(&bytes, "/Count 1"));
        assert!(contains(&bytes, "/F1 13 0 R"));
        // Only the face that was used is embedded.
        assert!(!contains(&bytes, "/F0 "));
        assert!(contains(&bytes, "IBMPlexSans-SemiBold"));
        assert!(!contains(&bytes, "IBMPlexMono-Regular"));
        assert!(contains(&bytes, "/Title <FEFF004B"));
        assert!(bytes.len() < 12_000, "{} bytes", bytes.len());
    }

    #[test]
    fn an_empty_document_is_still_a_valid_file() {
        let fonts = Fonts::plex();
        let bytes = Document::new(&fonts).finish();
        assert_eq!(check_xref(&bytes), 18);
        assert!(contains(&bytes, "/Count 0"));
    }

    #[test]
    fn a_document_flushed_in_steps_equals_one_written_at_once() {
        let fonts = Fonts::plex();
        let labels = ["Pierwsza", "Druga — łódź", "Trzecia"];

        let mut whole = Document::new(&fonts);
        for label in labels {
            sample_page(&mut whole, label);
        }
        let whole = whole.finish();

        let mut stepped = Vec::new();
        let mut state = StreamState::default();
        for label in labels {
            // The state survives a checkpoint.
            let saved = serde_json::to_string(&state).unwrap();
            assert!(saved.len() < 2_000, "{} bytes of state", saved.len());
            let mut doc = Document::resume(&fonts, serde_json::from_str(&saved).unwrap());
            sample_page(&mut doc, label);
            let (bytes, next) = doc.flush();
            assert_eq!(next.length(), (stepped.len() + bytes.len()) as u64);
            stepped.extend_from_slice(&bytes);
            state = next;
        }
        assert_eq!(state.page_count(), 3);
        stepped.extend_from_slice(&close(&fonts, state));

        assert_eq!(check_xref(&stepped), 3 + 15 + 6);
        assert!(contains(&stepped, "/Count 3"));
        // Pages are the same; only where the fonts sit in the file differs.
        assert_eq!(stepped.len(), whole.len());
    }

    #[test]
    fn replaying_a_step_gives_the_same_bytes() {
        let fonts = Fonts::plex();
        let mut first = Document::new(&fonts);
        sample_page(&mut first, "Raz");
        let (_, state) = first.flush();
        let step = |state: StreamState| {
            let mut doc = Document::resume(&fonts, state);
            sample_page(&mut doc, "Dwa");
            doc.flush()
        };
        assert_eq!(step(state.clone()), step(state));
    }

    #[test]
    fn pages_keep_their_own_size() {
        let fonts = Fonts::plex();
        let mut doc = Document::new(&fonts);
        let label = doc.add_page(PageSize::mm(100.0, 50.0));
        doc.text(label, Face::MONO, 9.0, 10.0, 20.0, "ABC-1", Color::BLACK);
        doc.add_page(PageSize::A4.landscape());
        assert_eq!(doc.page_size(1), PageSize::new(841.89, 595.28));
        let bytes = doc.finish();
        assert!(contains(&bytes, "/MediaBox [0 0 283.46 141.73]"));
        assert!(contains(&bytes, "/MediaBox [0 0 841.89 595.28]"));
        // 141.73 - 20: the baseline is measured from the top.
        assert_eq!(check_xref(&bytes), 3 + 15 + 4);
    }

    #[test]
    fn an_image_is_written_once_and_named_on_each_page_that_draws_it() {
        let fonts = Fonts::plex();
        let mut doc = Document::new(&fonts);
        let image = doc.add_image(Image::jpeg(crate::image::tests::tiny_jpeg()).unwrap());
        assert_eq!(doc.image_size(image), (3, 2));
        for _ in 0..2 {
            let page = doc.add_page(PageSize::A4);
            doc.image(page, image, 36.0, 36.0, 90.0, 60.0);
        }
        let bytes = doc.finish();
        // One image, two contents, two pages.
        assert_eq!(check_xref(&bytes), 3 + 15 + 5);
        assert_eq!(bytes.windows(10).filter(|w| w == b"/DCTDecode").count(), 1);
        assert!(contains(&bytes, "/XObject << /Im0 19 0 R >>"));
    }

    #[test]
    fn colours_use_the_gray_operators_when_they_can() {
        assert_eq!(Color::gray(0.5).fill(), "0.5 g ");
        assert_eq!(Color::hex(0xff0000).stroke(), "1 0 0 RG ");
        assert_eq!(num(12.0), "12");
        assert_eq!(num(0.126), "0.13");
    }
}
