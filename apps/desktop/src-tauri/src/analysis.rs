//! Análise de hipóteses: Atingir meta.

use ironcalc::base::cell::CellValue;
use serde::Serialize;

use crate::engine::{Engine, Range, to_ironcalc};
use crate::pivot_sheet::input_number;

/// O que o Atingir meta encontrou.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalResult {
    pub found: bool,
    /// O valor da célula variável ao final (o que resolve, se `found`).
    pub value: f64,
    /// O valor que a célula de destino passou a mostrar.
    pub reached: f64,
}

const MAX_STEPS: usize = 200;

impl Engine {
    fn number_at(&self, sheet: u32, row: i32, col: i32) -> Result<Option<f64>, String> {
        Ok(match self.model.get_model().get_cell_value_by_index(sheet, row, col)? {
            CellValue::Number(x) if x.is_finite() => Some(x),
            _ => None,
        })
    }

    /// Procura o valor de `changing` (uma célula com número digitado) que faz
    /// a fórmula de `target` valer `goal`. Se achar, deixa o valor na célula
    /// (um só passo no desfazer); senão, deixa tudo como estava.
    pub fn goal_seek(
        &mut self,
        sheet: u32,
        target: (u32, u32),
        goal: f64,
        changing: (u32, u32),
    ) -> Result<GoalResult, String> {
        self.ensure_sheet_open(sheet)?;
        self.ensure_unlocked(sheet, Range { col: changing.0, row: changing.1, cols: 1, rows: 1 })?;
        let (t_row, t_col) = to_ironcalc(target.0, target.1)?;
        let (c_row, c_col) = to_ironcalc(changing.0, changing.1)?;
        if (t_row, t_col) == (c_row, c_col) {
            return Err("a célula de destino e a variável precisam ser diferentes".into());
        }
        let original = self.model.get_cell_content(sheet, c_row, c_col)?;
        if original.starts_with('=') {
            return Err("a célula a alterar precisa conter um número, não uma fórmula".into());
        }
        let start = self.number_at(sheet, c_row, c_col)?.unwrap_or(0.0);
        if self.number_at(sheet, t_row, t_col)?.is_none() {
            return Err("a célula de destino precisa ter um resultado numérico".into());
        }
        let depth = self.model.undo_depth();

        // Diferença entre o resultado e a meta quando a variável vale `x`.
        let eval = |engine: &mut Engine, x: f64| -> Result<Option<f64>, String> {
            engine.model.set_user_input(sheet, c_row, c_col, &input_number(x))?;
            Ok(engine.number_at(sheet, t_row, t_col)?.map(|y| y - goal))
        };
        let tolerance = 1e-9 * goal.abs().max(1.0);

        let mut solution: Option<f64> = None;
        // Secante, a partir do valor atual.
        let mut x0 = start;
        let mut x1 = start + if start == 0.0 { 1.0 } else { start.abs() * 0.1 };
        if let (Some(f0), Some(mut f1)) = (eval(self, x0)?, eval(self, x1)?) {
            let mut f0 = f0;
            if f0.abs() <= tolerance {
                solution = Some(x0);
            }
            for _ in 0..MAX_STEPS {
                if solution.is_some() {
                    break;
                }
                if f1.abs() <= tolerance {
                    solution = Some(x1);
                    break;
                }
                if f1 == f0 || !f1.is_finite() {
                    break;
                }
                let x2 = x1 - f1 * (x1 - x0) / (f1 - f0);
                if !x2.is_finite() {
                    break;
                }
                let Some(f2) = eval(self, x2)? else { break };
                (x0, f0, x1, f1) = (x1, f1, x2, f2);
            }
        }
        // Se a secante não chegou, procura um intervalo com troca de sinal e divide ao meio.
        if solution.is_none() {
            let mut span = start.abs().max(1.0);
            'search: for _ in 0..40 {
                let (lo, hi) = (start - span, start + span);
                if let (Some(a), Some(b)) = (eval(self, lo)?, eval(self, hi)?)
                    && a.signum() != b.signum()
                {
                    let (mut lo, mut hi, mut flo) = (lo, hi, a);
                    for _ in 0..MAX_STEPS {
                        let mid = (lo + hi) / 2.0;
                        let Some(fm) = eval(self, mid)? else { break 'search };
                        if fm.abs() <= tolerance {
                            solution = Some(mid);
                            break 'search;
                        }
                        if fm.signum() == flo.signum() {
                            (lo, flo) = (mid, fm);
                        } else {
                            hi = mid;
                        }
                    }
                    break;
                }
                span *= 2.0;
            }
        }

        match solution {
            Some(x) => {
                eval(self, x)?;
                self.model.group_undo_since(depth);
                self.note_state();
                let reached = self.number_at(sheet, t_row, t_col)?.unwrap_or(goal);
                Ok(GoalResult { found: true, value: x, reached })
            }
            None => {
                // Volta ao que era, sem deixar passos no desfazer.
                while self.model.undo_depth() > depth {
                    self.model.undo()?;
                }
                self.restore_state();
                let reached = self.number_at(sheet, t_row, t_col)?.unwrap_or(0.0);
                Ok(GoalResult { found: false, value: start, reached })
            }
        }
    }
}

impl Engine {
    /// Tabela de dados: refaz uma fórmula para vários valores de uma ou duas
    /// células de entrada e escreve os resultados (como valores) dentro do
    /// intervalo.
    ///
    /// - Duas entradas: o canto do intervalo tem a fórmula, a primeira linha
    ///   traz os valores da célula de linha e a primeira coluna, os da célula de coluna.
    /// - Só célula de coluna: a primeira coluna traz os valores e a primeira
    ///   linha (a partir da segunda coluna), as fórmulas.
    /// - Só célula de linha: a primeira linha traz os valores e a primeira
    ///   coluna (a partir da segunda linha), as fórmulas.
    pub fn data_table(
        &mut self,
        sheet: u32,
        range: Range,
        row_input: Option<(u32, u32)>,
        col_input: Option<(u32, u32)>,
    ) -> Result<Range, String> {
        self.ensure_sheet_open(sheet)?;
        if range.rows < 2 || range.cols < 2 {
            return Err("selecione o intervalo inteiro da tabela, com pelo menos 2 linhas e 2 colunas".into());
        }
        if range.rows.saturating_mul(range.cols) > 40_000 {
            return Err("a tabela é grande demais".into());
        }
        let inner = Range { col: range.col + 1, row: range.row + 1, cols: range.cols - 1, rows: range.rows - 1 };
        self.ensure_unlocked(sheet, inner)?;
        let cell = |c: u32, r: u32| to_ironcalc(c, r);
        let at = |engine: &Engine, c: u32, r: u32| -> Result<(String, CellValue), String> {
            let (row, col) = cell(c, r)?;
            Ok((
                engine.model.get_cell_content(sheet, row, col)?,
                engine.model.get_model().get_cell_value_by_index(sheet, row, col)?,
            ))
        };
        let (row_in, col_in) = match (row_input, col_input) {
            (None, None) => return Err("informe pelo menos uma célula de entrada".into()),
            other => other,
        };
        for input in [row_in, col_in].into_iter().flatten() {
            if input.0 >= range.col
                && input.0 < range.col + range.cols
                && input.1 >= range.row
                && input.1 < range.row + range.rows
            {
                return Err("a célula de entrada não pode estar dentro da tabela".into());
            }
        }
        // As entradas antes de mexer.
        let saved: Vec<((u32, u32), String)> = [row_in, col_in]
            .into_iter()
            .flatten()
            .map(|p| at(self, p.0, p.1).map(|(content, _)| (p, content)))
            .collect::<Result<_, _>>()?;

        let depth = self.model.undo_depth();
        let mut results: Vec<(i32, i32, String)> = Vec::new();
        let mut outcome: Result<(), String> = Ok(());
        'all: for r in 1..range.rows {
            for c in 1..range.cols {
                // Quem fornece a fórmula e os valores de cada entrada.
                let (formula, row_value, col_value) = match (row_in, col_in) {
                    (Some(_), Some(_)) => {
                        ((range.col, range.row), Some((range.col + c, range.row)), Some((range.col, range.row + r)))
                    }
                    (None, Some(_)) => ((range.col + c, range.row), None, Some((range.col, range.row + r))),
                    (Some(_), None) => ((range.col, range.row + r), Some((range.col + c, range.row)), None),
                    (None, None) => unreachable!(),
                };
                let put = |engine: &mut Engine,
                           input: Option<(u32, u32)>,
                           source: Option<(u32, u32)>|
                 -> Result<(), String> {
                    if let (Some(input), Some(source)) = (input, source) {
                        let (text, _) = at(engine, source.0, source.1)?;
                        let (row, col) = cell(input.0, input.1)?;
                        engine.model.set_user_input(sheet, row, col, &text)?;
                    }
                    Ok(())
                };
                if let Err(e) = put(self, row_in, row_value).and_then(|_| put(self, col_in, col_value)) {
                    outcome = Err(e);
                    break 'all;
                }
                match at(self, formula.0, formula.1) {
                    Ok((_, value)) => {
                        let (row, col) = cell(range.col + c, range.row + r)?;
                        results.push((row, col, crate::special::value_input(&value)));
                    }
                    Err(e) => {
                        outcome = Err(e);
                        break 'all;
                    }
                }
            }
        }
        // Devolve as entradas ao que eram e só então escreve os resultados.
        for ((c, r), content) in &saved {
            let (row, col) = cell(*c, *r)?;
            self.model.set_user_input(sheet, row, col, content)?;
        }
        if let Err(e) = outcome {
            while self.model.undo_depth() > depth {
                self.model.undo()?;
            }
            self.restore_state();
            return Err(e);
        }
        for (row, col, text) in results {
            self.model.set_user_input(sheet, row, col, &text)?;
        }
        self.model.group_undo_since(depth);
        self.note_state();
        Ok(inner)
    }
}

// ---------------------------------------------------------------------------
// Rastrear precedentes e dependentes
// ---------------------------------------------------------------------------

/// Um intervalo citado por uma fórmula, com a planilha em que está.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefRange {
    pub sheet: u32,
    pub range: Range,
}

fn cell_ref(text: &str) -> Option<(u32, u32)> {
    let text = text.replace('$', "");
    let split = text.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = text.split_at(split);
    if letters.is_empty() || letters.len() > 3 || !letters.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let col = letters.to_ascii_uppercase().bytes().fold(0u32, |acc, b| acc * 26 + u32::from(b - b'A') + 1) - 1;
    let row = digits.parse::<u32>().ok()?.checked_sub(1)?;
    (col < crate::engine::MAX_COLS as u32 && row < crate::engine::MAX_ROWS as u32).then_some((col, row))
}

/// As células e intervalos que uma fórmula cita (`A1`, `B2:C5`, `Planilha2!A1`).
pub(crate) fn references(formula: &str, current: u32, names: &[String]) -> Vec<RefRange> {
    let chars: Vec<char> = formula.chars().collect();
    let mut found = Vec::new();
    let mut i = 0;
    let is_word = |c: char| c.is_alphanumeric() || c == '_' || c == '.';
    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            // Texto entre aspas (aspas duplas dentro dele vêm em dobro).
            i += 1;
            while i < chars.len() {
                if chars[i] == '"' {
                    if chars.get(i + 1) == Some(&'"') {
                        i += 2;
                        continue;
                    }
                    break;
                }
                i += 1;
            }
            i += 1;
            continue;
        }
        let mut sheet = current;
        let mut start = i;
        if c == '\'' {
            // 'Nome da planilha'!
            let mut j = i + 1;
            let mut name = String::new();
            while j < chars.len() {
                if chars[j] == '\'' {
                    if chars.get(j + 1) == Some(&'\'') {
                        name.push('\'');
                        j += 2;
                        continue;
                    }
                    break;
                }
                name.push(chars[j]);
                j += 1;
            }
            if chars.get(j + 1) == Some(&'!') {
                if let Some(index) = names.iter().position(|n| *n == name) {
                    sheet = index as u32;
                }
                start = j + 2;
                i = start;
            } else {
                i = j + 1;
                continue;
            }
        } else if c.is_alphanumeric() || c == '_' || c == '$' {
            // Palavra: pode ser `Planilha!` ou o começo de uma referência.
            let mut j = i;
            while j < chars.len() && (is_word(chars[j]) || chars[j] == '$') {
                j += 1;
            }
            if chars.get(j) == Some(&'!') {
                let word: String = chars[i..j].iter().collect();
                if let Some(index) = names.iter().position(|n| *n == word) {
                    sheet = index as u32;
                }
                start = j + 1;
                i = start;
            }
        } else {
            i += 1;
            continue;
        }
        // A referência em si, a partir de `start`.
        let before_ok = start == 0 || !is_word(chars[start - 1]) || chars[start - 1] == '!';
        let mut j = start;
        while j < chars.len() && (chars[j].is_ascii_alphanumeric() || chars[j] == '$') {
            j += 1;
        }
        let first: String = chars[start..j].iter().collect();
        let Some(a) = (before_ok && chars.get(j) != Some(&'(')).then(|| cell_ref(&first)).flatten() else {
            i = j.max(i + 1);
            continue;
        };
        let mut end = a;
        let mut k = j;
        if chars.get(j) == Some(&':') {
            let mut m = j + 1;
            while m < chars.len() && (chars[m].is_ascii_alphanumeric() || chars[m] == '$') {
                m += 1;
            }
            let second: String = chars[j + 1..m].iter().collect();
            if let Some(b) = cell_ref(&second) {
                end = b;
                k = m;
            }
        }
        let (c1, c2) = (a.0.min(end.0), a.0.max(end.0));
        let (r1, r2) = (a.1.min(end.1), a.1.max(end.1));
        found.push(RefRange { sheet, range: Range { col: c1, row: r1, cols: c2 - c1 + 1, rows: r2 - r1 + 1 } });
        i = k.max(i + 1);
    }
    found
}

impl Engine {
    /// O que a fórmula da célula usa.
    pub fn precedents(&self, sheet: u32, col: u32, row: u32) -> Result<Vec<RefRange>, String> {
        let (r, c) = to_ironcalc(col, row)?;
        let content = self.model.get_cell_content(sheet, r, c)?;
        if !content.starts_with('=') {
            return Ok(Vec::new());
        }
        let mut list = references(&content, sheet, &self.sheet_names());
        list.dedup();
        Ok(list)
    }

    /// As células cujas fórmulas usam esta.
    pub fn dependents(&self, sheet: u32, col: u32, row: u32) -> Result<Vec<RefRange>, String> {
        let names = self.sheet_names();
        let mut found = Vec::new();
        for (index, _) in names.iter().enumerate() {
            let index = index as u32;
            let cells: Vec<(i32, i32)> =
                self.model.get_model().workbook.worksheet(index)?.sheet_data.cells().map(|(r, c, _)| (r, c)).collect();
            for (r, c) in cells {
                let content = self.model.get_cell_content(index, r, c)?;
                if !content.starts_with('=') {
                    continue;
                }
                let hits = references(&content, index, &names).iter().any(|reference| {
                    reference.sheet == sheet
                        && col >= reference.range.col
                        && col < reference.range.col + reference.range.cols
                        && row >= reference.range.row
                        && row < reference.range.row + reference.range.rows
                });
                if hits {
                    found.push(RefRange {
                        sheet: index,
                        range: Range { col: (c - 1) as u32, row: (r - 1) as u32, cols: 1, rows: 1 },
                    });
                }
            }
        }
        found.sort_by_key(|r| (r.sheet, r.range.row, r.range.col));
        Ok(found)
    }
}
