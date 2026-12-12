//! Writes a sample document: `cargo run --example sample -- out.pdf`.

use attricat_pdf::{
    Align, Color, Column, Document, Face, Flow, Fonts, Margins, PageSize, Stroke, Table, TextStyle,
    footer,
};

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "sample.pdf".into());
    let fonts = Fonts::plex();
    let mut doc = Document::new(&fonts);
    doc.set_title("Karta produktu");
    let margins = Margins::all(48.0);
    let body = TextStyle::new(Face::REGULAR, 10.0);
    let muted = TextStyle::new(Face::REGULAR, 8.0).color(Color::gray(0.45));

    let mut flow = Flow::new(&mut doc, PageSize::A4, margins);
    flow.text("Karta produktu", &TextStyle::new(Face::BOLD, 20.0));
    flow.text("Profil aluminiowy 40 × 40 · ABC-1250", &muted);
    flow.rule(Stroke::solid(0.75, Color::hex(0x1f6feb)), 8.0);
    flow.text(
        "Zażółć gęślą jaźń. Profil z anodowanego aluminium do lekkich konstrukcji ramowych, \
         cięty na wymiar z dokładnością do 0,5 mm. Dostępny w odcinkach do 6 m; resztki \
         wracają na stan jako osobne pozycje magazynowe.",
        &body,
    );
    flow.space(12.0);
    flow.text("Parametry", &TextStyle::new(Face::BOLD, 12.0));
    flow.space(4.0);
    let mut table = Table::new(vec![Column::new(2.0), Column::new(3.0), Column::right(1.0)]);
    table.header = Some(vec!["Parametr".into(), "Opis".into(), "Wartość".into()]);
    table.rows = (1..=45)
        .map(|n| {
            vec![
                format!("Parametr {n}"),
                if n % 7 == 0 {
                    "Dłuższy opis, który nie mieści się w jednej linii komórki i musi zostać \
                     złamany na kilka wierszy."
                        .into()
                } else {
                    "Opis".into()
                },
                format!("{},{:02} mm", n * 12, n % 100),
            ]
        })
        .collect();
    flow.table(&table);
    flow.space(12.0);
    flow.text("Wygenerowano z Attricat.", &muted.align(Align::Right));
    let pages = flow.pages();
    footer(
        &mut doc,
        pages,
        margins,
        28.0,
        &muted,
        "Karta produktu · ABC-1250",
        |page, total| format!("{page} / {total}"),
    );
    let bytes = doc.finish();
    println!("{} bytes", bytes.len());
    std::fs::write(path, bytes).unwrap();
}
