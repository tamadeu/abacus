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
