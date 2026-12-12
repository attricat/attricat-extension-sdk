# PDF documents

Render PDFs in a server component with the `attricat-pdf` crate: embedded Unicode fonts, drawing, JPEG images, wrapped text and tables, and documents written over several operation batches.

A server component has no file system, no system fonts and 32 MiB of memory, and an operation must append the same bytes when a batch is replayed. `attricat-pdf` is a PDF writer built for that: it depends only on a deflate implementation, compiles to `wasm32-unknown-unknown`, and writes the same bytes for the same calls.

```toml
[dependencies]
attricat-pdf = { git = "https://github.com/attricat/attricat-extension-sdk" }
```

Pin a release with `tag = "v…"`.

## Draw a document

```rust
use attricat_pdf::{Color, Document, Face, Fonts, PageSize, Stroke};

let fonts = Fonts::plex();
let mut doc = Document::new(&fonts);
doc.set_title("Etykieta ABC-1");
let page = doc.add_page(PageSize::mm(100.0, 50.0));
doc.text(page, Face::BOLD, 14.0, 12.0, 24.0, "Łożysko kulkowe 6204", Color::BLACK);
doc.text(page, Face::MONO, 9.0, 12.0, 40.0, "ABC-1", Color::gray(0.4));
doc.line(page, 12.0, 48.0, 270.0, 48.0, Stroke::solid(0.5, Color::BLACK));
let bytes: Vec<u8> = doc.finish();
```

Coordinates are points (1/72 inch) from a page's top-left corner; `mm()` converts millimetres. Text is placed by its baseline. Each page has its own size: `PageSize::A4`, `PageSize::LETTER`, `PageSize::mm(w, h)`, any of them `.landscape()`.

| Call | Draws |
| --- | --- |
| `text`, `text_right`, `text_center` | One line of text from its left end, to its right end, or centred. |
| `text_fit` | One line shortened with `…` to a width. |
| `line`, `rect`, `circle` | Shapes, each with an optional fill `Color` and `Stroke` (width, colour, dash). |
| `hatch` | Diagonal hatching inside a rectangle. |
| `add_image`, `image` | A JPEG, added once and drawn on any number of pages. |

## Fonts

`Fonts::plex()` brings IBM Plex Sans Regular (`Face::REGULAR`) and SemiBold (`Face::BOLD`) and IBM Plex Mono Regular (`Face::MONO`), which cover Latin including Central European letters, Cyrillic and Greek. They are licensed under the SIL Open Font License ([`fonts/OFL.txt`](../crates/attricat-pdf/fonts/OFL.txt)) and add about 450 KiB to a component; turn the `plex` feature off to leave them out.

To use other fonts, add TrueType files with `glyf` outlines, in the order their `Face` numbers should follow:

```rust
static NOTO: &[u8] = include_bytes!("../fonts/NotoSans-Regular.ttf");

let mut fonts = Fonts::new();
let regular = fonts.add("NotoSans-Regular", NOTO)?;
```

A document embeds only the faces it draws with, and of those only the glyphs it uses, so a page of text adds a few kilobytes per face. Text can be copied and searched. A character a face has no glyph for prints as `?`; check with `fonts.font(face).has_glyph(c)`.

Text is set left to right, one glyph a character. There is no kerning, ligature substitution, bidirectional reordering or complex-script shaping, so Arabic, Hebrew and Indic scripts do not render correctly.

## Flow text and tables

A `Flow` sets content one under another between a page's margins and starts a new page when the current one is full:

```rust
use attricat_pdf::{Column, Flow, Margins, Table, TextStyle, footer};

let margins = Margins::all(48.0);
let body = TextStyle::new(Face::REGULAR, 10.0);
let mut flow = Flow::new(&mut doc, PageSize::A4, margins);
flow.text("Karta produktu", &TextStyle::new(Face::BOLD, 20.0));
flow.rule(Stroke::solid(0.5, Color::gray(0.7)), 8.0);
flow.text(&description, &body);
flow.space(12.0);

let mut table = Table::new(vec![Column::new(3.0), Column::right(1.0)]);
table.header = Some(vec!["Pozycja".into(), "Ilość".into()]);
table.rows = lines;
flow.table(&table);

let pages = flow.pages();
footer(&mut doc, pages, margins, 28.0, &body, "Karta produktu", |page, total| {
    format!("{page} / {total}")
});
```

- `text` wraps a paragraph to the width, keeps the line breaks it contains, and breaks across pages between lines. `keep_together` moves several paragraphs, such as a heading and the line under it, to the next page as one.
- `table` divides the width among columns by weight, wraps each cell, never splits a row across pages, and repeats the header row on each page it continues on.
- `image` scales an image down to fit a width and height.
- `footer` runs after the content, when the number of pages is known.
- `flow.doc()` and `flow.page()` give the document and current page for drawing of your own; `flow.y()` is where the next content starts.

For layouts of your own, `wrap(font, size, text, width)` returns the lines and `fit` shortens one.

## Images

`Image::jpeg(bytes)` takes a baseline or progressive JPEG in gray, RGB or CMYK and embeds it as it is, so it costs its own size in memory and in the file. Other formats are refused. `transfer.open-record-file` copies a record's file into the run, to read with `artifacts.open-input`; see [File transfers](operations.md#file-transfers).

## Write a document as an operation output

`artifacts.append-output` takes at most 65,536 bytes per output in one batch, and a replayed batch must append the same bytes. Two patterns follow from that.

**Render again, append a slice.** For a document whose input fits in the checkpoint, render the whole file in each batch and append the next piece:

```rust
let bytes = render(&checkpoint.captured);          // the same bytes every time
let end = (checkpoint.offset + 65_536).min(bytes.len());
artifacts::append_output(&name, "application/pdf", &request.batch_key, &bytes[checkpoint.offset..end])?;
checkpoint.offset = end;
if end == bytes.len() {
    checkpoint.artifact = Some(artifacts::finalize_output(&name)?);
}
```

**Write it in steps.** For a document of many records, whose input does not fit in a checkpoint, draw a few pages per batch and keep only the writer's `StreamState`:

```rust
let mut doc = Document::resume(&fonts, checkpoint.pdf.clone());
draw_record(&mut doc, &captured);                  // adds this record's pages
let (bytes, state) = doc.flush();
artifacts::append_output(&name, "application/pdf", &request.batch_key, &bytes)?;
checkpoint.pdf = state;
```

and after the last record:

```rust
let bytes = attricat_pdf::close(&fonts, checkpoint.pdf.clone());
artifacts::append_output(&name, "application/pdf", &request.batch_key, &bytes)?;
artifacts::finalize_output(&name)?;
```

`StreamState` is serializable (the `serde` feature, on by default) and holds byte offsets and the glyphs used so far, never page content: about 20 bytes a page as JSON, plus 10 for each distinct character. A step replayed from the same state gives the same bytes. `close` writes the fonts, so it grows with the number of distinct characters, typically 10 to 30 KiB; when a step's pages or the close could pass 65,536 bytes, append them over several batches as in the first pattern, with the state saved before the step in the checkpoint.

Capture what a record contributes once and keep it in the checkpoint, as [interactive operations](operations.md#interactive-operations) describe, so that a record edited during the run cannot change a replayed step.
