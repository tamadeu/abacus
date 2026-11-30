//! Tabelas dinâmicas na planilha: lê a origem, escreve a grade calculada e a
//! estiliza, e guarda as definições no `.xlsx` (o Excel as vê como valores).

use ironcalc::base::cell::CellValue;

use crate::charts::ChartKind;
use crate::engine::{ChartView, Engine, MAX_COLS, MAX_ROWS, Range, Snapshot, StyleProperty, area, to_ironcalc};
use crate::package;
use crate::pivot::{self, Axis, Field, Grid, Out, Pivot, Role, Source, SrcCell};
use crate::validation::parse_range_text;

/// Passa disto, a grade não é escrita.
const MAX_GRID_CELLS: usize = 1_000_000;
const HEADER_FILL: &str = "#EEF2FF";
const GRAND_FILL: &str = "#E0E7FF";
/// Parte do pacote onde ficam as definições.
const PART: &str = "docProps/abacus-pivots.xml";

/// Número como o campo de entrada o espera (vírgula decimal).
/// Registros que "detalhar" abre, no máximo.
const MAX_DETAIL_ROWS: usize = 50_000;

pub(crate) fn input_number(n: f64) -> String {
    let text = if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else if n.abs() >= 1e-6 && n.abs() < 1e15 {
        format!("{n}")
    } else {
        format!("{n:.10}").trim_end_matches('0').trim_end_matches('.').to_string()
    };
    text.replace('.', ",")
}

/// Um campo do texto separado por tabulações, com aspas quando precisa.
fn tsv_field(text: &str) -> String {
    let text = if text.starts_with('=') { format!(" {text}") } else { text.to_string() };
    if text.contains(['\t', '"', '\n', '\r']) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text }
}

/// A parte da grade que vira gráfico: do último título de coluna e da última
/// coluna de rótulos até antes dos subtotais e totais.
fn chart_area(at: Range, grid: &Grid) -> Option<Range> {
    let head = grid.page_rows + grid.header_rows.checked_sub(1)?;
    let first_col = grid.label_cols.checked_sub(1)?;
    let rows = grid.row_roles.iter().skip(head + 1).take_while(|r| matches!(**r, Role::Body | Role::Folded)).count();
    let cols =
        grid.col_roles.iter().skip(grid.label_cols).take_while(|r| matches!(**r, Role::Body | Role::Folded)).count();
    (rows > 0 && cols > 0).then_some(Range {
        col: at.col + first_col as u32,
        row: at.row + head as u32,
        cols: cols as u32 + 1,
        rows: rows as u32 + 1,
    })
}

/// Os nomes das séries: para cada coluna de dados, o título mais baixo que ela tem
/// (o do valor, se houver vários; senão o do item da coluna).
fn chart_names(grid: &Grid) -> Vec<String> {
    let first = grid.page_rows;
    let last = grid.page_rows + grid.header_rows;
    let cols =
        grid.col_roles.iter().skip(grid.label_cols).take_while(|r| matches!(**r, Role::Body | Role::Folded)).count();
    (grid.label_cols..grid.label_cols + cols)
        .map(|col| {
            (first..last)
                .rev()
                .find_map(|row| match grid.cells.get(row).and_then(|r| r.get(col)) {
                    Some(Out::Text(text)) => Some(text.clone()),
                    _ => None,
                })
                .unwrap_or_default()
        })
        .collect()
}

fn grid_text(grid: &Grid) -> String {
    grid.cells
        .iter()
        .map(|row| {
            row.iter()
                .map(|cell| match cell {
                    Out::Empty => String::new(),
                    Out::Text(text) => tsv_field(text),
                    Out::Num(n) => input_number(*n),
                })
                .collect::<Vec<_>>()
                .join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn overlaps(a: Range, b: Range) -> bool {
    a.col < b.col + b.cols && b.col < a.col + a.cols && a.row < b.row + b.rows && b.row < a.row + a.rows
}

/// Onde um grupo da tabela mostra o sinal de expandir ou recolher.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PivotMark {
    pub pivot: u32,
    pub axis: &'static str,
    pub row: u32,
    pub col: u32,
    pub key: Vec<String>,
    pub collapsed: bool,
}

impl Engine {
    fn pivot_extent(pivot: &Pivot) -> Option<Range> {
        (pivot.width > 0 && pivot.height > 0).then_some(Range {
            col: pivot.col,
            row: pivot.row,
            cols: pivot.width,
            rows: pivot.height,
        })
    }

    /// Lê os dados de origem: a primeira linha dá os nomes dos campos.
    fn read_source(&self, sheet: u32, text: &str) -> Result<Source, String> {
        let range = parse_range_text(text).ok_or("escreva as células de origem assim: A1:E100")?;
        if usize::try_from(sheet).map_or(true, |s| s >= self.sheet_names().len()) {
            return Err("a planilha de origem não existe".into());
        }
        if range.rows < 1 || range.cols < 1 {
            return Err("a origem está vazia".into());
        }
        let read = |col: u32, row: u32| -> SrcCell {
            let Ok((r, c)) = to_ironcalc(col, row) else { return SrcCell::default() };
            let num = match self.model.get_model().get_cell_value_by_index(sheet, r, c) {
                Ok(CellValue::Number(n)) => Some(n),
                _ => None,
            };
            SrcCell { text: self.model.get_formatted_cell_value(sheet, r, c).unwrap_or_default(), num }
        };
        let mut headers: Vec<String> = Vec::new();
        for col in range.col..range.col + range.cols {
            let mut name = read(col, range.row).text.trim().to_string();
            if name.is_empty() {
                name = format!("Coluna {}", crate::charts::col_letters(col));
            }
            let base = name.clone();
            let mut n = 2;
            while headers.contains(&name) {
                name = format!("{base} {n}");
                n += 1;
            }
            headers.push(name);
        }
        let rows = (range.row + 1..range.row + range.rows)
            .map(|row| (range.col..range.col + range.cols).map(|col| read(col, row)).collect::<Vec<_>>())
            .filter(|record| record.iter().any(|c| !c.text.is_empty() || c.num.is_some()))
            .collect();
        Ok(Source { headers, rows })
    }

    /// Nomes dos campos de uma origem.
    pub fn pivot_fields(&self, sheet: u32, source: &str) -> Result<Vec<String>, String> {
        Ok(self.read_source(sheet, source)?.headers)
    }

    /// Itens de um campo (já agrupado), para a lista de filtro.
    pub fn pivot_items(&self, sheet: u32, source: &str, field: Field) -> Result<Vec<String>, String> {
        let data = self.read_source(sheet, source)?;
        pivot::distinct_items(&field, &data)
    }

    /// Tabelas dinâmicas cuja grade está na planilha.
    pub fn pivots(&self, sheet: u32) -> Vec<Pivot> {
        self.pivots.iter().filter(|p| p.sheet == sheet).cloned().collect()
    }

    /// Escreve a grade da tabela e guarda a definição.
    fn render_pivot(&mut self, pivot: Pivot, is_new: bool) -> Result<Pivot, String> {
        let depth = self.model.undo_depth();
        let result = self.render_pivot_steps(pivot, is_new);
        // Limpar, escrever e estilizar viram um só passo do desfazer.
        self.model.group_undo_since(depth);
        result
    }

    fn render_pivot_steps(&mut self, mut pivot: Pivot, is_new: bool) -> Result<Pivot, String> {
        let source = self.read_source(pivot.source_sheet, &pivot.source)?;
        let grid = pivot::compute(&pivot, &source)?;
        let (height, width) = (grid.cells.len(), grid.cells.first().map_or(0, Vec::len));
        if height * width > MAX_GRID_CELLS {
            return Err("a tabela ficou grande demais; use menos campos ou filtre".into());
        }
        if usize::try_from(pivot.sheet).map_or(true, |s| s >= self.sheet_names().len()) {
            return Err("a planilha da tabela não existe".into());
        }
        let at = Range { col: pivot.col, row: pivot.row, cols: width as u32, rows: height as u32 };
        area(pivot.sheet, at).map_err(|_| "a tabela não cabe a partir dessa célula".to_string())?;
        let origin = parse_range_text(&pivot.source).ok_or("origem inválida")?;
        if pivot.sheet == pivot.source_sheet && overlaps(at, origin) {
            return Err("a tabela dinâmica não pode ficar sobre os dados de origem".into());
        }
        if self.pivots.iter().any(|p| {
            p.id != pivot.id && p.sheet == pivot.sheet && Self::pivot_extent(p).is_some_and(|e| overlaps(e, at))
        }) {
            return Err("essa área já é de outra tabela dinâmica".into());
        }
        let previous = Self::pivot_extent(&pivot).filter(|_| !is_new);
        // Não escreve por cima de dados que não são desta tabela.
        let (sheet_index, dim) = (pivot.sheet, self.model.get_model().workbook.worksheet(pivot.sheet)?.dimension());
        let first_new_row = at.row;
        for row in at.row..at.row + at.rows {
            if row + 1 > dim.max_row as u32 {
                break;
            }
            for col in at.col..at.col + at.cols {
                if previous.is_some_and(|e| overlaps(e, Range { col, row, cols: 1, rows: 1 })) {
                    continue;
                }
                let (r, c) = to_ironcalc(col, row)?;
                if !self.model.get_cell_content(sheet_index, r, c)?.is_empty() {
                    return Err(format!(
                        "a célula {}{} já tem dados; escolha uma área vazia para a tabela",
                        crate::charts::col_letters(col),
                        row + 1
                    ));
                }
            }
        }
        let _ = first_new_row;
        if let Some(old) = previous {
            self.model.range_clear_all(&area(pivot.sheet, old)?)?;
        }
        let target = area(pivot.sheet, at)?;
        // O IronCalc cola a partir da seleção e precisa dela dentro do que cola.
        self.select(pivot.sheet, target.row, target.column, target.row, target.column)?;
        self.model.paste_csv_string(
            &ironcalc::base::expressions::types::Area { width: 1, height: 1, ..target },
            &grid_text(&grid),
        )?;
        self.style_pivot(pivot.sheet, at, &grid)?;
        pivot.width = width as u32;
        pivot.height = height as u32;
        pivot.chart_area = chart_area(at, &grid);
        pivot.chart_names = chart_names(&grid);
        // Deixa a seleção na tabela.
        let (r, c) = to_ironcalc(at.col, at.row)?;
        self.select(pivot.sheet, r, c, r, c)?;
        Ok(pivot)
    }

    /// Alarga as colunas que não comportam o texto, sem nunca estreitar.
    fn fit_pivot_columns(&mut self, sheet: u32, at: Range, grid: &Grid) -> Result<(), String> {
        for c in 0..at.cols as usize {
            let chars = grid
                .cells
                .iter()
                .map(|row| match &row[c] {
                    Out::Empty => 0,
                    Out::Text(text) => text.chars().count(),
                    // Dígitos inteiros, separadores de milhar e duas casas decimais.
                    Out::Num(n) => {
                        let digits = (n.abs().trunc() as u64).to_string().len();
                        digits + digits / 3 + 3 + usize::from(*n < 0.0)
                    }
                })
                .max()
                .unwrap_or(0);
            let width = (chars as f64 * 7.5 + 22.0).clamp(90.0, 320.0);
            let column = at.col + c as u32;
            if width > 90.0 {
                self.set_col_width(sheet, column, width)?;
            }
        }
        Ok(())
    }

    fn style_pivot(&mut self, sheet: u32, at: Range, grid: &Grid) -> Result<(), String> {
        self.fit_pivot_columns(sheet, at, grid)?;
        let cols = at.cols;
        let rows_of =
            |first: usize, count: usize| Range { col: at.col, row: at.row + first as u32, cols, rows: count as u32 };
        // Nomes dos filtros em negrito.
        if grid.page_rows > 1 {
            let names = Range { col: at.col, row: at.row, cols: 1, rows: grid.page_rows as u32 - 1 };
            self.format(sheet, names, StyleProperty::Bold, "true")?;
        }
        let top = grid.page_rows;
        let header = rows_of(top, grid.header_rows);
        self.format(sheet, header, StyleProperty::Bold, "true")?;
        self.format(sheet, header, StyleProperty::Fill, HEADER_FILL)?;
        let body_rows = at.rows as usize - top - grid.header_rows;
        for (i, role) in grid.row_roles.iter().enumerate().skip(top + grid.header_rows) {
            let line = rows_of(i, 1);
            match role {
                Role::Subtotal | Role::Folded => self.format(sheet, line, StyleProperty::Bold, "true")?,
                Role::Grand => {
                    self.format(sheet, line, StyleProperty::Bold, "true")?;
                    self.format(sheet, line, StyleProperty::Fill, GRAND_FILL)?;
                }
                _ => {}
            }
        }
        if body_rows > 0 {
            for (c, role) in grid.col_roles.iter().enumerate().skip(grid.label_cols) {
                let column = Range {
                    col: at.col + c as u32,
                    row: at.row + (top + grid.header_rows) as u32,
                    cols: 1,
                    rows: body_rows as u32,
                };
                if let Some(format) = &grid.col_formats[c] {
                    self.format(sheet, column, StyleProperty::Format, format)?;
                }
                match role {
                    Role::Subtotal | Role::Folded => self.format(sheet, column, StyleProperty::Bold, "true")?,
                    Role::Grand => {
                        self.format(sheet, column, StyleProperty::Bold, "true")?;
                        self.format(sheet, column, StyleProperty::Fill, GRAND_FILL)?;
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    /// Gráfico com os dados da tabela (sem totais), que se atualiza com ela.
    pub fn add_pivot_chart(&mut self, id: u32, kind: ChartKind) -> Result<ChartView, String> {
        let pivot = self.pivots.iter().find(|p| p.id == id).ok_or("a tabela dinâmica não existe mais")?.clone();
        let range = pivot.chart_area.ok_or("a tabela não tem dados para um gráfico")?;
        let mut view = self.add_chart(pivot.sheet, kind, range)?;
        view.chart.opts.pivot = Some(id);
        view.chart.opts.names.clone_from(&pivot.chart_names);
        // A posição fica ao lado da tabela inteira, não só dos dados.
        let from_col = (pivot.col + pivot.width + 1).min(MAX_COLS as u32 - 8);
        view.chart.from_col = from_col;
        view.chart.to_col = from_col + 7;
        view.chart.from_row = pivot.row;
        view.chart.to_row = (pivot.row + 14).min(MAX_ROWS as u32 - 1);
        self.update_chart_raw(&view.chart)?;
        Ok(ChartView { data: self.data_of(&view.chart), chart: view.chart })
    }

    /// Os gráficos ligados à tabela passam a usar a grade nova.
    fn sync_pivot_charts(&mut self, pivot: &Pivot) {
        let Some(range) = pivot.chart_area else { return };
        for chart in self.charts.iter_mut().filter(|c| c.opts.pivot == Some(pivot.id)) {
            chart.range = range;
            chart.opts.names.clone_from(&pivot.chart_names);
        }
    }

    pub fn add_pivot(&mut self, pivot: Pivot) -> Result<Pivot, String> {
        let mut pivot = Pivot { id: 0, width: 0, height: 0, ..pivot };
        pivot.id = self.pivots.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        let done = self.render_pivot(pivot, true)?;
        self.pivots.push(done.clone());
        self.sync_pivot_charts(&done);
        self.note_state();
        Ok(done)
    }

    /// Troca a definição e redesenha a tabela.
    pub fn update_pivot(&mut self, pivot: Pivot) -> Result<Pivot, String> {
        let old = self.pivots.iter().find(|p| p.id == pivot.id).ok_or("a tabela dinâmica não existe mais")?.clone();
        let pivot = Pivot { width: old.width, height: old.height, ..pivot };
        let done = self.render_pivot(pivot, false)?;
        let slot = self.pivots.iter_mut().find(|p| p.id == done.id).ok_or("a tabela dinâmica não existe mais")?;
        *slot = done.clone();
        self.sync_pivot_charts(&done);
        self.note_state();
        Ok(done)
    }

    /// Os sinais de expandir e recolher das tabelas de uma planilha, já na posição da planilha.
    pub fn pivot_marks(&self, sheet: u32) -> Vec<PivotMark> {
        let mut out = Vec::new();
        for pivot in self.pivots.iter().filter(|p| p.sheet == sheet) {
            let Ok(source) = self.read_source(pivot.source_sheet, &pivot.source) else { continue };
            let Ok(grid) = pivot::compute(pivot, &source) else { continue };
            for mark in grid.marks {
                out.push(PivotMark {
                    pivot: pivot.id,
                    axis: if mark.axis == Axis::Rows { "rows" } else { "cols" },
                    row: pivot.row + mark.row as u32,
                    col: pivot.col + mark.col as u32,
                    key: mark.key,
                    collapsed: mark.collapsed,
                });
            }
        }
        out
    }

    /// Recolhe ou expande um grupo da tabela.
    pub fn pivot_toggle(&mut self, id: u32, axis: &str, key: Vec<String>, collapsed: bool) -> Result<Pivot, String> {
        let mut pivot = self.pivots.iter().find(|p| p.id == id).ok_or("a tabela dinâmica não existe mais")?.clone();
        let set = match axis {
            "rows" => &mut pivot.collapsed_rows,
            "cols" => &mut pivot.collapsed_cols,
            _ => return Err("eixo inválido".into()),
        };
        set.retain(|k| *k != key);
        if collapsed {
            set.push(key);
        }
        self.update_pivot(pivot)
    }

    /// Recolhe ou expande todos os grupos de um eixo.
    pub fn pivot_fold_all(&mut self, id: u32, axis: &str, collapse: bool) -> Result<Pivot, String> {
        let mut pivot = self.pivots.iter().find(|p| p.id == id).ok_or("a tabela dinâmica não existe mais")?.clone();
        let (which, wanted) = match axis {
            "rows" => (&mut pivot.collapsed_rows, Axis::Rows),
            "cols" => (&mut pivot.collapsed_cols, Axis::Cols),
            _ => return Err("eixo inválido".into()),
        };
        which.clear();
        if collapse {
            // Com tudo aberto, cada grupo aparece uma vez.
            let source = self.read_source(pivot.source_sheet, &pivot.source)?;
            let open = pivot::compute(&pivot, &source)?;
            let keys: Vec<Vec<String>> = open.marks.into_iter().filter(|m| m.axis == wanted).map(|m| m.key).collect();
            match wanted {
                Axis::Rows => pivot.collapsed_rows = keys,
                Axis::Cols => pivot.collapsed_cols = keys,
            }
        }
        self.update_pivot(pivot)
    }

    /// Lê a origem de novo e redesenha.
    pub fn refresh_pivot(&mut self, id: u32) -> Result<Pivot, String> {
        let pivot = self.pivots.iter().find(|p| p.id == id).ok_or("a tabela dinâmica não existe mais")?.clone();
        self.update_pivot(pivot)
    }

    /// Refaz as tabelas cujos dados de origem incluem a célula. Uma falha não
    /// atrapalha a edição: a tabela fica como estava até a próxima atualização.
    pub(crate) fn refresh_pivots_fed_by(&mut self, sheet: u32, col: u32, row: u32) {
        let cell = Range { col, row, cols: 1, rows: 1 };
        let ids: Vec<u32> = self
            .pivots
            .iter()
            .filter(|p| {
                p.source_sheet == sheet && parse_range_text(&p.source).is_some_and(|source| overlaps(source, cell))
            })
            .map(|p| p.id)
            .collect();
        for id in ids {
            let _ = self.refresh_pivot(id);
        }
    }

    /// Acompanha linhas ou colunas inseridas ou excluídas: a origem e o lugar da
    /// tabela se ajustam e ela é refeita. Uma tabela cuja origem foi toda
    /// excluída perde a definição e fica como valores.
    pub(crate) fn follow_pivots(&mut self, sheet: u32, rows: bool, index: u32, count: u32, insert: bool) {
        use crate::charts::shift_point;
        use crate::validation::range_text;
        let mut touched = Vec::new();
        let mut gone = Vec::new();
        for pivot in &mut self.pivots {
            let mut changed = false;
            if pivot.source_sheet == sheet
                && let Some(source) = parse_range_text(&pivot.source)
            {
                let (first, len) = if rows { (source.row, source.rows) } else { (source.col, source.cols) };
                let last = first + len - 1;
                if !insert && first >= index && last < index + count {
                    gone.push(pivot.id);
                    continue;
                }
                let a = shift_point(first, index, count, insert, false);
                let b = shift_point(last, index, count, insert, true).max(a);
                let moved = if rows {
                    Range { row: a, rows: b - a + 1, ..source }
                } else {
                    Range { col: a, cols: b - a + 1, ..source }
                };
                if moved != source {
                    pivot.source = range_text(moved);
                    changed = true;
                }
            }
            if pivot.sheet == sheet {
                let (start, len) = if rows { (pivot.row, pivot.height) } else { (pivot.col, pivot.width) };
                let (new_start, new_len) = if insert {
                    if index <= start {
                        (start + count, len)
                    } else if index < start + len {
                        (start, len + count)
                    } else {
                        (start, len)
                    }
                } else {
                    let removed = (start + len).min(index + count).saturating_sub(start.max(index));
                    (shift_point(start, index, count, false, false).min(start), len - removed)
                };
                if (new_start, new_len) != (start, len) {
                    if rows {
                        pivot.row = new_start;
                        pivot.height = new_len;
                    } else {
                        pivot.col = new_start;
                        pivot.width = new_len;
                    }
                    changed = true;
                }
            }
            if changed {
                touched.push(pivot.id);
            }
        }
        for id in gone {
            let _ = self.delete_pivot(id, false);
        }
        for id in touched {
            let _ = self.refresh_pivot(id);
        }
    }

    /// Abre numa planilha nova os registros de origem que formam uma célula da
    /// tabela (duplo clique num valor, como no Excel). Devolve o índice da planilha.
    pub fn pivot_detail(&mut self, id: u32, row: u32, col: u32) -> Result<u32, String> {
        let pivot = self.pivots.iter().find(|p| p.id == id).ok_or("a tabela dinâmica não existe mais")?.clone();
        let source = self.read_source(pivot.source_sheet, &pivot.source)?;
        let grid = pivot::compute(&pivot, &source)?;
        let (r, c) = (
            row.checked_sub(pivot.row).ok_or("a célula não é da tabela")? as usize,
            col.checked_sub(pivot.col).ok_or("a célula não é da tabela")? as usize,
        );
        let row_key = grid.row_keys.get(r).cloned().flatten().ok_or("não há detalhes nessa célula")?;
        let (col_key, _) = grid.col_keys.get(c).cloned().flatten().ok_or("não há detalhes nessa célula")?;
        let found = pivot::detail(&pivot, &source, &row_key, &col_key)?;
        if found.is_empty() {
            return Err("não há registros nessa célula".into());
        }
        if found.len() > MAX_DETAIL_ROWS {
            return Err(format!("são mais de {MAX_DETAIL_ROWS} registros; filtre a tabela antes"));
        }
        let mut text = source.headers.iter().map(|h| tsv_field(h)).collect::<Vec<_>>().join("\t");
        for n in found {
            text.push('\n');
            let line: Vec<String> = source.rows[n]
                .iter()
                .map(|cell| match cell.num {
                    Some(number) => input_number(number),
                    None => tsv_field(&cell.text),
                })
                .collect();
            text.push_str(&line.join("\t"));
        }
        let names = self.sheet_names();
        let name = (1..)
            .map(|n| format!("Detalhes {n}"))
            .find(|candidate| !names.iter().any(|existing| existing.eq_ignore_ascii_case(candidate)))
            .unwrap_or_default();
        let depth = self.model.undo_depth();
        let sheet = self.add_sheet()?;
        let result = (|| -> Result<(), String> {
            self.model.rename_sheet(sheet, &name)?;
            let target = area(sheet, Range { col: 0, row: 0, cols: 1, rows: 1 })?;
            self.select(sheet, target.row, target.column, target.row, target.column)?;
            self.model.paste_csv_string(&target, &text)?;
            let header = Range { col: 0, row: 0, cols: source.headers.len() as u32, rows: 1 };
            self.format(sheet, header, StyleProperty::Bold, "true")?;
            self.format(sheet, header, StyleProperty::Fill, HEADER_FILL)?;
            Ok(())
        })();
        self.model.group_undo_since(depth);
        self.note_state();
        result.map(|()| sheet)
    }

    /// Redesenha todas as tabelas (por exemplo, depois de mudar os dados).
    pub fn refresh_all_pivots(&mut self) -> Result<u32, String> {
        let ids: Vec<u32> = self.pivots.iter().map(|p| p.id).collect();
        for id in &ids {
            self.refresh_pivot(*id)?;
        }
        Ok(ids.len() as u32)
    }

    /// Apaga a definição; com `clear`, também a grade.
    pub fn delete_pivot(&mut self, id: u32, clear: bool) -> Result<(), String> {
        let at = self.pivots.iter().position(|p| p.id == id).ok_or("a tabela dinâmica não existe mais")?;
        let pivot = self.pivots.remove(at);
        for chart in self.charts.iter_mut().filter(|c| c.opts.pivot == Some(id)) {
            chart.opts.pivot = None;
        }
        if clear && let Some(extent) = Self::pivot_extent(&pivot) {
            self.model.range_clear_all(&area(pivot.sheet, extent)?)?;
        }
        self.note_state();
        Ok(())
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            pivots: self.pivots.clone(),
            charts: self.charts.clone(),
            validations: self.validations.clone(),
            notes: self.notes.clone(),
            sparks: self.sparks.clone(),
            objects: self.objects.clone(),
            scenarios: self.scenarios.clone(),
            groups: self.groups.clone(),
        }
    }

    /// No arquivo recém-aberto, o que ele trouxe é o ponto de partida do desfazer.
    pub(crate) fn note_opened_state(&mut self) {
        let snap = self.snapshot();
        if !(snap.pivots.is_empty()
            && snap.charts.is_empty()
            && snap.validations.is_empty()
            && snap.notes.is_empty()
            && snap.sparks.is_empty()
            && snap.objects.is_empty()
            && snap.scenarios.is_empty()
            && snap.groups.is_empty())
        {
            self.snaps.insert(0, snap);
        }
    }

    /// Guarda o estado deste ponto do desfazer, descartando o de passos já refeitos.
    pub(crate) fn note_state(&mut self) {
        let snap = self.snapshot();
        if self.snaps.is_empty()
            && snap.pivots.is_empty()
            && snap.charts.is_empty()
            && snap.validations.is_empty()
            && snap.notes.is_empty()
            && snap.sparks.is_empty()
            && snap.objects.is_empty()
            && snap.scenarios.is_empty()
            && snap.groups.is_empty()
        {
            return;
        }
        let depth = self.model.undo_depth();
        self.snaps.retain(|k, _| *k < depth);
        if self.snaps.is_empty() && depth > 0 {
            // Antes da primeira alteração não havia nada.
            self.snaps.insert(0, Snapshot::default());
        }
        self.snaps.insert(depth, snap);
    }

    /// Depois de desfazer ou refazer, tudo volta ao que era naquele ponto.
    pub(crate) fn restore_state(&mut self) {
        let depth = self.model.undo_depth();
        if let Some((_, snap)) = self.snaps.range(..=depth).next_back() {
            self.pivots = snap.pivots.clone();
            self.charts = snap.charts.clone();
            self.validations = snap.validations.clone();
            self.notes = snap.notes.clone();
            self.sparks = snap.sparks.clone();
            self.objects = snap.objects.clone();
            self.scenarios = snap.scenarios.clone();
            self.groups = snap.groups.clone();
        }
    }

    /// Acrescenta ao arquivo as tabelas no formato nativo do Excel.
    pub(crate) fn write_native_pivots(&self, xlsx: Vec<u8>) -> Result<Vec<u8>, String> {
        if self.pivots.is_empty() {
            return Ok(xlsx);
        }
        let names = self.sheet_names();
        let mut prepared = Vec::new();
        for pivot in &self.pivots {
            let Ok(source) = self.read_source(pivot.source_sheet, &pivot.source) else { continue };
            let Ok(grid) = pivot::compute(pivot, &source) else { continue };
            let Some(range) = parse_range_text(&pivot.source) else { continue };
            let Some(source_sheet) = names.get(pivot.source_sheet as usize).cloned() else { continue };
            // O Excel lê os nomes dos campos da primeira linha; ela precisa ter todos escritos.
            let headers_written = (range.col..range.col + range.cols).all(|col| {
                to_ironcalc(col, range.row).is_ok_and(|(r, c)| {
                    self.model.get_formatted_cell_value(pivot.source_sheet, r, c).is_ok_and(|t| !t.trim().is_empty())
                })
            });
            prepared.push((pivot, source, grid, source_sheet, headers_written));
        }
        let exports: Vec<crate::pivot_xlsx::Export> = prepared
            .iter()
            .map(|(pivot, source, grid, source_sheet, headers_written)| crate::pivot_xlsx::Export {
                pivot,
                source,
                source_sheet: source_sheet.clone(),
                page_rows: grid.page_rows,
                header_rows: grid.header_rows,
                label_cols: grid.label_cols,
                height: grid.cells.len() - grid.page_rows,
                width: grid.cells.first().map_or(0, Vec::len),
                headers_written: *headers_written,
            })
            .collect();
        crate::pivot_xlsx::write_into(xlsx, &names, &exports)
    }

    /// Tabelas de uma planilha excluída somem; as das seguintes sobem um índice.
    pub(crate) fn drop_pivots_of(&mut self, sheet: u32) {
        self.snaps.clear();
        self.pivots.retain(|p| p.sheet != sheet && p.source_sheet != sheet);
        for p in &mut self.pivots {
            if p.sheet > sheet {
                p.sheet -= 1;
            }
            if p.source_sheet > sheet {
                p.source_sheet -= 1;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Arquivo
// ---------------------------------------------------------------------------

/// Guarda as definições numa parte do pacote que o Excel ignora.
pub fn write_into(xlsx: Vec<u8>, pivots: &[Pivot]) -> Result<Vec<u8>, String> {
    if pivots.is_empty() {
        return Ok(xlsx);
    }
    let mut parts = package::read_parts(&xlsx)?;
    let json = serde_json::to_string(pivots).map_err(|e| e.to_string())?;
    // Dentro de CDATA; `]]>` não aparece num JSON de texto comum, mas se aparecer é cortado.
    let body = json.replace("]]>", "]] >");
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<abacusPivots><![CDATA[{body}]]></abacusPivots>"
    );
    parts.retain(|(name, _)| name != PART);
    parts.push((PART.to_string(), xml.into_bytes()));
    package::write_parts(parts)
}

/// As definições que o arquivo traz, com ids a partir de 1.
pub fn read_from(xlsx: &[u8]) -> Vec<Pivot> {
    let Ok(parts) = package::read_parts(xlsx) else { return Vec::new() };
    let Some((_, bytes)) = parts.iter().find(|(name, _)| name == PART) else { return Vec::new() };
    let text = String::from_utf8_lossy(bytes);
    let (Some(start), Some(end)) = (text.find("<![CDATA["), text.rfind("]]>")) else { return Vec::new() };
    let mut pivots: Vec<Pivot> = serde_json::from_str(&text[start + 9..end]).unwrap_or_default();
    for (i, p) in pivots.iter_mut().enumerate() {
        p.id = i as u32 + 1;
    }
    pivots
}
