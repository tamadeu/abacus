//! Minigráficos: gráficos pequenos dentro de uma célula, que mostram os
//! valores de uma linha ou coluna. O motor não os conhece; o Abacus os
//! guarda (com desfazer), desenha e grava no `.xlsx` como o Excel (x14).

use ironcalc::base::cell::CellValue;
use serde::{Deserialize, Serialize};

use crate::charts::{Node, col_letters, escape, parse_cell, parse_xml, shift_point};
use crate::engine::{Engine, Range};
use crate::package;

const X14_URI: &str = "{05C60535-1F16-4fd2-B633-F4F36F0B64E0}";
/// Valores que um minigráfico lê, no máximo.
const MAX_POINTS: u32 = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SparkKind {
    Line,
    Column,
    /// Ganho ou perda: uma barra para cima se o valor é positivo, para baixo se negativo.
    Winloss,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sparkline {
    #[serde(default)]
    pub sheet: u32,
    /// Célula onde aparece.
    pub col: u32,
    pub row: u32,
    /// Células de onde vêm os valores.
    pub data: Range,
    pub kind: SparkKind,
    /// `#rrggbb`.
    pub color: String,
}

/// O minigráfico com os valores de agora (`None` para célula vazia ou com texto).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SparkView {
    pub col: u32,
    pub row: u32,
    pub kind: SparkKind,
    pub color: String,
    pub values: Vec<Option<f64>>,
}

fn clean_color(color: &str) -> String {
    let hex = color.trim().trim_start_matches('#');
    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        format!("#{}", hex.to_lowercase())
    } else {
        "#376092".into()
    }
}

impl Engine {
    /// Os minigráficos da planilha, com os valores que mostram.
    pub fn sparklines(&self, sheet: u32) -> Vec<SparkView> {
        self.sparks
            .iter()
            .filter(|spark| spark.sheet == sheet)
            .map(|spark| {
                let mut values = Vec::new();
                for row in spark.data.row..spark.data.row + spark.data.rows {
                    for col in spark.data.col..spark.data.col + spark.data.cols {
                        let value = crate::engine::to_ironcalc(col, row).ok().and_then(|(r, c)| {
                            match self.model.get_model().get_cell_value_by_index(sheet, r, c) {
                                Ok(CellValue::Number(x)) => Some(x),
                                _ => None,
                            }
                        });
                        values.push(value);
                    }
                }
                SparkView { col: spark.col, row: spark.row, kind: spark.kind, color: spark.color.clone(), values }
            })
            .collect()
    }

    /// Cria minigráficos. `location` é uma célula (e `data` uma linha ou coluna)
    /// ou uma linha ou coluna de células, com um minigráfico para cada linha
    /// (ou coluna) de `data`. Os que já estavam nessas células são trocados.
    pub fn add_sparklines(
        &mut self,
        sheet: u32,
        data: Range,
        location: Range,
        kind: SparkKind,
        color: &str,
    ) -> Result<usize, String> {
        self.ensure_sheet_open(sheet)?;
        if data.rows.saturating_mul(data.cols) > MAX_POINTS * 100 {
            return Err("o intervalo de dados é grande demais".into());
        }
        let cells = location.rows * location.cols;
        let slices: Vec<Range> = if cells == 1 {
            if data.rows != 1 && data.cols != 1 {
                return Err("para uma célula, escolha dados de uma só linha ou coluna".into());
            }
            vec![data]
        } else if location.cols == 1 && location.rows == data.rows {
            (0..data.rows).map(|i| Range { row: data.row + i, rows: 1, ..data }).collect()
        } else if location.rows == 1 && location.cols == data.cols {
            (0..data.cols).map(|i| Range { col: data.col + i, cols: 1, ..data }).collect()
        } else {
            return Err("a quantidade de células do local precisa ser igual à de linhas (ou colunas) dos dados".into());
        };
        for slice in &slices {
            if slice.rows * slice.cols > MAX_POINTS {
                return Err("o minigráfico tem valores demais".into());
            }
        }
        let places: Vec<(u32, u32)> = (0..location.rows)
            .flat_map(|r| (0..location.cols).map(move |c| (location.col + c, location.row + r)))
            .collect();
        self.ensure_unlocked(sheet, location)?;
        self.open_undo_step()?;
        self.sparks.retain(|s| !(s.sheet == sheet && places.contains(&(s.col, s.row))));
        let color = clean_color(color);
        for (slice, (col, row)) in slices.iter().zip(places) {
            self.sparks.push(Sparkline { sheet, col, row, data: *slice, kind, color: color.clone() });
        }
        self.sparks.sort_by_key(|s| (s.sheet, s.row, s.col));
        self.note_state();
        Ok(slices.len())
    }

    /// Apaga os minigráficos das células do intervalo.
    pub fn remove_sparklines(&mut self, sheet: u32, range: Range) -> Result<usize, String> {
        let inside = |s: &Sparkline| {
            s.sheet == sheet
                && s.col >= range.col
                && s.col < range.col + range.cols
                && s.row >= range.row
                && s.row < range.row + range.rows
        };
        let count = self.sparks.iter().filter(|s| inside(s)).count();
        if count > 0 {
            self.open_undo_step()?;
            self.sparks.retain(|s| !inside(s));
            self.note_state();
        }
        Ok(count)
    }

    pub(crate) fn follow_sparks(&mut self, sheet: u32, rows: bool, index: u32, count: u32, insert: bool) {
        self.sparks.retain_mut(|spark| {
            if spark.sheet != sheet {
                return true;
            }
            let at = if rows { &mut spark.row } else { &mut spark.col };
            if insert {
                if *at >= index {
                    *at += count;
                }
            } else if *at >= index + count {
                *at -= count;
            } else if *at >= index {
                return false;
            }
            let (first, len) = if rows {
                (&mut spark.data.row, &mut spark.data.rows)
            } else {
                (&mut spark.data.col, &mut spark.data.cols)
            };
            let last = *first + *len - 1;
            if !insert && *first >= index && last < index + count {
                return false;
            }
            let a = shift_point(*first, index, count, insert, false);
            let b = shift_point(last, index, count, insert, true).max(a);
            *first = a;
            *len = b - a + 1;
            true
        });
    }

    pub(crate) fn drop_sparks_of(&mut self, sheet: u32) {
        self.sparks.retain(|s| s.sheet != sheet);
        for spark in &mut self.sparks {
            if spark.sheet > sheet {
                spark.sheet -= 1;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Gravação
// ---------------------------------------------------------------------------

fn reference(sheet_name: &str, range: Range) -> String {
    let name = sheet_name.replace('\'', "''");
    let first = format!("{}{}", col_letters(range.col), range.row + 1);
    let last = format!("{}{}", col_letters(range.col + range.cols - 1), range.row + range.rows);
    let cells = if first == last { first } else { format!("{first}:{last}") };
    format!("'{name}'!{cells}")
}

fn kind_name(kind: SparkKind) -> &'static str {
    match kind {
        SparkKind::Line => "line",
        SparkKind::Column => "column",
        SparkKind::Winloss => "stacked",
    }
}

fn group_xml(kind: SparkKind, color: &str, items: &[(&Sparkline, &str)]) -> String {
    let rgb = format!("FF{}", color.trim_start_matches('#').to_uppercase());
    let type_attr = if kind == SparkKind::Line { String::new() } else { format!(" type=\"{}\"", kind_name(kind)) };
    let sparks: String = items
        .iter()
        .map(|(spark, sheet_name)| {
            format!(
                "<x14:sparkline><xm:f>{}</xm:f><xm:sqref>{}{}</xm:sqref></x14:sparkline>",
                escape(&reference(sheet_name, spark.data)),
                col_letters(spark.col),
                spark.row + 1
            )
        })
        .collect();
    format!(
        "<x14:sparklineGroup{type_attr} displayEmptyCellsAs=\"gap\"><x14:colorSeries rgb=\"{rgb}\"/><x14:colorNegative rgb=\"FFD00000\"/><x14:colorAxis rgb=\"FF000000\"/><x14:colorMarkers rgb=\"FFD00000\"/><x14:colorFirst rgb=\"FFD00000\"/><x14:colorLast rgb=\"FFD00000\"/><x14:colorHigh rgb=\"FFD00000\"/><x14:colorLow rgb=\"FFD00000\"/><x14:sparklines>{sparks}</x14:sparklines></x14:sparklineGroup>"
    )
}

pub fn write_into(xlsx: Vec<u8>, sheet_names: &[String], sparks: &[Sparkline]) -> Result<Vec<u8>, String> {
    if sparks.is_empty() {
        return Ok(xlsx);
    }
    let mut parts = package::read_parts(&xlsx)?;
    for (index, part) in package::sheet_parts(&xlsx, sheet_names) {
        let here: Vec<&Sparkline> = sparks.iter().filter(|s| s.sheet as usize == index).collect();
        if here.is_empty() {
            continue;
        }
        let name = sheet_names[index].as_str();
        let mut groups = String::new();
        let mut done: Vec<(SparkKind, &str)> = Vec::new();
        for spark in &here {
            let id = (spark.kind, spark.color.as_str());
            if done.contains(&id) {
                continue;
            }
            done.push(id);
            let items: Vec<(&Sparkline, &str)> =
                here.iter().filter(|s| (s.kind, s.color.as_str()) == id).map(|s| (*s, name)).collect();
            groups.push_str(&group_xml(spark.kind, &spark.color, &items));
        }
        let ext = format!(
            "<ext uri=\"{X14_URI}\" xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\"><x14:sparklineGroups xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\">{groups}</x14:sparklineGroups></ext>"
        );
        let mut xml = package::take_text(&mut parts, &part).ok_or("planilha não encontrada no arquivo")?;
        if let Some(at) = xml.rfind("</extLst>") {
            xml.insert_str(at, &ext);
        } else {
            let at = xml.rfind("</worksheet>").ok_or("planilha inválida")?;
            xml.insert_str(at, &format!("<extLst>{ext}</extLst>"));
        }
        parts.push((part, xml.into_bytes()));
    }
    package::write_parts(parts)
}

// ---------------------------------------------------------------------------
// Leitura
// ---------------------------------------------------------------------------

fn read_range(text: &str) -> Option<(String, Range)> {
    let (sheet, cells) = text.rsplit_once('!')?;
    let sheet = sheet.trim_matches('\'').replace("''", "'");
    let (a, b) = cells.split_once(':').unwrap_or((cells, cells));
    let (c1, r1) = parse_cell(a)?;
    let (c2, r2) = parse_cell(b)?;
    Some((sheet, Range { col: c1.min(c2), row: r1.min(r2), cols: c1.abs_diff(c2) + 1, rows: r1.abs_diff(r2) + 1 }))
}

pub fn read_from(xlsx: &[u8], sheet_names: &[String]) -> Vec<Sparkline> {
    let Ok(parts) = package::read_parts(xlsx) else { return Vec::new() };
    let mut found = Vec::new();
    for (index, part) in package::sheet_parts(xlsx, sheet_names) {
        let Some(root) = parts.iter().find(|(name, _)| *name == part).and_then(|(_, bytes)| parse_xml(bytes)) else {
            continue;
        };
        let mut groups = Vec::new();
        root.all("sparklineGroup", &mut groups);
        for group in groups {
            let kind = match group.attr("type") {
                Some("column") => SparkKind::Column,
                Some("stacked") => SparkKind::Winloss,
                _ => SparkKind::Line,
            };
            let color = group
                .child("colorSeries")
                .and_then(|c: &Node| c.attr("rgb"))
                .map(|rgb| clean_color(rgb.get(2..).unwrap_or("")))
                .unwrap_or_else(|| clean_color(""));
            let mut items = Vec::new();
            group.all("sparkline", &mut items);
            for item in items {
                let source = item.child("f").map(|f| f.text.trim().to_string()).unwrap_or_default();
                let place = item.child("sqref").map(|f| f.text.trim().to_string()).unwrap_or_default();
                let (Some((source_sheet, data)), Some((col, row))) = (read_range(&source), parse_cell(&place)) else {
                    continue;
                };
                // Só os que leem a própria planilha.
                if sheet_names.get(index).map(String::as_str) != Some(source_sheet.as_str()) {
                    continue;
                }
                found.push(Sparkline { sheet: index as u32, col, row, data, kind, color: color.clone() });
            }
        }
    }
    found
}
