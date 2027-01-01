//! Charts: what the person can choose about one, its table of data, and the engine commands
//! that create it and change it.
use serde_json::{Value, json};
use wordcraft_doc::{
    Pos,
    chart::{ChartSpec, ChartType, LegendPos, MAX_TEXT},
    graphic::GraphicKind,
    para::InlineObject,
};
use wordcraft_engine::{Session, cmd::chart, cmd::chart::PartChart, cmd::objects};

/// The types in the order the person sees them.
pub const TYPES: [ChartType; 9] = [
    ChartType::Column,
    ChartType::ColumnStacked,
    ChartType::Bar,
    ChartType::BarStacked,
    ChartType::Line,
    ChartType::Area,
    ChartType::Pie,
    ChartType::Doughnut,
    ChartType::Scatter,
];

/// A series of data. `from` is its place in the chart as it was, whose colours it keeps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
    pub name: String,
    pub values: Vec<Option<f64>>,
    pub from: Option<usize>,
}

/// The places that the rows and the columns of a table had in the chart, whose look they keep.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Origins {
    pub rows: Vec<Option<usize>>,
    pub series: Vec<Option<usize>>,
}

/// What a person can choose about a chart.
#[derive(Clone, Debug, PartialEq)]
pub struct Chart {
    /// `None` is a type that is not in [`TYPES`], such as columns with a line over them.
    pub kind: Option<ChartType>,
    pub categories: Vec<String>,
    /// The place that each category had in the chart.
    pub rows: Vec<Option<usize>>,
    pub series: Vec<Series>,
    pub title: Option<String>,
    pub legend: Option<LegendPos>,
    pub labels: bool,
    /// Whether a table can hold its data.
    pub editable_data: bool,
    /// Whether its data come from another file, which new data would leave behind.
    pub linked: bool,
}

fn failed(error: impl ToString) -> String {
    error.to_string()
}
fn nothing() -> String {
    crate::t!("Select a chart").into()
}

impl Chart {
    fn of(spec: &ChartSpec) -> Self {
        Self {
            kind: Some(spec.kind),
            categories: spec.categories.clone(),
            rows: (0..spec.categories.len()).map(Some).collect(),
            series: spec
                .series
                .iter()
                .enumerate()
                .map(|(i, s)| Series {
                    name: s.name.clone(),
                    values: s.values.clone(),
                    from: Some(i),
                })
                .collect(),
            title: spec.title.clone(),
            legend: spec.legend,
            labels: spec.data_labels,
            editable_data: true,
            linked: false,
        }
    }

    /// A chart made by another program.
    fn of_part(part: PartChart) -> Self {
        Self {
            kind: part.kind,
            rows: (0..part.categories.len()).map(Some).collect(),
            categories: part.categories,
            series: (part.series.into_iter().enumerate())
                .map(|(i, (name, values))| Series {
                    name,
                    values,
                    from: Some(i),
                })
                .collect(),
            title: part.title,
            legend: part.legend,
            labels: part.data_labels,
            editable_data: part.editable_data,
            linked: part.linked,
        }
    }

    /// Where its rows and columns are in the chart.
    pub fn origins(&self) -> Origins {
        Origins {
            rows: self.rows.clone(),
            series: self.series.iter().map(|s| s.from).collect(),
        }
    }

    /// A new chart with the data of an example, in the person's language.
    pub fn example() -> Self {
        let numbered = |text: &str, n: usize| {
            crate::i18n::interpolate(text, &[("number", (n + 1).to_string())])
        };
        let values = [[4.3, 2.5, 3.5, 4.5], [2.4, 4.4, 1.8, 2.8]];
        Self {
            kind: Some(ChartType::Column),
            categories: (0..4)
                .map(|i| numbered(crate::t!("Category {number}"), i))
                .collect(),
            rows: vec![None; 4],
            series: (0..values.len())
                .map(|i| Series {
                    name: numbered(crate::t!("Series {number}"), i),
                    values: values[i].map(Some).to_vec(),
                    from: None,
                })
                .collect(),
            title: None,
            legend: Some(LegendPos::Bottom),
            labels: false,
            editable_data: true,
            linked: false,
        }
    }

    fn data(&self) -> Value {
        json!({
            "categories": self.categories,
            "categoriesFrom": self.rows,
            "series": self.series.iter().map(|s| {
                json!({"name": s.name, "values": s.values, "from": s.from})
            }).collect::<Vec<_>>(),
        })
    }

    /// The table that the person edits: the names of the series above, and each category with
    /// its values.
    pub fn table(&self, separator: char) -> Vec<Vec<String>> {
        let mut head = vec![String::new()];
        head.extend(self.series.iter().map(|s| s.name.clone()));
        let mut rows = vec![head];
        for (i, category) in self.categories.iter().enumerate() {
            let mut row = vec![category.clone()];
            row.extend(self.series.iter().map(|s| {
                let value = s.values.get(i).copied().flatten();
                value.map_or(String::new(), |v| show(v, separator))
            }));
            rows.push(row);
        }
        rows
    }

    /// Take the data of a table. `origins` are the places that its rows and columns had.
    /// Empty rows and columns are left out. The error is the cell that is not a number.
    pub fn set_table(
        &mut self,
        table: &[Vec<String>],
        origins: &Origins,
        separator: char,
    ) -> Result<(), (usize, usize)> {
        let cell = |row: usize, column: usize| {
            table
                .get(row)
                .and_then(|r| r.get(column))
                .map_or("", |text| text.trim())
        };
        let columns = table.iter().map(Vec::len).max().unwrap_or(0);
        let was = |row: usize| origins.rows.get(row - 1).copied().flatten();
        let old_row =
            |row: usize| was(row).and_then(|i| self.rows.iter().position(|r| *r == Some(i)));
        let old_series = |column: usize| {
            let from = origins.series.get(column - 1).copied().flatten()?;
            self.series.iter().find(|s| s.from == Some(from))
        };
        // The spaces around a text of the file are not shown, and stay.
        let text = |row: usize, column: usize, old: Option<&String>| -> String {
            let now = cell(row, column);
            match old.filter(|old| old.trim() == now) {
                Some(old) => old.clone(),
                None => now.chars().take(MAX_TEXT).collect(),
            }
        };
        // One that was empty in the chart already stays there.
        let kept = |row: usize| {
            old_row(row).is_some_and(|i| {
                self.categories[i].trim().is_empty()
                    && (self.series.iter()).all(|s| s.values.get(i).copied().flatten().is_none())
            })
        };
        // Rows between others stay, because an empty one leaves room in the chart.
        let last = (1..table.len())
            .rev()
            .find(|&row| kept(row) || (0..columns).any(|column| !cell(row, column).is_empty()))
            .unwrap_or(0);
        let mut series = Vec::new();
        for column in 1..columns {
            let before = old_series(column);
            let empty = before
                .is_some_and(|s| s.name.trim().is_empty() && s.values.iter().all(Option::is_none));
            if !empty && (0..table.len()).all(|row| cell(row, column).is_empty()) {
                continue;
            }
            let values = (1..=last)
                .map(|row| number(cell(row, column), separator).map_err(|()| (row, column)))
                .collect::<Result<_, _>>()?;
            series.push(Series {
                name: text(0, column, before.map(|s| &s.name)),
                values,
                from: origins.series.get(column - 1).copied().flatten(),
            });
        }
        let categories = (1..=last)
            .map(|row| text(row, 0, old_row(row).map(|i| &self.categories[i])))
            .collect();
        self.categories = categories;
        self.rows = (1..=last).map(was).collect();
        self.series = series;
        Ok(())
    }

    /// Whether there is anything to draw.
    pub fn has_data(&self) -> bool {
        self.series
            .iter()
            .any(|s| s.values.iter().any(Option::is_some))
    }
}

/// A number as a person writes it or a spreadsheet shows it, with a decimal point or comma.
/// `separator` is the decimal one of the person's region. Nothing is no value.
pub fn number(text: &str, separator: char) -> Result<Option<f64>, ()> {
    let text: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && !"%€$£'’".contains(*c))
        .map(|c| if c == '−' { '-' } else { c })
        .collect();
    if text.is_empty() {
        return Ok(None);
    }
    let marks: Vec<(usize, char)> = text
        .char_indices()
        .filter(|(_, c)| matches!(c, '.' | ','))
        .collect();
    // Only one of them groups thousands.
    if let Some(&(_, last)) = marks.last() {
        let (same, other): (Vec<_>, Vec<_>) =
            marks.iter().copied().partition(|(_, mark)| *mark == last);
        if same.len() > 1 && !other.is_empty() {
            return Err(());
        }
    }
    let decimal = marks.last().copied().filter(|(at, mark)| {
        let others = marks.iter().filter(|(_, c)| c == mark).count();
        let (before, after) = (text[..*at].trim_start_matches(['-', '+']), &text[at + 1..]);
        // "1.234" is a thousand and more where the decimals go after a comma; "0.234" is not.
        let group = *mark != separator
            && marks.len() == 1
            && after.len() == 3
            && (1..=3).contains(&before.len())
            && !before.starts_with('0');
        others == 1 && !group
    });
    let plain: String = text
        .char_indices()
        .filter_map(|(at, c)| match c {
            '.' | ',' => decimal.is_some_and(|(d, _)| d == at).then_some('.'),
            _ => Some(c),
        })
        .collect();
    // Rust would also read "inf" and "nan".
    if !plain.chars().any(|c| c.is_ascii_digit()) {
        return Err(());
    }
    let value: f64 = plain.parse().map_err(|_| ())?;
    value.is_finite().then_some(Some(value)).ok_or(())
}

/// A number as the person's region writes it.
pub fn show(value: f64, separator: char) -> String {
    let text = value.to_string();
    if separator == '.' {
        text
    } else {
        text.replace('.', &separator.to_string())
    }
}

/// The cells of a text copied from a spreadsheet, when it is more than one.
pub fn cells(text: &str) -> Option<Vec<Vec<String>>> {
    let text = text.replace("\r\n", "\n");
    let text = text.trim_end_matches('\n');
    text.contains(['\t', '\n']).then(|| {
        text.split('\n')
            .map(|line| {
                line.split('\t')
                    .map(|cell| cell.trim().to_owned())
                    .collect()
            })
            .collect()
    })
}

/// The chart that is the whole selection.
pub fn selected(s: &Session) -> Option<(Pos, &InlineObject)> {
    objects::object_selection(s).filter(|(_, o)| is_chart(o))
}

pub fn is_chart(object: &InlineObject) -> bool {
    matches!(object, InlineObject::Graphic { graphic, .. } if graphic.kind == GraphicKind::Chart)
}

/// What can be changed about the selected chart, when Leaf can change it without losses.
pub fn current(s: &Session) -> Option<Chart> {
    selected(s)?;
    match chart::selected_chart(s) {
        Some(spec) => Some(Chart::of(&spec)),
        None => chart::selected_part(s).map(Chart::of_part),
    }
}

/// Whether the selection is a chart that can be changed, without reading it.
pub fn can_edit(s: &Session) -> bool {
    selected(s).is_some() && chart::can_edit(s)
}

/// Put a new chart after the selection, and select it.
pub fn insert(s: &mut Session, new: &Chart) -> Result<(), String> {
    crate::operations::atomic(s, crate::t!("Insert Chart"), |s| {
        let (_, end) = s.sel.ordered();
        crate::selection::set_caret(s, &end, false)?;
        s.run(
            "insert.chart",
            &json!({
                "type": new.kind.unwrap_or_default().id(),
                "data": new.data(),
                "title": new.title,
                "legend": new.legend.map_or("none", LegendPos::id),
                "dataLabels": new.labels,
            }),
        )
        .map_err(failed)?;
        selected(s).map(|_| ()).ok_or_else(nothing)
    })
}

/// Apply what changed in the selected chart, in one undo step. Returns whether anything did.
pub fn change(s: &mut Session, new: &Chart) -> Result<bool, String> {
    let old = current(s).ok_or_else(nothing)?;
    let mut edits = Vec::new();
    // The data first: they may be in the file's own way, which another type would change.
    if (&new.categories, &new.rows, &new.series) != (&old.categories, &old.rows, &old.series) {
        edits.push(("chart.editData", json!({"data": new.data()})));
    }
    if let Some(kind) = new.kind.filter(|_| new.kind != old.kind) {
        edits.push(("chart.type", json!({"type": kind.id()})));
    }
    if new.title != old.title {
        edits.push(("chart.title", json!({"text": new.title})));
    }
    if new.legend != old.legend {
        let place = new.legend.map_or("none", LegendPos::id);
        edits.push(("chart.legend", json!({"pos": place})));
    }
    if new.labels != old.labels {
        edits.push(("chart.dataLabels", json!({"on": new.labels})));
    }
    if edits.is_empty() {
        return Ok(false);
    }
    crate::operations::atomic(s, crate::t!("Edit Chart"), |s| {
        for (command, options) in &edits {
            s.run(command, options).map_err(failed)?;
        }
        Ok(())
    })?;
    Ok(true)
}

pub fn delete(s: &mut Session) -> Result<(), String> {
    selected(s).ok_or_else(nothing)?;
    s.run("text.delete", &json!({})).map(|_| ()).map_err(failed)
}

/// The selected chart as `chart` would leave it, or a `new` one, drawn apart from the document.
pub fn preview(from: &Session, chart: &Chart, new: bool, scale: f32) -> Option<crate::PageImage> {
    let mut apart = Session::new(wordcraft_doc::Document::from_text(""));
    apart.doc.settings.theme_colors = from.doc.settings.theme_colors.clone();
    // The letters of a chart without its own are those of the document.
    apart.doc.styles = from.doc.styles.clone();
    match selected(from).filter(|_| !new) {
        Some((_, object)) => {
            // The parts of a chart made in Word are beside the text.
            apart.doc.passthrough = from.doc.passthrough.clone();
            // Changing its workbook, which can be large, would show nothing.
            (apart.doc.passthrough).retain(|name, _| !name.starts_with("word/embeddings/"));
            let at = apart.sel.focus.clone();
            let end = apart
                .doc
                .insert_object(&at, object.clone(), &Default::default())
                .ok()?;
            crate::selection::select_range(&mut apart, &at, &end).ok()?;
            change(&mut apart, chart).ok()?;
        }
        None => insert(&mut apart, chart).ok()?,
    }
    let (_, object) = selected(&apart)?;
    let InlineObject::Graphic { w, h, graphic, .. } = object else {
        return None;
    };
    let image = wordcraft_engine::cmd::chart::chart_image(&apart.doc, graphic, *w, *h, scale);
    Some(crate::PageImage {
        width: image.width,
        height: image.height,
        rgba: image.pixels,
        total_pages: 1,
    })
}
