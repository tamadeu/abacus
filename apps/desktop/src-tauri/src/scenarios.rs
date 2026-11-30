//! Cenários: conjuntos de valores com nome para um grupo de células, que se
//! aplicam de uma vez. O motor não os conhece; o Abacus os guarda (com
//! desfazer) e os grava no `.xlsx` como o Excel (`<scenarios>`).

use serde::{Deserialize, Serialize};

use crate::charts::{col_letters, escape, parse_cell, parse_xml};
use crate::engine::{Engine, Range, to_ironcalc};
use crate::package;

/// Células que um cenário muda, no máximo.
const MAX_CELLS: usize = 200;
/// Tags que vêm depois de `scenarios` numa planilha.
const AFTER_SCENARIOS: [&str; 21] = [
    "<autoFilter",
    "<sortState",
    "<dataConsolidate",
    "<customSheetViews",
    "<mergeCells",
    "<phoneticPr",
    "<conditionalFormatting",
    "<dataValidations",
    "<hyperlinks",
    "<printOptions",
    "<pageMargins",
    "<pageSetup",
    "<headerFooter",
    "<rowBreaks",
    "<colBreaks",
    "<customProperties",
    "<cellWatches",
    "<ignoredErrors",
    "<smartTags",
    "<drawing",
    "<legacyDrawing",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioCell {
    pub col: u32,
    pub row: u32,
    /// O que a célula tem digitado nesse cenário.
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scenario {
    #[serde(default)]
    pub sheet: u32,
    pub name: String,
    pub cells: Vec<ScenarioCell>,
    #[serde(default)]
    pub comment: String,
}

impl Engine {
    pub fn scenarios(&self, sheet: u32) -> Vec<Scenario> {
        self.scenarios.iter().filter(|s| s.sheet == sheet).cloned().collect()
    }

    /// Guarda os valores de agora das células como um cenário (troca o de mesmo nome).
    pub fn save_scenario(&mut self, sheet: u32, name: &str, cells: &[(u32, u32)], comment: &str) -> Result<(), String> {
        self.ensure_sheet_open(sheet)?;
        let name = name.trim();
        if name.is_empty() {
            return Err("dê um nome ao cenário".into());
        }
        if cells.is_empty() || cells.len() > MAX_CELLS {
            return Err(format!("escolha de 1 a {MAX_CELLS} células variáveis"));
        }
        let mut stored = Vec::new();
        for &(col, row) in cells {
            let (r, c) = to_ironcalc(col, row)?;
            stored.push(ScenarioCell { col, row, value: self.model.get_cell_content(sheet, r, c)? });
        }
        self.open_undo_step()?;
        self.scenarios.retain(|s| !(s.sheet == sheet && s.name.eq_ignore_ascii_case(name)));
        self.scenarios.push(Scenario {
            sheet,
            name: name.to_string(),
            cells: stored,
            comment: comment.trim().to_string(),
        });
        self.note_state();
        Ok(())
    }

    pub fn delete_scenario(&mut self, sheet: u32, name: &str) -> Result<(), String> {
        if !self.scenarios.iter().any(|s| s.sheet == sheet && s.name == name) {
            return Err("o cenário não existe mais".into());
        }
        self.open_undo_step()?;
        self.scenarios.retain(|s| !(s.sheet == sheet && s.name == name));
        self.note_state();
        Ok(())
    }

    /// Escreve os valores do cenário nas células (um só passo no desfazer).
    pub fn apply_scenario(&mut self, sheet: u32, name: &str) -> Result<usize, String> {
        self.ensure_sheet_open(sheet)?;
        let Some(scenario) = self.scenarios.iter().find(|s| s.sheet == sheet && s.name == name).cloned() else {
            return Err("o cenário não existe mais".into());
        };
        for cell in &scenario.cells {
            self.ensure_unlocked(sheet, Range { col: cell.col, row: cell.row, cols: 1, rows: 1 })?;
        }
        let depth = self.model.undo_depth();
        for cell in &scenario.cells {
            let (r, c) = to_ironcalc(cell.col, cell.row)?;
            self.model.set_user_input(sheet, r, c, &cell.value)?;
        }
        self.model.group_undo_since(depth);
        self.note_state();
        Ok(scenario.cells.len())
    }

    pub(crate) fn follow_scenarios(&mut self, sheet: u32, rows: bool, index: u32, count: u32, insert: bool) {
        for scenario in self.scenarios.iter_mut().filter(|s| s.sheet == sheet) {
            scenario.cells.retain_mut(|cell| {
                let at = if rows { &mut cell.row } else { &mut cell.col };
                if insert {
                    if *at >= index {
                        *at += count;
                    }
                } else if *at >= index + count {
                    *at -= count;
                } else if *at >= index {
                    return false;
                }
                true
            });
        }
        self.scenarios.retain(|s| s.sheet != sheet || !s.cells.is_empty());
    }

    pub(crate) fn drop_scenarios_of(&mut self, sheet: u32) {
        self.scenarios.retain(|s| s.sheet != sheet);
        for scenario in &mut self.scenarios {
            if scenario.sheet > sheet {
                scenario.sheet -= 1;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Gravação e leitura
// ---------------------------------------------------------------------------

pub fn write_into(xlsx: Vec<u8>, sheet_names: &[String], scenarios: &[Scenario]) -> Result<Vec<u8>, String> {
    if scenarios.is_empty() {
        return Ok(xlsx);
    }
    let mut parts = package::read_parts(&xlsx)?;
    for (index, part) in package::sheet_parts(&xlsx, sheet_names) {
        let here: Vec<&Scenario> = scenarios.iter().filter(|s| s.sheet as usize == index).collect();
        if here.is_empty() {
            continue;
        }
        let body: String = here
            .iter()
            .map(|s| {
                let cells: String = s
                    .cells
                    .iter()
                    .map(|c| format!("<inputCells r=\"{}{}\" val=\"{}\"/>", col_letters(c.col), c.row + 1, escape(&c.value)))
                    .collect();
                format!(
                    "<scenario name=\"{}\" locked=\"0\" hidden=\"0\" count=\"{}\" user=\"Abacus\" comment=\"{}\">{cells}</scenario>",
                    escape(&s.name),
                    s.cells.len(),
                    escape(&s.comment)
                )
            })
            .collect();
        let block = format!("<scenarios current=\"0\" show=\"0\">{body}</scenarios>");
        let mut xml = package::take_text(&mut parts, &part).ok_or("planilha não encontrada no arquivo")?;
        let at = AFTER_SCENARIOS
            .iter()
            .filter_map(|t| xml.find(t))
            .min()
            .or_else(|| xml.rfind("</worksheet>"))
            .ok_or("planilha inválida")?;
        xml.insert_str(at, &block);
        parts.push((part, xml.into_bytes()));
    }
    package::write_parts(parts)
}

pub fn read_from(xlsx: &[u8], sheet_names: &[String]) -> Vec<Scenario> {
    let Ok(parts) = package::read_parts(xlsx) else { return Vec::new() };
    let mut found = Vec::new();
    for (index, part) in package::sheet_parts(xlsx, sheet_names) {
        let Some(root) = parts.iter().find(|(name, _)| *name == part).and_then(|(_, bytes)| parse_xml(bytes)) else {
            continue;
        };
        let mut list = Vec::new();
        root.all("scenario", &mut list);
        for node in list {
            let cells: Vec<ScenarioCell> = node
                .children
                .iter()
                .filter(|c| c.name == "inputCells")
                .filter_map(|c| {
                    let (col, row) = parse_cell(c.attr("r")?)?;
                    Some(ScenarioCell { col, row, value: c.attr("val").unwrap_or_default().to_string() })
                })
                .collect();
            if let (Some(name), false) = (node.attr("name"), cells.is_empty()) {
                found.push(Scenario {
                    sheet: index as u32,
                    name: name.to_string(),
                    cells,
                    comment: node.attr("comment").unwrap_or_default().to_string(),
                });
            }
        }
    }
    found
}
