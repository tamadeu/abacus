//! Ferramentas de dados do dia a dia: colar especial, texto para colunas e
//! remover duplicatas.

use std::collections::HashSet;

use ironcalc::base::cell::CellValue;
use serde::Deserialize;

use crate::engine::{CellPos, Engine, FillAxis, Range, area, to_ironcalc};
use crate::pivot_sheet::input_number;

/// O que colar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PasteWhat {
    /// Conteúdo e formatação, como o Ctrl+V.
    All,
    /// Só os valores (fórmulas viram o resultado).
    Values,
    /// Valores e formatação.
    ValuesAndFormats,
    /// Só a formatação; o conteúdo do destino não muda.
    Formats,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PasteOp {
    None,
    Add,
    Subtract,
    Multiply,
    Divide,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteSpecial {
    pub what: PasteWhat,
    pub op: PasteOp,
    #[serde(default)]
    pub skip_blanks: bool,
    #[serde(default)]
    pub transpose: bool,
}

/// Como o texto da coluna se divide.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Split {
    /// Por separadores: cada caractere de `chars` separa; `merge` trata vários seguidos como um.
    Delimited {
        chars: String,
        #[serde(default)]
        merge: bool,
    },
    /// Por posições (a partir de zero) onde começa cada coluna nova.
    Fixed { at: Vec<usize> },
}

/// O valor de uma célula como texto de entrada (número com vírgula decimal).
pub(crate) fn value_input(value: &CellValue) -> String {
    match value {
        CellValue::None => String::new(),
        CellValue::Number(n) => input_number(*n),
        CellValue::Boolean(true) => "=VERDADEIRO".into(),
        CellValue::Boolean(false) => "=FALSO".into(),
        CellValue::String(text) => {
            if text.starts_with('=') || text.starts_with('\'') {
                format!("'{text}")
            } else {
                text.clone()
            }
        }
    }
}

/// Parte um texto por separadores, respeitando aspas.
pub(crate) fn split_delimited(text: &str, chars: &str, merge: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut previous_was_separator = false;
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        if c == '"' {
            if quoted && it.peek() == Some(&'"') {
                current.push('"');
                it.next();
            } else {
                quoted = !quoted;
            }
            previous_was_separator = false;
        } else if !quoted && chars.contains(c) {
            if !(merge && previous_was_separator) {
                out.push(std::mem::take(&mut current));
            }
            previous_was_separator = true;
        } else {
            current.push(c);
            previous_was_separator = false;
        }
    }
    out.push(current);
    out
}

fn split_fixed(text: &str, at: &[usize]) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut cuts: Vec<usize> = at.iter().copied().filter(|&n| n > 0 && n < chars.len()).collect();
    cuts.sort_unstable();
    cuts.dedup();
    let mut out = Vec::new();
    let mut start = 0;
    for cut in cuts {
        out.push(chars[start..cut].iter().collect::<String>().trim().to_string());
        start = cut;
    }
    out.push(chars[start..].iter().collect::<String>().trim().to_string());
    out
}

impl Engine {
    /// Cola o que foi copiado por último no Abacus, com as opções do "Colar especial".
    /// Devolve o intervalo que mudou.
    pub fn paste_special(&mut self, sheet: u32, col: u32, row: u32, options: PasteSpecial) -> Result<Range, String> {
        let (source_sheet, (r1, c1, r2, c2), text) = match &self.copied {
            Some(copied) => (copied.sheet, copied.range, copied.text.clone()),
            None => return Err("copie algo no Abacus antes de usar Colar especial".into()),
        };
        let (rows, cols) = ((r2 - r1 + 1) as u32, (c2 - c1 + 1) as u32);
        let (out_rows, out_cols) = if options.transpose { (cols, rows) } else { (rows, cols) };
        let target = Range { col, row, cols: out_cols, rows: out_rows };
        self.ensure_unlocked(sheet, target)?;
        let depth = self.model.undo_depth();
        let result = self.paste_special_steps(sheet, target, source_sheet, (r1, c1, r2, c2), &text, options);
        self.model.group_undo_since(depth);
        self.note_state();
        result.map(|()| target)
    }

    fn paste_special_steps(
        &mut self,
        sheet: u32,
        target: Range,
        source_sheet: u32,
        (r1, c1, r2, c2): (i32, i32, i32, i32),
        text: &str,
        options: PasteSpecial,
    ) -> Result<(), String> {
        let (row0, col0) = to_ironcalc(target.col, target.row)?;
        // O que havia no destino: serve para operações, vazias ignoradas e "só formatos".
        let mut before = Vec::new();
        for r in 0..target.rows as i32 {
            for c in 0..target.cols as i32 {
                before.push(self.model.get_cell_content(sheet, row0 + r, col0 + c)?);
            }
        }
        let at = |r: i32, c: i32| (r * target.cols as i32 + c) as usize;
        let direct = options.transpose || options.what == PasteWhat::Values || options.op != PasteOp::None;
        if !direct {
            self.paste(sheet, target.col, target.row, text, None)?;
            match options.what {
                PasteWhat::Formats => {
                    for r in 0..target.rows as i32 {
                        for c in 0..target.cols as i32 {
                            self.model.set_user_input(sheet, row0 + r, col0 + c, &before[at(r, c)])?;
                        }
                    }
                }
                PasteWhat::ValuesAndFormats => {
                    for r in 0..target.rows as i32 {
                        for c in 0..target.cols as i32 {
                            if self.model.get_cell_content(sheet, row0 + r, col0 + c)?.starts_with('=') {
                                let value =
                                    self.model.get_model().get_cell_value_by_index(sheet, row0 + r, col0 + c)?;
                                self.model.set_user_input(sheet, row0 + r, col0 + c, &value_input(&value))?;
                            }
                        }
                    }
                }
                _ => {}
            }
        } else {
            for r in 0..(r2 - r1 + 1) {
                for c in 0..(c2 - c1 + 1) {
                    let (tr, tc) = if options.transpose { (c, r) } else { (r, c) };
                    if options.what == PasteWhat::Formats {
                        continue;
                    }
                    let value = self.model.get_model().get_cell_value_by_index(source_sheet, r1 + r, c1 + c)?;
                    let blank = matches!(value, CellValue::None);
                    if blank && options.skip_blanks {
                        continue;
                    }
                    let old = &before[at(tr, tc)];
                    let new = match (options.op, &value) {
                        (PasteOp::None, _) => value_input(&value),
                        (op, _) => {
                            let number = match &value {
                                CellValue::Number(x) => *x,
                                CellValue::None => 0.0,
                                _ => continue,
                            };
                            self.apply_operation(sheet, row0 + tr, col0 + tc, old, op, number)?
                        }
                    };
                    self.model.set_user_input(sheet, row0 + tr, col0 + tc, &new)?;
                }
            }
        }
        // Vazias ignoradas valem também para a colagem normal: devolve o que havia.
        if options.skip_blanks && !direct {
            for r in 0..(r2 - r1 + 1) {
                for c in 0..(c2 - c1 + 1) {
                    if matches!(
                        self.model.get_model().get_cell_value_by_index(source_sheet, r1 + r, c1 + c)?,
                        CellValue::None
                    ) && self.model.get_cell_content(source_sheet, r1 + r, c1 + c)?.is_empty()
                    {
                        self.model.set_user_input(sheet, row0 + r, col0 + c, &before[at(r, c)])?;
                    }
                }
            }
        }
        Ok(())
    }

    /// O texto de entrada do destino depois de somar, subtrair, multiplicar ou dividir por `number`.
    fn apply_operation(
        &mut self,
        sheet: u32,
        row: i32,
        col: i32,
        old: &str,
        op: PasteOp,
        number: f64,
    ) -> Result<String, String> {
        let sign = match op {
            PasteOp::Add => '+',
            PasteOp::Subtract => '-',
            PasteOp::Multiply => '*',
            PasteOp::Divide => '/',
            PasteOp::None => return Ok(old.to_string()),
        };
        if let Some(formula) = old.strip_prefix('=') {
            return Ok(format!("=({}){}{}", formula, sign, input_number(number)));
        }
        let current = match self.model.get_model().get_cell_value_by_index(sheet, row, col)? {
            CellValue::Number(x) => x,
            CellValue::None => 0.0,
            // Texto no destino fica como está.
            _ => return Ok(old.to_string()),
        };
        let result = match op {
            PasteOp::Add => current + number,
            PasteOp::Subtract => current - number,
            PasteOp::Multiply => current * number,
            _ if number == 0.0 => return Ok("=1/0".into()),
            _ => current / number,
        };
        Ok(input_number(result))
    }

    /// Divide o texto de uma coluna em várias, escrevendo à direita dela.
    /// Devolve o intervalo escrito (as colunas novas incluem a original).
    pub fn text_to_columns(&mut self, sheet: u32, range: Range, split: &Split) -> Result<Range, String> {
        if range.cols != 1 {
            return Err("selecione uma só coluna para dividir".into());
        }
        let (row0, col0) = to_ironcalc(range.col, range.row)?;
        let mut parts: Vec<Vec<String>> = Vec::new();
        for r in 0..range.rows as i32 {
            let text = self.model.get_formatted_cell_value(sheet, row0 + r, col0)?;
            parts.push(match split {
                Split::Delimited { chars, merge } => {
                    if chars.is_empty() {
                        return Err("escolha pelo menos um separador".into());
                    }
                    split_delimited(&text, chars, *merge)
                }
                Split::Fixed { at } => split_fixed(&text, at),
            });
        }
        let width = parts.iter().map(Vec::len).max().unwrap_or(1).max(1) as u32;
        let target = Range { cols: width, ..range };
        self.ensure_unlocked(sheet, target)?;
        if range.col + width > crate::engine::MAX_COLS as u32 {
            return Err("não há colunas suficientes à direita".into());
        }
        let depth = self.model.undo_depth();
        let result = (|| {
            for (r, line) in parts.iter().enumerate() {
                for c in 0..width as usize {
                    // As colunas além das partes desta linha ficam como estavam.
                    if let Some(text) = line.get(c) {
                        self.model.set_user_input(sheet, row0 + r as i32, col0 + c as i32, text)?;
                    }
                }
            }
            Ok::<(), String>(())
        })();
        self.model.group_undo_since(depth);
        self.note_state();
        result.map(|()| target)
    }

    /// Remove as linhas repetidas do intervalo, comparando as colunas escolhidas
    /// (a partir de zero, dentro do intervalo). Mantém a primeira de cada grupo e
    /// sobe o resto. Devolve (removidas, restantes).
    pub fn remove_duplicates(
        &mut self,
        sheet: u32,
        range: Range,
        columns: &[u32],
        has_header: bool,
    ) -> Result<(u32, u32), String> {
        self.ensure_unlocked(sheet, range)?;
        let columns: Vec<u32> = if columns.is_empty() { (0..range.cols).collect() } else { columns.to_vec() };
        if columns.iter().any(|&c| c >= range.cols) {
            return Err("coluna fora da seleção".into());
        }
        let (row0, col0) = to_ironcalc(range.col, range.row)?;
        let first = i32::from(has_header);
        let mut seen: HashSet<Vec<String>> = HashSet::new();
        let mut kept: Vec<Vec<String>> = Vec::new();
        let total = range.rows as i32 - first;
        if total < 1 {
            return Err("a seleção não tem linhas de dados".into());
        }
        for r in first..range.rows as i32 {
            let key: Vec<String> = columns
                .iter()
                .map(|&c| {
                    self.model
                        .get_formatted_cell_value(sheet, row0 + r, col0 + c as i32)
                        .map(|v| v.trim().to_lowercase())
                })
                .collect::<Result<_, _>>()?;
            if seen.insert(key) {
                let line = (0..range.cols as i32)
                    .map(|c| self.model.get_cell_content(sheet, row0 + r, col0 + c))
                    .collect::<Result<Vec<_>, _>>()?;
                kept.push(line);
            }
        }
        let removed = total as u32 - kept.len() as u32;
        if removed == 0 {
            return Ok((0, kept.len() as u32));
        }
        let depth = self.model.undo_depth();
        let result = (|| {
            for (n, line) in kept.iter().enumerate() {
                for (c, text) in line.iter().enumerate() {
                    self.model.set_user_input(sheet, row0 + first + n as i32, col0 + c as i32, text)?;
                }
            }
            // O que sobrou no fim do intervalo é apagado.
            let tail = Range { row: range.row + first as u32 + kept.len() as u32, rows: removed, ..range };
            self.model.range_clear_contents(&area(sheet, tail)?)?;
            Ok::<(), String>(())
        })();
        self.model.group_undo_since(depth);
        self.note_state();
        result.map(|()| (removed, kept.len() as u32))
    }
}

/// Listas que o preenchimento continua em ciclo (maiúsculas e minúsculas
/// seguem o que o usuário digitou).
const LISTS: [&[&str]; 4] = [
    &[
        "janeiro",
        "fevereiro",
        "março",
        "abril",
        "maio",
        "junho",
        "julho",
        "agosto",
        "setembro",
        "outubro",
        "novembro",
        "dezembro",
    ],
    &["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"],
    &["domingo", "segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado"],
    &["dom", "seg", "ter", "qua", "qui", "sex", "sáb"],
];

fn list_position(text: &str) -> Option<(usize, usize)> {
    let lower = text.trim().to_lowercase();
    LISTS.iter().enumerate().find_map(|(l, names)| names.iter().position(|n| *n == lower).map(|p| (l, p)))
}

fn like_case(model: &str, name: &str) -> String {
    let model = model.trim();
    let letters: Vec<char> = model.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) {
        return name.to_uppercase();
    }
    if letters.first().is_some_and(|c| c.is_uppercase()) {
        let mut chars = name.chars();
        return chars.next().map(|f| f.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default();
    }
    name.to_string()
}

impl Engine {
    /// Continua listas de meses e dias da semana ao arrastar a alça, para
    /// baixo ou para a direita. Devolve `false` quando a origem não é uma
    /// lista (aí vale o preenchimento comum).
    pub(crate) fn fill_list(&mut self, sheet: u32, range: Range, axis: FillAxis, to: u32) -> Result<bool, String> {
        let (len, lines, end) = match axis {
            FillAxis::Rows => (range.rows, range.cols, range.row + range.rows),
            FillAxis::Cols => (range.cols, range.rows, range.col + range.cols),
        };
        if to < end {
            return Ok(false);
        }
        let (row0, col0) = to_ironcalc(range.col, range.row)?;
        let at = |line: u32, step: u32| match axis {
            FillAxis::Rows => (row0 + step as i32, col0 + line as i32),
            FillAxis::Cols => (row0 + line as i32, col0 + step as i32),
        };
        let mut plans = Vec::new();
        for line in 0..lines {
            let mut seen = Vec::new();
            for step in 0..len {
                let (r, c) = at(line, step);
                seen.push(self.model.get_formatted_cell_value(sheet, r, c)?);
            }
            let Some((list, first)) = list_position(&seen[0]) else { return Ok(false) };
            let size = LISTS[list].len();
            for (n, text) in seen.iter().enumerate() {
                if list_position(text) != Some((list, (first + n) % size)) {
                    return Ok(false);
                }
            }
            plans.push((list, first, seen));
        }
        let reach = match axis {
            FillAxis::Rows => Range { rows: to + 1 - range.row, ..range },
            FillAxis::Cols => Range { cols: to + 1 - range.col, ..range },
        };
        self.ensure_unlocked(sheet, reach)?;
        let depth = self.model.undo_depth();
        for (line, (list, first, seen)) in plans.iter().enumerate() {
            for step in len..=(to
                - match axis {
                    FillAxis::Rows => range.row,
                    FillAxis::Cols => range.col,
                })
            {
                let name = LISTS[*list][(first + step as usize) % LISTS[*list].len()];
                let (r, c) = at(line as u32, step);
                self.model.set_user_input(sheet, r, c, &like_case(&seen[0], name))?;
            }
        }
        self.model.group_undo_since(depth);
        Ok(true)
    }
}

/// O que o "Ir para especial" procura.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Special {
    Formulas,
    Constants,
    Numbers,
    Text,
    Errors,
    Blanks,
}

impl Engine {
    /// Células da seleção (ou de toda a área usada, se for uma só célula) que
    /// são do tipo pedido, em ordem de leitura.
    pub fn find_special(&self, sheet: u32, range: Range, kind: Special) -> Result<Vec<CellPos>, String> {
        let whole = range.rows * range.cols == 1;
        let (first_row, first_col, last_row, last_col) = if whole {
            let (mut rows, mut cols) = (0, 0);
            for (row, col, _) in self.model.get_model().workbook.worksheet(sheet)?.sheet_data.cells() {
                rows = rows.max(row);
                cols = cols.max(col);
            }
            (1, 1, rows, cols)
        } else {
            let (row0, col0) = to_ironcalc(range.col, range.row)?;
            (row0, col0, row0 + range.rows as i32 - 1, col0 + range.cols as i32 - 1)
        };
        let mut found = Vec::new();
        for row in first_row..=last_row {
            for col in first_col..=last_col {
                let content = self.model.get_cell_content(sheet, row, col)?;
                let shown = self.model.get_formatted_cell_value(sheet, row, col)?;
                let formula = content.starts_with('=');
                let hit = match kind {
                    Special::Blanks => content.is_empty(),
                    Special::Formulas => formula,
                    Special::Constants => !content.is_empty() && !formula,
                    Special::Errors => is_error(&shown),
                    Special::Numbers | Special::Text => {
                        let value = self.model.get_model().get_cell_value_by_index(sheet, row, col)?;
                        !is_error(&shown)
                            && matches!(
                                (kind, value),
                                (Special::Numbers, CellValue::Number(_)) | (Special::Text, CellValue::String(_))
                            )
                    }
                };
                if hit {
                    found.push(CellPos { col: (col - 1) as u32, row: (row - 1) as u32 });
                }
            }
        }
        Ok(found)
    }
}

fn is_error(shown: &str) -> bool {
    shown.starts_with('#') && (shown.ends_with(['!', '?']) || shown == "#N/A")
}
