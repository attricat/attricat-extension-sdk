//! Laying text out: wrapping it to a width, and a [`Flow`] that sets
//! paragraphs, rules, tables and images one under another and starts a new
//! page when the current one is full.

use std::ops::Range;

use crate::document::{Color, Document, Face, ImageId, PageSize, Stroke};
use crate::ttf::Font;

/// Breaks text into lines no wider than `max_width`, at spaces where it
/// can and inside a word that is wider than a line by itself. Line breaks in
/// the text are kept; an empty line stays an empty line.
pub fn wrap(font: &Font, size: f64, text: &str, max_width: f64) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let paragraph = paragraph.trim_end_matches('\r');
        let mut line = String::new();
        let mut line_width = 0.0;
        let space = font.width(" ", size);
        for word in paragraph.split_whitespace() {
            let word_width = font.width(word, size);
            if !line.is_empty() && line_width + space + word_width <= max_width {
                line.push(' ');
                line.push_str(word);
                line_width += space + word_width;
                continue;
            }
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            if word_width <= max_width {
                line.push_str(word);
                line_width = word_width;
                continue;
            }
            // A word wider than the line: break it between characters.
            line_width = 0.0;
            for c in word.chars() {
                let width = font.advance(font.glyph(c)) * size / 1000.0;
                if !line.is_empty() && line_width + width > max_width {
                    lines.push(std::mem::take(&mut line));
                    line_width = 0.0;
                }
                line.push(c);
                line_width += width;
            }
        }
        lines.push(line);
    }
    lines
}

/// The text, shortened with an ellipsis when it is wider than `max_width`.
pub fn fit(font: &Font, size: f64, text: &str, max_width: f64) -> String {
    if font.width(text, size) <= max_width {
        return text.to_owned();
    }
    let ellipsis = font.width("…", size);
    let mut width = 0.0;
    let mut fitted = String::new();
    for c in text.chars() {
        width += font.advance(font.glyph(c)) * size / 1000.0;
        if width + ellipsis > max_width {
            break;
        }
        fitted.push(c);
    }
    format!("{}…", fitted.trim_end())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// How a run of text is set.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TextStyle {
    pub face: Face,
    pub size: f64,
    pub color: Color,
    /// The height of a line as a multiple of the size.
    pub line_height: f64,
    pub align: Align,
}

impl TextStyle {
    pub const fn new(face: Face, size: f64) -> Self {
        Self {
            face,
            size,
            color: Color::BLACK,
            line_height: 1.4,
            align: Align::Left,
        }
    }

    pub const fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    pub const fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    pub const fn line_height(mut self, line_height: f64) -> Self {
        self.line_height = line_height;
        self
    }

    fn line(&self) -> f64 {
        self.size * self.line_height
    }

    /// The baseline's distance below the top of a line.
    fn baseline(&self) -> f64 {
        (self.line() - self.size) / 2.0 + self.size * 0.8
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Margins {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

impl Margins {
    pub const fn all(value: f64) -> Self {
        Self {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }
}

/// A table column: its share of the table's width and how its cells align.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Column {
    pub weight: f64,
    pub align: Align,
}

impl Column {
    pub const fn new(weight: f64) -> Self {
        Self {
            weight,
            align: Align::Left,
        }
    }

    pub const fn right(weight: f64) -> Self {
        Self {
            weight,
            align: Align::Right,
        }
    }
}

/// A table whose cells wrap. Its header row is repeated on each page the
/// table continues on.
#[derive(Clone, Debug)]
pub struct Table {
    pub columns: Vec<Column>,
    pub header: Option<Vec<String>>,
    pub rows: Vec<Vec<String>>,
    pub style: TextStyle,
    pub header_style: TextStyle,
    /// Space around each cell's text.
    pub padding: f64,
    /// The line under each row.
    pub rule: Stroke,
    pub header_fill: Option<Color>,
}

impl Table {
    pub fn new(columns: Vec<Column>) -> Self {
        Self {
            columns,
            header: None,
            rows: Vec::new(),
            style: TextStyle::new(Face::REGULAR, 9.0),
            header_style: TextStyle::new(Face::BOLD, 9.0),
            padding: 4.0,
            rule: Stroke::solid(0.5, Color::gray(0.8)),
            header_fill: Some(Color::gray(0.95)),
        }
    }
}

/// Sets content one under another between a page's margins, adding pages of
/// the same size as they fill up.
pub struct Flow<'d, 'f> {
    doc: &'d mut Document<'f>,
    size: PageSize,
    margins: Margins,
    first_page: usize,
    page: usize,
    y: f64,
}

impl<'d, 'f> Flow<'d, 'f> {
    /// Starts on a new page of the document.
    pub fn new(doc: &'d mut Document<'f>, size: PageSize, margins: Margins) -> Self {
        let page = doc.add_page(size);
        Self {
            doc,
            size,
            margins,
            first_page: page,
            page,
            y: margins.top,
        }
    }

    /// The document, to draw on the current page directly.
    pub fn doc(&mut self) -> &mut Document<'f> {
        self.doc
    }

    /// The page content is being set on.
    pub fn page(&self) -> usize {
        self.page
    }

    /// The pages this flow has filled so far.
    pub fn pages(&self) -> Range<usize> {
        self.first_page..self.page + 1
    }

    /// Where the next content starts, measured from the top of the page.
    pub fn y(&self) -> f64 {
        self.y
    }

    /// The width between the margins.
    pub fn width(&self) -> f64 {
        self.size.width - self.margins.left - self.margins.right
    }

    /// The height left on the current page.
    pub fn remaining(&self) -> f64 {
        (self.size.height - self.margins.bottom - self.y).max(0.0)
    }

    pub fn page_break(&mut self) {
        self.page = self.doc.add_page(self.size);
        self.y = self.margins.top;
    }

    /// Starts a new page unless `height` still fits on this one. Content
    /// taller than a whole page stays where it is and overflows.
    pub fn ensure(&mut self, height: f64) {
        if height > self.remaining() && self.y > self.margins.top {
            self.page_break();
        }
    }

    /// Vertical space, dropped at the top of a page.
    pub fn space(&mut self, height: f64) {
        if self.y > self.margins.top {
            self.y += height;
        }
    }

    /// A paragraph, wrapped to the width and broken across pages between
    /// lines.
    pub fn text(&mut self, text: &str, style: &TextStyle) {
        let font = self.doc.fonts().font(style.face);
        let lines = wrap(font, style.size, text, self.width());
        for line in lines {
            self.ensure(style.line());
            self.aligned(&line, style, self.margins.left, self.width(), self.y);
            self.y += style.line();
        }
    }

    /// Paragraphs that stay together: a new page starts first when they do
    /// not all fit on this one, as for a heading and the line under it.
    pub fn keep_together(&mut self, parts: &[(&str, &TextStyle)]) {
        let width = self.width();
        let height: f64 = parts
            .iter()
            .map(|(text, style)| {
                let font = self.doc.fonts().font(style.face);
                wrap(font, style.size, text, width).len() as f64 * style.line()
            })
            .sum();
        self.ensure(height);
        for (text, style) in parts {
            self.text(text, style);
        }
    }

    fn aligned(&mut self, line: &str, style: &TextStyle, x: f64, width: f64, top: f64) {
        let y = top + style.baseline();
        let (doc, page) = (&mut *self.doc, self.page);
        match style.align {
            Align::Left => doc.text(page, style.face, style.size, x, y, line, style.color),
            Align::Center => doc.text_center(
                page,
                style.face,
                style.size,
                x + width / 2.0,
                y,
                line,
                style.color,
            ),
            Align::Right => doc.text_right(
                page,
                style.face,
                style.size,
                x + width,
                y,
                line,
                style.color,
            ),
        }
    }

    /// A horizontal line across the width, with `space` above and below.
    pub fn rule(&mut self, stroke: Stroke, space: f64) {
        self.ensure(space * 2.0 + stroke.width);
        self.space(space);
        let (left, right) = (self.margins.left, self.margins.left + self.width());
        self.doc
            .line(self.page, left, self.y, right, self.y, stroke);
        self.y += stroke.width + space;
    }

    /// An image scaled to fit `max_width` (at most the flow's width) and
    /// `max_height`, never enlarged past one point a pixel.
    pub fn image(&mut self, image: ImageId, max_width: f64, max_height: f64, align: Align) {
        let (pixel_width, pixel_height) = self.doc.image_size(image);
        let (pixel_width, pixel_height) = (f64::from(pixel_width), f64::from(pixel_height));
        let max_width = max_width.min(self.width());
        let page_height = self.size.height - self.margins.top - self.margins.bottom;
        let max_height = max_height.min(page_height);
        let scale = (max_width / pixel_width)
            .min(max_height / pixel_height)
            .min(1.0);
        let (width, height) = (pixel_width * scale, pixel_height * scale);
        self.ensure(height);
        let x = self.margins.left
            + match align {
                Align::Left => 0.0,
                Align::Center => (self.width() - width) / 2.0,
                Align::Right => self.width() - width,
            };
        self.doc.image(self.page, image, x, self.y, width, height);
        self.y += height;
    }

    fn row(&mut self, table: &Table, widths: &[f64], cells: &[String], header: bool) {
        let style = if header {
            &table.header_style
        } else {
            &table.style
        };
        let font = self.doc.fonts().font(style.face);
        let wrapped: Vec<Vec<String>> = widths
            .iter()
            .enumerate()
            .map(|(index, width)| {
                let text = cells.get(index).map(String::as_str).unwrap_or_default();
                wrap(
                    font,
                    style.size,
                    text,
                    (width - table.padding * 2.0).max(1.0),
                )
            })
            .collect();
        let lines = wrapped.iter().map(Vec::len).max().unwrap_or(1).max(1);
        let height = lines as f64 * style.line() + table.padding * 2.0;
        if !header && height > self.remaining() && self.y > self.margins.top {
            self.page_break();
            if let Some(cells) = &table.header {
                self.row(table, widths, cells, true);
            }
        }
        let (left, top) = (self.margins.left, self.y);
        if header && let Some(fill) = table.header_fill {
            self.doc.rect(
                self.page,
                left,
                top,
                widths.iter().sum(),
                height,
                Some(fill),
                None,
            );
        }
        let mut x = left;
        for (index, lines) in wrapped.iter().enumerate() {
            let cell = TextStyle {
                align: table.columns[index].align,
                ..*style
            };
            for (line_index, line) in lines.iter().enumerate() {
                self.aligned(
                    line,
                    &cell,
                    x + table.padding,
                    widths[index] - table.padding * 2.0,
                    top + table.padding + line_index as f64 * style.line(),
                );
            }
            x += widths[index];
        }
        self.y = top + height;
        self.doc
            .line(self.page, left, self.y, x, self.y, table.rule);
    }

    /// A table across the width. A row never splits across pages.
    pub fn table(&mut self, table: &Table) {
        let total: f64 = table.columns.iter().map(|column| column.weight).sum();
        if table.columns.is_empty() || total <= 0.0 {
            return;
        }
        let widths: Vec<f64> = table
            .columns
            .iter()
            .map(|column| self.width() * column.weight / total)
            .collect();
        if let Some(cells) = &table.header {
            // Keep the header with the first row.
            self.ensure((table.header_style.line() + table.style.line()) + table.padding * 4.0);
            self.row(table, &widths, cells, true);
        }
        for cells in &table.rows {
            self.row(table, &widths, cells, false);
        }
    }
}

/// Sets a footer on each page of `pages`: `left` at the left margin and
/// `label(number, total)`, with numbers counted from 1, at the right one,
/// both with their baseline `bottom` points above the page's lower edge.
pub fn footer(
    doc: &mut Document,
    pages: Range<usize>,
    margins: Margins,
    bottom: f64,
    style: &TextStyle,
    left: &str,
    label: impl Fn(usize, usize) -> String,
) {
    let total = pages.len();
    for (index, page) in pages.enumerate() {
        let size = doc.page_size(page);
        let y = size.height - bottom;
        if !left.is_empty() {
            doc.text(
                page,
                style.face,
                style.size,
                margins.left,
                y,
                left,
                style.color,
            );
        }
        let text = label(index + 1, total);
        doc.text_right(
            page,
            style.face,
            style.size,
            size.width - margins.right,
            y,
            &text,
            style.color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Fonts;

    #[test]
    fn wraps_at_spaces_and_inside_words_that_are_too_long() {
        let fonts = Fonts::plex();
        let font = fonts.font(Face::REGULAR);
        let width = font.width("zażółć gęślą", 10.0) + 0.01;
        assert_eq!(
            wrap(font, 10.0, "zażółć gęślą jaźń", width),
            ["zażółć gęślą", "jaźń"]
        );
        assert_eq!(
            wrap(font, 10.0, "a\n\n  b  c  \r\nd", 500.0),
            ["a", "", "b c", "d"]
        );
        assert_eq!(wrap(font, 10.0, "", 500.0), [""]);
        let narrow = font.width("WWW", 10.0) + 0.01;
        assert_eq!(
            wrap(font, 10.0, "WWWWWWWW i", narrow),
            ["WWW", "WWW", "WW i"]
        );
        for line in wrap(font, 10.0, &"lorem ipsum dolor ".repeat(40), 200.0) {
            assert!(font.width(&line, 10.0) <= 200.0, "{line}");
        }
    }

    #[test]
    fn fits_text_with_an_ellipsis() {
        let fonts = Fonts::plex();
        let font = fonts.font(Face::REGULAR);
        assert_eq!(fit(font, 10.0, "short", 500.0), "short");
        let fitted = fit(font, 10.0, "a rather long product name", 60.0);
        assert!(fitted.ends_with('…') && fitted.len() < 20, "{fitted}");
        assert!(font.width(&fitted, 10.0) <= 60.0);
    }

    #[test]
    fn a_flow_adds_pages_as_text_fills_them() {
        let fonts = Fonts::plex();
        let mut doc = Document::new(&fonts);
        let style = TextStyle::new(Face::REGULAR, 10.0);
        let margins = Margins::all(36.0);
        let mut flow = Flow::new(&mut doc, PageSize::A4, margins);
        // 14 pt a line in 769.89 pt: 54 lines a page.
        flow.text(&vec!["line"; 120].join("\n"), &style);
        assert_eq!(flow.pages(), 0..3);
        assert!((flow.y() - (36.0 + 12.0 * 14.0)).abs() < 1e-6);
        flow.space(20.0);
        flow.ensure(10_000.0);
        assert_eq!(flow.pages(), 0..4);
        // A new page drops leading space and never breaks twice.
        flow.space(20.0);
        flow.ensure(10_000.0);
        assert_eq!(flow.pages(), 0..4);
        assert_eq!(flow.y(), 36.0);
        let pages = flow.pages();
        footer(
            &mut doc,
            pages,
            margins,
            20.0,
            &style,
            "Template",
            |n, total| format!("{n} / {total}"),
        );
        crate::document::tests::check_xref(&doc.finish());
    }

    #[test]
    fn a_table_repeats_its_header_on_each_page() {
        let fonts = Fonts::plex();
        let mut doc = Document::new(&fonts);
        let mut table = Table::new(vec![Column::new(3.0), Column::right(1.0)]);
        table.header = Some(vec!["Pozycja".into(), "Ilość".into()]);
        table.rows = (0..80)
            .map(|n| vec![format!("Profil aluminiowy {n}"), format!("{n}")])
            .collect();
        let mut flow = Flow::new(&mut doc, PageSize::A4, Margins::all(36.0));
        flow.table(&table);
        // 20.6 pt a row: 37 fit on a page, one of them the header.
        assert_eq!(flow.pages(), 0..3);
        for page in 0..3 {
            let ops = doc.ops(page);
            assert_eq!(ops.matches("0.95 g ").count(), 1, "page {page}");
            assert_eq!(ops.matches(" re f").count(), 1, "page {page}");
        }
    }

    #[test]
    fn a_tall_row_moves_to_the_next_page_whole() {
        let fonts = Fonts::plex();
        let mut doc = Document::new(&fonts);
        let mut table = Table::new(vec![Column::new(1.0)]);
        table.rows = vec![vec!["x\n".repeat(30).trim_end().to_owned()]];
        let mut flow = Flow::new(&mut doc, PageSize::A4, Margins::all(36.0));
        flow.text(
            &vec!["line"; 40].join("\n"),
            &TextStyle::new(Face::REGULAR, 10.0),
        );
        flow.table(&table);
        assert_eq!(flow.pages(), 0..2);
        assert!((flow.y() - (36.0 + 30.0 * 12.6 + 8.0)).abs() < 1e-6);
    }

    #[test]
    fn an_image_is_scaled_down_to_fit_but_never_up() {
        let fonts = Fonts::plex();
        let mut doc = Document::new(&fonts);
        let image =
            doc.add_image(crate::image::Image::jpeg(crate::image::tests::tiny_jpeg()).unwrap());
        let mut flow = Flow::new(&mut doc, PageSize::A4, Margins::all(36.0));
        flow.image(image, 200.0, 200.0, Align::Center);
        assert_eq!(flow.y(), 38.0);
        flow.image(image, 1.5, 200.0, Align::Left);
        assert_eq!(flow.y(), 39.0);
    }
}
