//! A small PDF writer for Attricat extension server components.
//!
//! It has no dependencies beyond a deflate implementation, compiles to
//! `wasm32-unknown-unknown`, and always writes the same bytes for the same
//! calls, so an operation batch that is replayed appends an identical piece.
//!
//! - [`Document`] draws text, lines, shapes and JPEG images on pages of any
//!   size, with coordinates in points from the top-left corner.
//! - [`Fonts`] holds the TrueType fonts a document uses. Each is embedded as
//!   a subset of the glyphs drawn, so text in any script the fonts cover
//!   prints and can be copied and searched. [`Fonts::plex`] brings IBM Plex.
//! - [`Flow`] sets paragraphs, rules, images and [`Table`]s one under
//!   another and adds pages as they fill; [`wrap`] and [`fit`] do the
//!   measuring for layouts of your own.
//! - [`StreamState`] lets a long document be written over several operation
//!   batches: see [`Document::flush`].
//!
//! ```
//! use attricat_pdf::{Document, Face, Flow, Fonts, Margins, PageSize, TextStyle};
//!
//! let fonts = Fonts::plex();
//! let mut doc = Document::new(&fonts);
//! let mut flow = Flow::new(&mut doc, PageSize::A4, Margins::all(48.0));
//! flow.text("Karta produktu", &TextStyle::new(Face::BOLD, 18.0));
//! flow.space(8.0);
//! flow.text("Zażółć gęślą jaźń.", &TextStyle::new(Face::REGULAR, 10.0));
//! let bytes = doc.finish();
//! assert!(bytes.starts_with(b"%PDF-1.7"));
//! ```
//!
//! Text is set left to right, one glyph a character: there is no kerning,
//! ligature substitution, bidirectional reordering or complex-script
//! shaping.

mod document;
mod image;
mod layout;
mod ttf;

pub use document::{
    Color, Document, Face, Fonts, ImageId, PageSize, StreamState, Stroke, close, mm,
};
pub use image::Image;
pub use layout::{Align, Column, Flow, Margins, Table, TextStyle, fit, footer, wrap};
pub use ttf::Font;
