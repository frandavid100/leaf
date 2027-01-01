//! The workbook of a chart written from its model: the table that other programs open to change
//! the chart's data. Names are in row 1, categories in column A and each series in a column.

use craft_wordmodel::chart::{ChartSpec, ChartType};

use crate::xml::W;

/// Content type of the workbook.
pub(crate) const BOOK_CT: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
/// Relationship of a chart part to its workbook.
pub(crate) const BOOK_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/package";

const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const SHEET: &str = "Sheet1";

/// The letters of a column counted from 0.
fn letters(column: usize) -> String {
    let (mut n, mut out) = (column + 1, String::new());
    while n > 0 {
        out.insert(0, char::from(b'A' + u8::try_from((n - 1) % 26).unwrap_or(0)));
        n = (n - 1) / 26;
    }
    out
}

/// The cell of the name of series `i`.
pub(crate) fn name_ref(i: usize) -> String {
    format!("{SHEET}!${}$1", letters(i + 1))
}

/// The cells of `n` rows of a column: 0 is the categories, `i + 1` the values of series `i`.
pub(crate) fn rows_ref(column: usize, n: usize) -> String {
    let c = letters(column);
    format!("{SHEET}!${c}$2:${c}${}", n.max(1) + 1)
}

/// The number each category is, when all are numbers or nothing: what a scatter chart needs.
pub(crate) fn numbers(spec: &ChartSpec) -> Option<Vec<Option<f64>>> {
    let number = |c: &String| if c.is_empty() { Some(None) } else { c.parse::<f64>().ok().filter(|v| v.is_finite()).map(Some) };
    spec.categories.iter().map(number).collect()
}

/// The workbook with the data of `spec`, which is within the chart limits.
pub(crate) fn workbook(spec: &ChartSpec) -> Option<Vec<u8>> {
    let sheet_types = "application/vnd.openxmlformats-officedocument.spreadsheetml.";
    let head = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
    // Each series keeps its number format: cell style `i + 1`.
    let mut codes = W::default();
    let mut styles = String::new();
    for (i, s) in spec.series.iter().enumerate() {
        let id = (164 + i).to_string();
        codes.empty("numFmt", &[("numFmtId", &id), ("formatCode", s.fmt.as_deref().unwrap_or("General"))]);
        styles.push_str(&format!("<xf numFmtId=\"{id}\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/>"));
    }
    let n = spec.series.len();
    let parts = [
        (
            "[Content_Types].xml",
            format!(
                "{head}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"{sheet_types}sheet.main+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"{sheet_types}styles+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"{sheet_types}worksheet+xml\"/></Types>"
            ),
        ),
        (
            "_rels/.rels",
            format!(
                "{head}<Relationships xmlns=\"{RELS}\"><Relationship Id=\"rId1\" Type=\"{OFFICE}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>"
            ),
        ),
        (
            "xl/workbook.xml",
            format!(
                "{head}<workbook xmlns=\"{MAIN}\" xmlns:r=\"{OFFICE}\"><sheets><sheet name=\"{SHEET}\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>"
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            format!(
                "{head}<Relationships xmlns=\"{RELS}\"><Relationship Id=\"rId1\" Type=\"{OFFICE}/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"{OFFICE}/styles\" Target=\"styles.xml\"/></Relationships>"
            ),
        ),
        (
            "xl/styles.xml",
            format!(
                "{head}<styleSheet xmlns=\"{MAIN}\"><numFmts count=\"{n}\">{}</numFmts><fonts count=\"1\"><font><sz val=\"11\"/><name val=\"Calibri\"/><family val=\"2\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"{}\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>{styles}</cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>",
                codes.s,
                n + 1
            ),
        ),
        ("xl/worksheets/sheet1.xml", format!("{head}{}", sheet(spec))),
    ];
    let entries: Vec<(String, Vec<u8>)> = parts.into_iter().map(|(name, text)| (name.to_string(), text.into_bytes())).collect();
    craft_opc::zip_entries(&entries).ok()
}

fn sheet(spec: &ChartSpec) -> String {
    let text = |w: &mut W, at: String, t: &str| {
        w.open("c", &[("r", &at), ("t", "inlineStr")]);
        w.open("is", &[]);
        w.leaf("t", &[("xml:space", "preserve")], t);
        w.close("is");
        w.close("c");
    };
    let number = |w: &mut W, at: String, style: usize, v: f64| {
        w.open("c", &[("r", &at), ("s", &style.to_string())]);
        w.leaf("v", &[], &v.to_string());
        w.close("c");
    };
    let numeric = (spec.kind == ChartType::Scatter).then(|| numbers(spec)).flatten();
    let mut w = W::default();
    w.open("worksheet", &[("xmlns", MAIN)]);
    w.open("sheetData", &[]);
    w.open("row", &[("r", "1")]);
    for (i, s) in spec.series.iter().enumerate().filter(|(_, s)| !s.name.is_empty()) {
        text(&mut w, format!("{}1", letters(i + 1)), &s.name);
    }
    w.close("row");
    for i in 0..spec.points() {
        let row = i + 2;
        w.open("row", &[("r", &row.to_string())]);
        match (numeric.as_ref().and_then(|n| n.get(i).copied().flatten()), spec.categories.get(i)) {
            (Some(v), _) => number(&mut w, format!("A{row}"), 0, v),
            (None, Some(c)) if !c.is_empty() => text(&mut w, format!("A{row}"), c),
            _ => {}
        }
        for (j, s) in spec.series.iter().enumerate() {
            if let Some(v) = s.values.get(i).copied().flatten().filter(|v| v.is_finite()) {
                number(&mut w, format!("{}{row}", letters(j + 1)), j + 1, v);
            }
        }
        w.close("row");
    }
    w.close("sheetData");
    w.close("worksheet");
    w.s
}
