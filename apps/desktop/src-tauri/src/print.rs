//! Configuração de página (papel, orientação, margens, área de impressão) e a
//! exportação da planilha como PDF paginado.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::charts::{Node, parse_xml};
use crate::engine::{Align, CellKind, CellView, Engine, Range, VAlign};
use crate::package;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Orientation {
    #[default]
    Portrait,
    Landscape,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Paper {
    #[default]
    A4,
    Letter,
    Legal,
    A3,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Margins {
    #[default]
    Normal,
    Narrow,
    Wide,
}

/// Como uma planilha é impressa.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PageSetup {
    pub orientation: Orientation,
    pub paper: Paper,
    pub margins: Margins,
    /// Reduz o conteúdo para caber na largura de uma página.
    pub fit_width: bool,
    /// Imprime as linhas de grade.
    pub gridlines: bool,
    /// Só esta parte é impressa; sem ela, vai tudo o que tem dados.
    pub print_area: Option<Range>,
}

impl Paper {
    /// Largura e altura em pontos, em pé.
    fn size(self) -> (f64, f64) {
        match self {
            Paper::A4 => (595.28, 841.89),
            Paper::Letter => (612.0, 792.0),
            Paper::Legal => (612.0, 1008.0),
            Paper::A3 => (841.89, 1190.55),
        }
    }

    /// Código de `paperSize` do formato de arquivo do Excel.
    fn code(self) -> u32 {
        match self {
            Paper::Letter => 1,
            Paper::Legal => 5,
            Paper::A3 => 8,
            Paper::A4 => 9,
        }
    }
}

impl Margins {
    /// Esquerda, direita, cima e baixo, em polegadas.
    fn inches(self) -> [f64; 4] {
        match self {
            Margins::Normal => [0.7, 0.7, 0.75, 0.75],
            Margins::Narrow => [0.25, 0.25, 0.75, 0.75],
            Margins::Wide => [1.0, 1.0, 1.0, 1.0],
        }
    }
}

// ---------------------------------------------------------------------------
// Arquivo .xlsx
// ---------------------------------------------------------------------------

pub(crate) fn col_name(col: u32) -> String {
    let mut n = col + 1;
    let mut name = String::new();
    while n > 0 {
        n -= 1;
        name.insert(0, (b'A' + (n % 26) as u8) as char);
        n /= 26;
    }
    name
}

pub(crate) fn area_text(sheet_name: &str, range: Range) -> String {
    format!(
        "'{}'!${}${}:${}${}",
        sheet_name.replace('\'', "''"),
        col_name(range.col),
        range.row + 1,
        col_name(range.col + range.cols - 1),
        range.row + range.rows
    )
}

/// Acrescenta a configuração de página às planilhas de um `.xlsx` gravado pelo motor.
pub fn write_into(xlsx: Vec<u8>, sheet_names: &[String], setups: &BTreeMap<u32, PageSetup>) -> Result<Vec<u8>, String> {
    let setups: Vec<(&u32, &PageSetup)> = setups.iter().filter(|(_, setup)| **setup != PageSetup::default()).collect();
    if setups.is_empty() {
        return Ok(xlsx);
    }
    let mut parts = package::read_parts(&xlsx)?;
    for (index, part) in package::sheet_parts(&xlsx, sheet_names) {
        let Some((_, setup)) = setups.iter().find(|(sheet, _)| **sheet as usize == index) else { continue };
        let mut xml = package::take_text(&mut parts, &part).ok_or("planilha não encontrada no arquivo")?;
        if setup.fit_width {
            if xml.contains("<pageSetUpPr/>") {
                xml = xml.replace("<pageSetUpPr/>", "<pageSetUpPr fitToPage=\"1\"/>");
            } else if let Some(at) = xml.find("<sheetPr>") {
                xml.insert_str(at + "<sheetPr>".len(), "<pageSetUpPr fitToPage=\"1\"/>");
            } else if let Some(end) =
                xml.find("<worksheet").and_then(|open| xml[open..].find('>').map(|end| open + end))
            {
                xml.insert_str(end + 1, "<sheetPr><pageSetUpPr fitToPage=\"1\"/></sheetPr>");
            }
        }
        let [left, right, top, bottom] = setup.margins.inches();
        let mut block = String::new();
        if setup.gridlines {
            block.push_str("<printOptions gridLines=\"1\"/>");
        }
        let _ = write!(
            block,
            "<pageMargins left=\"{left}\" right=\"{right}\" top=\"{top}\" bottom=\"{bottom}\" header=\"0.3\" footer=\"0.3\"/>"
        );
        let orientation = if setup.orientation == Orientation::Landscape { "landscape" } else { "portrait" };
        let _ = write!(block, "<pageSetup paperSize=\"{}\" orientation=\"{orientation}\"", setup.paper.code());
        if setup.fit_width {
            block.push_str(" fitToWidth=\"1\" fitToHeight=\"0\"");
        }
        block.push_str("/>");
        // O motor pode ter gravado `<pageMargins …/>`; ela é trocada pelo bloco completo.
        if let Some(start) = xml.find("<pageMargins") {
            let end = xml[start..].find("/>").map_or(start, |end| start + end + 2);
            xml.replace_range(start..end, &block);
        } else {
            let at = ["<drawing", "<legacyDrawing", "<tableParts", "<extLst", "</worksheet>"]
                .iter()
                .filter_map(|tag| xml.find(tag))
                .min();
            if let Some(at) = at {
                xml.insert_str(at, &block);
            }
        }
        parts.push((part, xml.into_bytes()));
    }
    // A área de impressão é um nome definido da planilha.
    let names: String = setups
        .iter()
        .filter_map(|(sheet, setup)| {
            let range = setup.print_area?;
            let name = sheet_names.get(**sheet as usize)?;
            Some(format!(
                "<definedName name=\"_xlnm.Print_Area\" localSheetId=\"{sheet}\">{}</definedName>",
                area_text(name, range).replace('&', "&amp;")
            ))
        })
        .collect();
    if !names.is_empty() {
        let mut workbook = package::take_text(&mut parts, "xl/workbook.xml").ok_or("pasta de trabalho inválida")?;
        // O motor já grava as áreas que leu; a nossa é a que vale.
        while let Some(start) = workbook.find("<definedName name=\"_xlnm.Print_Area\"") {
            let Some(end) = workbook[start..].find("</definedName>") else { break };
            workbook.replace_range(start..start + end + "</definedName>".len(), "");
        }
        if workbook.contains("<definedNames/>") {
            workbook = workbook.replace("<definedNames/>", &format!("<definedNames>{names}</definedNames>"));
        } else if let Some(at) = workbook.find("</definedNames>") {
            workbook.insert_str(at, &names);
        } else if let Some(at) = workbook.find("<calcPr") {
            workbook.insert_str(at, &format!("<definedNames>{names}</definedNames>"));
        }
        parts.push(("xl/workbook.xml".to_string(), workbook.into_bytes()));
    }
    package::write_parts(parts)
}

pub(crate) fn parse_cell(text: &str) -> Option<(u32, u32)> {
    let letters: String = text.chars().filter(|c| c.is_ascii_alphabetic()).collect();
    let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
    let col = letters
        .to_ascii_uppercase()
        .bytes()
        .try_fold(0u32, |acc, b| acc.checked_mul(26)?.checked_add(u32::from(b - b'A' + 1)))?;
    Some((col.checked_sub(1)?, digits.parse::<u32>().ok()?.checked_sub(1)?))
}

/// A configuração de página de um arquivo, por planilha. Só o que o Abacus usa:
/// papel, orientação, margens, ajuste à largura, linhas de grade e área de impressão.
pub fn read_from(xlsx: &[u8], sheet_names: &[String]) -> BTreeMap<u32, PageSetup> {
    let Ok(parts) = package::read_parts(xlsx) else { return BTreeMap::new() };
    let mut setups = BTreeMap::new();
    for (index, part) in package::sheet_parts(xlsx, sheet_names) {
        let Some(root) = parts.iter().find(|(name, _)| *name == part).and_then(|(_, bytes)| parse_xml(bytes)) else {
            continue;
        };
        let mut setup = PageSetup::default();
        if let Some(node) = root.first("pageSetup") {
            setup.orientation = if node.attr("orientation") == Some("landscape") {
                Orientation::Landscape
            } else {
                Orientation::Portrait
            };
            setup.paper = match node.attr("paperSize") {
                Some("1") => Paper::Letter,
                Some("5") => Paper::Legal,
                Some("8") => Paper::A3,
                _ => Paper::A4,
            };
            setup.fit_width = node.attr("fitToWidth").is_some_and(|n| n == "1")
                && root.first("pageSetUpPr").and_then(|n| n.attr("fitToPage")).is_some_and(|v| v == "1" || v == "true");
        }
        if let Some(node) = root.first("pageMargins") {
            let side = |name: &str| node.attr(name).and_then(|n| n.parse::<f64>().ok()).unwrap_or(0.7);
            let (left, top) = (side("left"), side("top"));
            // Aproxima das três predefinições.
            setup.margins = if left < 0.5 {
                Margins::Narrow
            } else if left > 0.85 {
                Margins::Wide
            } else {
                Margins::Normal
            };
            let _ = top;
        }
        if let Some(node) = root.first("printOptions") {
            setup.gridlines = matches!(node.attr("gridLines"), Some("1" | "true"));
        }
        if setup != PageSetup::default() {
            setups.insert(index as u32, setup);
        }
    }
    // Áreas de impressão: `<definedName name="_xlnm.Print_Area" localSheetId="0">'Plan1'!$A$1:$E$10</definedName>`.
    if let Some(workbook) =
        parts.iter().find(|(name, _)| name == "xl/workbook.xml").and_then(|(_, bytes)| parse_xml(bytes))
    {
        let mut names: Vec<&Node> = Vec::new();
        workbook.all("definedName", &mut names);
        for node in names.into_iter().filter(|node| node.attr("name") == Some("_xlnm.Print_Area")) {
            let Some(sheet) = node.attr("localSheetId").and_then(|n| n.parse::<u32>().ok()) else { continue };
            let text = node.text.as_str();
            let reference = text.rsplit('!').next().unwrap_or("").replace('$', "");
            let Some((first, last)) = reference.split(',').next().and_then(|part| part.split_once(':')) else {
                continue;
            };
            if let (Some((col, row)), Some((last_col, last_row))) = (parse_cell(first), parse_cell(last))
                && last_col >= col
                && last_row >= row
            {
                setups.entry(sheet).or_default().print_area =
                    Some(Range { col, row, cols: last_col - col + 1, rows: last_row - row + 1 });
            }
        }
    }
    setups
}

// ---------------------------------------------------------------------------
// PDF
// ---------------------------------------------------------------------------

/// Larguras (em milésimos do corpo) da Helvetica para o ASCII visível; letras
/// acentuadas usam a largura da letra base e o resto, a de um dígito.
const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556,
    556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833,
    722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556,
    556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334,
    260, 334, 584,
];

fn base_letter(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'A',
        'É' | 'È' | 'Ê' | 'Ë' => 'E',
        'Í' | 'Ì' | 'Î' | 'Ï' => 'I',
        'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'O',
        'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
        'Ç' => 'C',
        c => c,
    }
}

/// Largura do texto em pontos.
fn text_width(text: &str, size: f64, bold: bool) -> f64 {
    let units: u32 = text
        .chars()
        .map(|c| {
            let c = base_letter(c);
            if (' '..='~').contains(&c) { u32::from(HELVETICA[c as usize - 32]) } else { 556 }
        })
        .sum();
    f64::from(units) * size / 1000.0 * if bold { 1.05 } else { 1.0 }
}

/// O caractere na codificação WinAnsi (Windows-1252) dos PDFs; `?` se não existe.
fn win_ansi(c: char) -> u8 {
    match c {
        '€' => 0x80,
        '‚' => 0x82,
        '„' => 0x84,
        '…' => 0x85,
        '‘' => 0x91,
        '’' => 0x92,
        '“' => 0x93,
        '”' => 0x94,
        '•' => 0x95,
        '–' => 0x96,
        '—' => 0x97,
        '™' => 0x99,
        c if (c as u32) < 256 => c as u8,
        _ => b'?',
    }
}

fn pdf_string(text: &str) -> Vec<u8> {
    let mut out = vec![b'('];
    for c in text.chars() {
        let byte = win_ansi(c);
        match byte {
            b'(' | b')' | b'\\' => out.extend([b'\\', byte]),
            b'\n' | b'\r' | b'\t' => out.push(b' '),
            _ => out.push(byte),
        }
    }
    out.push(b')');
    out
}

fn rgb(hex: &str) -> Option<(f64, f64, f64)> {
    let hex = hex.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let part = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok().map(|n| f64::from(n) / 255.0);
    Some((part(0)?, part(2)?, part(4)?))
}

fn color_op(hex: Option<&str>, fill: bool, default: (f64, f64, f64)) -> String {
    let (r, g, b) = hex.and_then(rgb).unwrap_or(default);
    format!("{r:.3} {g:.3} {b:.3} {}\n", if fill { "rg" } else { "RG" })
}

/// Quebra o texto em linhas que cabem em `width` pontos.
fn wrap_lines(text: &str, size: f64, bold: bool, width: f64) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if !line.is_empty() && text_width(&candidate, size, bold) > width {
                lines.push(std::mem::take(&mut line));
                line = word.to_string();
            } else {
                line = candidate;
            }
        }
        lines.push(line);
    }
    lines
}

/// Grupos consecutivos de índices cuja soma de `sizes` cabe em `limit`; um
/// item maior que o limite fica sozinho.
fn bands(sizes: &[f64], limit: f64) -> Vec<(usize, usize)> {
    let mut bands = Vec::new();
    let (mut start, mut used) = (0, 0.0);
    for (index, size) in sizes.iter().enumerate() {
        if index > start && used + size > limit {
            bands.push((start, index));
            start = index;
            used = 0.0;
        }
        used += size;
    }
    if start < sizes.len() {
        bands.push((start, sizes.len()));
    }
    bands
}

/// Pixels da tela em pontos do papel.
const PT: f64 = 0.75;
/// Tamanho do texto de uma célula sem estilo, em pontos (14 px na grade).
const BASE_TEXT: f64 = 10.5;

impl Engine {
    /// A configuração de página de uma planilha.
    pub fn page_setup(&self, sheet: u32) -> PageSetup {
        self.page_setups.get(&sheet).cloned().unwrap_or_default()
    }

    pub fn set_page_setup(&mut self, sheet: u32, setup: PageSetup) -> Result<(), String> {
        if setup.print_area.is_some_and(|area| area.cols == 0 || area.rows == 0) {
            return Err("a área de impressão está vazia".into());
        }
        if setup == PageSetup::default() {
            self.page_setups.remove(&sheet);
        } else {
            self.page_setups.insert(sheet, setup);
        }
        Ok(())
    }

    /// A planilha, ou a área de impressão, como um PDF paginado.
    pub fn print_pdf(&self, sheet: u32) -> Result<Vec<u8>, String> {
        let setup = self.page_setup(sheet);
        let area = match setup.print_area {
            Some(area) => area,
            None => {
                let last = self.last_cell(sheet)?;
                if last.col == 0 && last.row == 0 && self.view_of_cell(sheet, 0, 0)?.is_none() {
                    return Err("não há nada para imprimir".into());
                }
                Range { col: 0, row: 0, cols: last.col + 1, rows: last.row + 1 }
            }
        };
        if u64::from(area.cols) * u64::from(area.rows) > 500_000 {
            return Err("a área de impressão é grande demais".into());
        }
        let col_widths: Vec<f64> = (area.col..area.col + area.cols)
            .map(|col| self.model.get_column_width(sheet, col as i32 + 1).map(|w| w * PT))
            .collect::<Result<_, _>>()?;
        let row_heights: Vec<f64> = (area.row..area.row + area.rows)
            .map(|row| self.model.get_row_height(sheet, row as i32 + 1).map(|h| h * PT))
            .collect::<Result<_, _>>()?;
        let mut cells: HashMap<(usize, usize), CellView> = HashMap::new();
        for row in 0..area.rows {
            for col in 0..area.cols {
                if col_widths[col as usize] == 0.0 || row_heights[row as usize] == 0.0 {
                    continue;
                }
                if let Some(view) = self.view_of_cell(sheet, area.col + col, area.row + row)? {
                    cells.insert((row as usize, col as usize), view);
                }
            }
        }
        // Áreas mescladas: a principal ocupa todo o espaço; as demais ficam de fora.
        let mut spans: HashMap<(usize, usize), (usize, usize)> = HashMap::new();
        let mut covered: HashSet<(usize, usize)> = HashSet::new();
        for merge in self.model.get_merged_cells(sheet)? {
            let (r, c) =
                (i64::from(merge.row) - 1 - i64::from(area.row), i64::from(merge.column) - 1 - i64::from(area.col));
            let (merge_h, merge_w) = (merge.height.max(1) as usize, merge.width.max(1) as usize);
            if r < 0 || c < 0 || r >= i64::from(area.rows) || c >= i64::from(area.cols) {
                continue;
            }
            let (r, c) = (r as usize, c as usize);
            let rows = merge_h.min(area.rows as usize - r);
            let cols = merge_w.min(area.cols as usize - c);
            spans.insert((r, c), (rows, cols));
            for rr in r..r + rows {
                for cc in c..c + cols {
                    if (rr, cc) != (r, c) {
                        covered.insert((rr, cc));
                    }
                }
            }
        }

        let (paper_w, paper_h) = setup.paper.size();
        let (page_w, page_h) =
            if setup.orientation == Orientation::Landscape { (paper_h, paper_w) } else { (paper_w, paper_h) };
        let [left, right, top, bottom] = setup.margins.inches().map(|inches| inches * 72.0);
        let (content_w, content_h) = (page_w - left - right, page_h - top - bottom);
        let total_w: f64 = col_widths.iter().sum();
        let scale = if setup.fit_width && total_w > content_w { content_w / total_w } else { 1.0 };
        let col_bands = bands(&col_widths, content_w / scale);
        let row_bands = bands(&row_heights, content_h / scale);
        let pages = col_bands.len() * row_bands.len();

        let mut streams: Vec<Vec<u8>> = Vec::new();
        for &(row_start, row_end) in &row_bands {
            for &(col_start, col_end) in &col_bands {
                let mut out: Vec<u8> = Vec::new();
                let emit = |out: &mut Vec<u8>, text: &str| out.extend(text.as_bytes());
                let x_at = |col: usize| left + col_widths[col_start..col].iter().sum::<f64>() * scale;
                let y_at = |row: usize| page_h - top - row_heights[row_start..row].iter().sum::<f64>() * scale;
                let band_w = col_widths[col_start..col_end].iter().sum::<f64>() * scale;
                let band_h = row_heights[row_start..row_end].iter().sum::<f64>() * scale;
                // Fundos.
                for row in row_start..row_end {
                    for col in col_start..col_end {
                        if covered.contains(&(row, col)) {
                            continue;
                        }
                        let Some(fill) = cells.get(&(row, col)).and_then(|c| c.style.as_ref()?.fill.as_deref()) else {
                            continue;
                        };
                        let (rows, cols) = spans.get(&(row, col)).copied().unwrap_or((1, 1));
                        let w = col_widths[col..(col + cols).min(col_end)].iter().sum::<f64>() * scale;
                        let h = row_heights[row..(row + rows).min(row_end)].iter().sum::<f64>() * scale;
                        emit(&mut out, &color_op(Some(fill), true, (1.0, 1.0, 1.0)));
                        emit(&mut out, &format!("{:.2} {:.2} {w:.2} {h:.2} re f\n", x_at(col), y_at(row) - h));
                    }
                }
                // Linhas de grade.
                if setup.gridlines {
                    emit(&mut out, &color_op(Some("#bfbfbf"), false, (0.0, 0.0, 0.0)));
                    emit(&mut out, "0.5 w\n");
                    for col in col_start..=col_end {
                        let x = if col == col_end { left + band_w } else { x_at(col) };
                        emit(
                            &mut out,
                            &format!("{x:.2} {:.2} m {x:.2} {:.2} l S\n", page_h - top, page_h - top - band_h),
                        );
                    }
                    for row in row_start..=row_end {
                        let y = if row == row_end { page_h - top - band_h } else { y_at(row) };
                        emit(&mut out, &format!("{left:.2} {y:.2} m {:.2} {y:.2} l S\n", left + band_w));
                    }
                }
                // Bordas das células.
                for row in row_start..row_end {
                    for col in col_start..col_end {
                        let Some(style) = cells.get(&(row, col)).and_then(|c| c.style.as_ref()) else { continue };
                        let (rows, cols) = spans.get(&(row, col)).copied().unwrap_or((1, 1));
                        let (x0, y0) = (x_at(col), y_at(row));
                        let x1 = x0 + col_widths[col..(col + cols).min(col_end)].iter().sum::<f64>() * scale;
                        let y1 = y0 - row_heights[row..(row + rows).min(row_end)].iter().sum::<f64>() * scale;
                        let sides =
                            [(0, x0, y0, x1, y0), (1, x1, y0, x1, y1), (2, x0, y1, x1, y1), (3, x0, y0, x0, y1)];
                        for (side, ax, ay, bx, by) in sides {
                            if let Some(border) = &style.borders[side] {
                                emit(&mut out, &color_op(Some(&border.color), false, (0.0, 0.0, 0.0)));
                                emit(
                                    &mut out,
                                    &format!(
                                        "{:.2} w {ax:.2} {ay:.2} m {bx:.2} {by:.2} l S\n",
                                        f64::from(border.width) * 0.6 * scale
                                    ),
                                );
                            }
                        }
                    }
                }
                // Textos.
                for row in row_start..row_end {
                    for col in col_start..col_end {
                        if covered.contains(&(row, col)) {
                            continue;
                        }
                        let Some(cell) = cells.get(&(row, col)) else { continue };
                        if cell.display.is_empty() {
                            continue;
                        }
                        let style = cell.style.as_ref();
                        let (bold, italic) = (style.is_some_and(|s| s.bold), style.is_some_and(|s| s.italic));
                        let size = BASE_TEXT * f64::from(style.and_then(|s| s.size).unwrap_or(100)) / 100.0;
                        let (rows, cols) = spans.get(&(row, col)).copied().unwrap_or((1, 1));
                        let align = style.and_then(|s| s.align).unwrap_or(if cell.kind == CellKind::Text {
                            Align::Left
                        } else {
                            Align::Right
                        });
                        let wraps = style.is_some_and(|s| s.wrap) && cell.kind == CellKind::Text;
                        let mut cols_wide = cols;
                        // Texto à esquerda continua sobre as células vazias da direita.
                        if align == Align::Left && !wraps && cell.kind == CellKind::Text {
                            while col + cols_wide < col_end
                                && !covered.contains(&(row, col + cols_wide))
                                && cells.get(&(row, col + cols_wide)).is_none_or(|c| c.display.is_empty())
                            {
                                cols_wide += 1;
                            }
                        }
                        let w = col_widths[col..(col + cols_wide).min(col_end)].iter().sum::<f64>() * scale;
                        let cell_w = col_widths[col..(col + cols).min(col_end)].iter().sum::<f64>() * scale;
                        let h = row_heights[row..(row + rows).min(row_end)].iter().sum::<f64>() * scale;
                        let (x, y_top) = (x_at(col), y_at(row));
                        let font_size = size * scale;
                        let lines = if wraps {
                            wrap_lines(&cell.display, size, bold, (cell_w / scale - 4.0).max(1.0))
                        } else {
                            vec![cell.display.replace('\n', " ")]
                        };
                        let line_h = font_size * 1.2;
                        let block_h = line_h * lines.len() as f64;
                        let first_baseline = match style.and_then(|s| s.valign) {
                            Some(VAlign::Top) => y_top - 2.0 * scale - font_size * 0.85,
                            Some(VAlign::Center) => y_top - (h - block_h) / 2.0 - font_size * 0.85,
                            _ => y_top - h + 2.0 * scale + block_h - line_h + font_size * 0.2,
                        };
                        let font = match (bold, italic) {
                            (false, false) => "F1",
                            (true, false) => "F2",
                            (false, true) => "F3",
                            (true, true) => "F4",
                        };
                        let color = style.and_then(|s| s.color.as_deref());
                        emit(&mut out, "q\n");
                        emit(&mut out, &format!("{x:.2} {:.2} {w:.2} {h:.2} re W n\n", y_top - h));
                        emit(&mut out, &color_op(color, true, (0.0, 0.0, 0.0)));
                        emit(&mut out, &color_op(color, false, (0.0, 0.0, 0.0)));
                        for (index, line) in lines.iter().enumerate() {
                            let width = text_width(line, size, bold) * scale;
                            let pad = 2.0 * scale;
                            let tx = match align {
                                Align::Left => x + pad,
                                Align::Center => x + (cell_w - width) / 2.0,
                                Align::Right => x + cell_w - width - pad,
                            };
                            let ty = first_baseline - line_h * index as f64;
                            emit(&mut out, &format!("BT /{font} {font_size:.2} Tf {tx:.2} {ty:.2} Td "));
                            out.extend(pdf_string(line));
                            emit(&mut out, " Tj ET\n");
                            if style.is_some_and(|s| s.underline) {
                                emit(
                                    &mut out,
                                    &format!(
                                        "0.6 w {tx:.2} {:.2} m {:.2} {:.2} l S\n",
                                        ty - font_size * 0.12,
                                        tx + width,
                                        ty - font_size * 0.12
                                    ),
                                );
                            }
                            if style.is_some_and(|s| s.strike) {
                                emit(
                                    &mut out,
                                    &format!(
                                        "0.6 w {tx:.2} {:.2} m {:.2} {:.2} l S\n",
                                        ty + font_size * 0.3,
                                        tx + width,
                                        ty + font_size * 0.3
                                    ),
                                );
                            }
                        }
                        emit(&mut out, "Q\n");
                    }
                }
                // Rodapé com o número da página.
                let number = streams.len() + 1;
                let footer = format!("Página {number} de {pages}");
                emit(&mut out, "0.4 0.4 0.4 rg\n");
                emit(
                    &mut out,
                    &format!(
                        "BT /F1 8 Tf {:.2} {:.2} Td ",
                        (page_w - text_width(&footer, 8.0, false)) / 2.0,
                        (bottom / 2.0).max(12.0)
                    ),
                );
                out.extend(pdf_string(&footer));
                emit(&mut out, " Tj ET\n");
                streams.push(out);
            }
        }
        Ok(assemble_pdf(&streams, page_w, page_h))
    }
}

/// Monta o arquivo PDF: um objeto de página e um de conteúdo por página.
fn assemble_pdf(streams: &[Vec<u8>], page_w: f64, page_h: f64) -> Vec<u8> {
    let mut objects: Vec<Vec<u8>> = Vec::new();
    // 1 catálogo, 2 páginas, 3 a 6 fontes; depois, página e conteúdo de cada folha.
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    let kids: String = (0..streams.len()).map(|i| format!("{} 0 R ", 7 + 2 * i)).collect();
    objects.push(format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", streams.len()).into_bytes());
    for font in ["Helvetica", "Helvetica-Bold", "Helvetica-Oblique", "Helvetica-BoldOblique"] {
        objects.push(
            format!("<< /Type /Font /Subtype /Type1 /BaseFont /{font} /Encoding /WinAnsiEncoding >>").into_bytes(),
        );
    }
    for (index, stream) in streams.iter().enumerate() {
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_w:.2} {page_h:.2}] /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R /F4 6 0 R >> >> /Contents {} 0 R >>",
                8 + 2 * index
            )
            .into_bytes(),
        );
        let mut content = format!("<< /Length {} >>\nstream\n", stream.len()).into_bytes();
        content.extend(stream);
        content.extend(b"\nendstream");
        objects.push(content);
    }
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend(format!("{} 0 obj\n", index + 1).into_bytes());
        pdf.extend(object);
        pdf.extend(b"\nendobj\n");
    }
    let xref = pdf.len();
    pdf.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).into_bytes());
    for offset in offsets {
        pdf.extend(format!("{offset:010} 00000 n \n").into_bytes());
    }
    pdf.extend(
        format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).into_bytes(),
    );
    pdf
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Engine {
        let mut e = Engine::new().unwrap();
        e.set_cell(0, 0, 0, "Nome").unwrap();
        e.set_cell(0, 1, 0, "Valor").unwrap();
        e.set_cell(0, 0, 1, "Café").unwrap();
        e.set_cell(0, 1, 1, "42").unwrap();
        e
    }

    fn pages(pdf: &[u8]) -> usize {
        String::from_utf8_lossy(pdf).matches("/Type /Page /").count()
    }

    #[test]
    fn pdf_is_valid_and_has_text() {
        let pdf = sample().print_pdf(0).unwrap();
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        assert_eq!(pages(&pdf), 1);
        let text: String = pdf.iter().map(|&b| b as char).collect();
        assert!(text.contains("(Nome)") && text.contains("(42)") && text.contains("(P\u{e1}gina 1 de 1)"));
    }

    #[test]
    fn empty_sheet_is_refused() {
        assert!(Engine::new().unwrap().print_pdf(0).is_err());
    }

    #[test]
    fn print_area_limits_output() {
        let mut e = sample();
        e.set_page_setup(
            0,
            PageSetup { print_area: Some(Range { col: 0, row: 0, cols: 1, rows: 1 }), ..Default::default() },
        )
        .unwrap();
        let text = String::from_utf8_lossy(&e.print_pdf(0).unwrap()).into_owned();
        assert!(text.contains("(Nome)") && !text.contains("(42)"));
    }

    #[test]
    fn many_rows_make_many_pages_and_fit_width_shrinks() {
        let mut e = Engine::new().unwrap();
        for row in 0..120 {
            e.set_cell(0, 0, row, "linha").unwrap();
        }
        assert!(pages(&e.print_pdf(0).unwrap()) > 1);
        let mut e = Engine::new().unwrap();
        for col in 0..30 {
            e.set_cell(0, col, 0, "x").unwrap();
        }
        assert!(pages(&e.print_pdf(0).unwrap()) > 1);
        e.set_page_setup(0, PageSetup { fit_width: true, ..Default::default() }).unwrap();
        assert_eq!(pages(&e.print_pdf(0).unwrap()), 1);
    }

    #[test]
    fn setup_survives_xlsx_roundtrip() {
        let mut e = sample();
        let setup = PageSetup {
            orientation: Orientation::Landscape,
            paper: Paper::Letter,
            margins: Margins::Narrow,
            fit_width: true,
            gridlines: true,
            print_area: Some(Range { col: 1, row: 2, cols: 3, rows: 4 }),
        };
        e.set_page_setup(0, setup.clone()).unwrap();
        let path = std::env::temp_dir().join("abacus_print_roundtrip.xlsx");
        e.save(&path).unwrap();
        let back = Engine::open(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(back.page_setup(0), setup);
    }

    #[test]
    fn default_setup_is_not_stored() {
        let mut e = sample();
        e.set_page_setup(0, PageSetup::default()).unwrap();
        assert!(e.page_setups.is_empty());
        assert!(
            e.set_page_setup(
                0,
                PageSetup { print_area: Some(Range { col: 0, row: 0, cols: 0, rows: 1 }), ..Default::default() }
            )
            .is_err()
        );
    }
}
