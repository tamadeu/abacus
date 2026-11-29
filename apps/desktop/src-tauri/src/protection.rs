//! Proteção de planilha. O IronCalc não a conhece: o Abacus guarda quais
//! planilhas estão protegidas e quais células foram desbloqueadas, recusa
//! edições no que está bloqueado e grava a proteção no `.xlsx`.
//!
//! Não há senha: a do Excel é só um embaralhamento que qualquer um desfaz, e
//! fingir segurança seria pior do que não ter. Um arquivo que traga senha abre
//! protegido e pode ser desprotegido sem ela.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::charts::parse_xml;
use crate::engine::{Engine, Range};
use crate::package;
use crate::print::{col_name, parse_cell};

/// Prefixo das recusas, para a interface mostrar um aviso.
pub const PREFIX: &str = "Planilha protegida: ";

/// A proteção de todas as planilhas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Protections {
    pub protected: BTreeSet<u32>,
    /// Células desbloqueadas de cada planilha (valem quando ela está protegida).
    pub unlocked: BTreeMap<u32, Vec<Range>>,
}

/// O que a interface precisa saber de uma planilha.
#[derive(Debug, Serialize)]
pub struct ProtectionView {
    pub protected: bool,
    pub unlocked: Vec<Range>,
}

fn overlaps(a: Range, b: Range) -> bool {
    a.col < b.col + b.cols && b.col < a.col + a.cols && a.row < b.row + b.rows && b.row < a.row + a.rows
}

/// `outer` sem a parte coberta por `cut`: até quatro retângulos.
fn subtract(outer: Range, cut: Range) -> Vec<Range> {
    if !overlaps(outer, cut) {
        return vec![outer];
    }
    let (right, bottom) = (outer.col + outer.cols, outer.row + outer.rows);
    let (cut_right, cut_bottom) = (cut.col + cut.cols, cut.row + cut.rows);
    let mut parts = Vec::new();
    if cut.row > outer.row {
        parts.push(Range { col: outer.col, row: outer.row, cols: outer.cols, rows: cut.row - outer.row });
    }
    if cut_bottom < bottom {
        parts.push(Range { col: outer.col, row: cut_bottom, cols: outer.cols, rows: bottom - cut_bottom });
    }
    let (top, end) = (cut.row.max(outer.row), cut_bottom.min(bottom));
    if cut.col > outer.col {
        parts.push(Range { col: outer.col, row: top, cols: cut.col - outer.col, rows: end - top });
    }
    if cut_right < right {
        parts.push(Range { col: cut_right, row: top, cols: right - cut_right, rows: end - top });
    }
    parts
}

impl Protections {
    /// A área toda está desbloqueada (por uma só regra ou por várias lado a lado).
    fn all_unlocked(&self, sheet: u32, area: Range) -> bool {
        let Some(ranges) = self.unlocked.get(&sheet) else { return false };
        let mut left = vec![area];
        for &free in ranges {
            left = left.into_iter().flat_map(|part| subtract(part, free)).collect();
            if left.is_empty() {
                return true;
            }
        }
        left.is_empty()
    }
}

impl Engine {
    pub fn protection(&self, sheet: u32) -> ProtectionView {
        ProtectionView {
            protected: self.protections.protected.contains(&sheet),
            unlocked: self.protections.unlocked.get(&sheet).cloned().unwrap_or_default(),
        }
    }

    pub fn set_sheet_protected(&mut self, sheet: u32, protected: bool) {
        if protected {
            self.protections.protected.insert(sheet);
        } else {
            self.protections.protected.remove(&sheet);
        }
    }

    /// Bloqueia ou desbloqueia as células do intervalo.
    pub fn set_range_unlocked(&mut self, sheet: u32, range: Range, unlocked: bool) -> Result<(), String> {
        if range.cols == 0 || range.rows == 0 {
            return Err("o intervalo está vazio".into());
        }
        // Mexer nas células de uma planilha protegida é o que a proteção impede.
        self.ensure_sheet_open(sheet)?;
        let ranges = self.protections.unlocked.entry(sheet).or_default();
        *ranges = ranges.iter().flat_map(|&existing| subtract(existing, range)).collect();
        if unlocked {
            ranges.push(range);
        }
        if ranges.is_empty() {
            self.protections.unlocked.remove(&sheet);
        }
        Ok(())
    }

    /// Recusa a edição se a planilha está protegida e `area` não está toda desbloqueada.
    pub(crate) fn ensure_unlocked(&self, sheet: u32, area: Range) -> Result<(), String> {
        if self.protections.protected.contains(&sheet) && !self.protections.all_unlocked(sheet, area) {
            return Err(format!("{PREFIX}as células estão bloqueadas. Desproteja a planilha para editar."));
        }
        Ok(())
    }

    /// Recusa a operação se a planilha está protegida, mesmo nas células desbloqueadas
    /// (estrutura, tamanhos, classificação…).
    pub(crate) fn ensure_sheet_open(&self, sheet: u32) -> Result<(), String> {
        if self.protections.protected.contains(&sheet) {
            return Err(format!("{PREFIX}desproteja a planilha para fazer isto."));
        }
        Ok(())
    }

    /// A planilha excluída perde a proteção; as seguintes sobem um índice.
    pub(crate) fn drop_protection_of(&mut self, sheet: u32) {
        let shift = |index: u32| if index > sheet { index - 1 } else { index };
        self.protections.protected =
            self.protections.protected.iter().filter(|&&i| i != sheet).map(|&i| shift(i)).collect();
        self.protections.unlocked = std::mem::take(&mut self.protections.unlocked)
            .into_iter()
            .filter(|(i, _)| *i != sheet)
            .map(|(i, r)| (shift(i), r))
            .collect();
    }
}

// ---------------------------------------------------------------------------
// Arquivo .xlsx
// ---------------------------------------------------------------------------

const EXT_URI: &str = "{6A1B0E5C-9C0B-4B8E-9E5D-ABAC05000001}";

fn area_ref(range: Range) -> String {
    let last = format!("{}{}", col_name(range.col + range.cols - 1), range.row + range.rows);
    format!("{}{}:{last}", col_name(range.col), range.row + 1)
}

/// Grava a proteção nas planilhas de um `.xlsx`. As células desbloqueadas vão
/// numa extensão própria, que o Excel ignora.
pub fn write_into(xlsx: Vec<u8>, sheet_names: &[String], protections: &Protections) -> Result<Vec<u8>, String> {
    if protections.protected.is_empty() && protections.unlocked.is_empty() {
        return Ok(xlsx);
    }
    let mut parts = package::read_parts(&xlsx)?;
    for (index, part) in package::sheet_parts(&xlsx, sheet_names) {
        let index = index as u32;
        let protected = protections.protected.contains(&index);
        let unlocked = protections.unlocked.get(&index).filter(|r| !r.is_empty());
        if !protected && unlocked.is_none() {
            continue;
        }
        let mut xml = package::take_text(&mut parts, &part).ok_or("planilha não encontrada no arquivo")?;
        if protected && let Some(at) = xml.find("</sheetData>").map(|at| at + "</sheetData>".len()) {
            xml.insert_str(at, "<sheetProtection sheet=\"1\" objects=\"1\" scenarios=\"1\"/>");
        }
        if let Some(ranges) = unlocked {
            let refs: Vec<String> = ranges.iter().map(|&r| area_ref(r)).collect();
            let ext = format!(
                "<ext uri=\"{EXT_URI}\" xmlns:abacus=\"urn:abacus\"><abacus:unlocked ref=\"{}\"/></ext>",
                refs.join(" ")
            );
            if let Some(at) = xml.find("</extLst>") {
                xml.insert_str(at, &ext);
            } else if let Some(at) = xml.rfind("</worksheet>") {
                xml.insert_str(at, &format!("<extLst>{ext}</extLst>"));
            }
        }
        parts.push((part, xml.into_bytes()));
    }
    package::write_parts(parts)
}

pub fn read_from(xlsx: &[u8], sheet_names: &[String]) -> Protections {
    let mut result = Protections::default();
    let Ok(parts) = package::read_parts(xlsx) else { return result };
    for (index, part) in package::sheet_parts(xlsx, sheet_names) {
        let Some(root) = parts.iter().find(|(name, _)| *name == part).and_then(|(_, bytes)| parse_xml(bytes)) else {
            continue;
        };
        let index = index as u32;
        if root.first("sheetProtection").is_some_and(|node| matches!(node.attr("sheet"), Some("1" | "true"))) {
            result.protected.insert(index);
        }
        let mut found = Vec::new();
        root.all("unlocked", &mut found);
        let ranges: Vec<Range> = found
            .into_iter()
            .filter_map(|node| node.attr("ref"))
            .flat_map(|text| text.split_whitespace())
            .filter_map(|text| {
                let (first, last) = text.split_once(':').unwrap_or((text, text));
                let ((col, row), (last_col, last_row)) = (parse_cell(first)?, parse_cell(last)?);
                (last_col >= col && last_row >= row).then_some(Range {
                    col,
                    row,
                    cols: last_col - col + 1,
                    rows: last_row - row + 1,
                })
            })
            .collect();
        if !ranges.is_empty() {
            result.unlocked.insert(index, ranges);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(col: u32, row: u32) -> Range {
        Range { col, row, cols: 1, rows: 1 }
    }

    #[test]
    fn protected_sheet_blocks_locked_cells_only() {
        let mut e = Engine::new().unwrap();
        e.set_cell(0, 0, 0, "1").unwrap();
        e.set_range_unlocked(0, Range { col: 2, row: 2, cols: 2, rows: 2 }, true).unwrap();
        e.set_sheet_protected(0, true);
        let err = e.set_cell(0, 0, 0, "2").unwrap_err();
        assert!(err.starts_with(PREFIX), "{err}");
        assert!(e.set_cell(0, 3, 3, "ok").is_ok());
        assert!(e.clear(0, cell(0, 0)).is_err());
        assert!(e.clear(0, Range { col: 2, row: 2, cols: 2, rows: 2 }).is_ok());
        assert!(e.clear(0, Range { col: 2, row: 2, cols: 3, rows: 2 }).is_err(), "passa da área desbloqueada");
        assert!(e.set_col_width(0, 0, 80.0).is_err());
        e.set_sheet_protected(0, false);
        assert!(e.set_cell(0, 0, 0, "2").is_ok());
    }

    #[test]
    fn lock_and_unlock_split_ranges() {
        let mut e = Engine::new().unwrap();
        e.set_range_unlocked(0, Range { col: 0, row: 0, cols: 4, rows: 4 }, true).unwrap();
        e.set_range_unlocked(0, cell(1, 1), false).unwrap();
        e.set_sheet_protected(0, true);
        assert!(e.set_cell(0, 0, 0, "a").is_ok());
        assert!(e.set_cell(0, 1, 1, "a").is_err());
        assert!(e.set_cell(0, 3, 3, "a").is_ok());
        // Bloquear a planilha de novo: o que sobrou do desbloqueio continua.
        assert_eq!(e.protection(0).unlocked.iter().map(|r| r.cols * r.rows).sum::<u32>(), 15);
        // Não se muda o bloqueio de uma planilha protegida.
        assert!(e.set_range_unlocked(0, cell(0, 0), false).is_err());
    }

    #[test]
    fn protection_survives_xlsx_and_follows_deleted_sheets() {
        let mut e = Engine::new().unwrap();
        e.set_range_unlocked(0, Range { col: 1, row: 1, cols: 2, rows: 3 }, true).unwrap();
        e.set_sheet_protected(0, true);
        let path = std::env::temp_dir().join("abacus_protection.xlsx");
        e.save(&path).unwrap();
        let mut back = Engine::open(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert!(back.protection(0).protected);
        assert_eq!(back.protection(0).unlocked, vec![Range { col: 1, row: 1, cols: 2, rows: 3 }]);
        assert!(back.set_cell(0, 0, 0, "x").is_err());
        assert!(back.set_cell(0, 1, 1, "x").is_ok());
        back.set_sheet_protected(0, false);
        let second = back.add_sheet().unwrap();
        back.set_sheet_protected(second, true);
        back.delete_sheet(0).unwrap();
        assert!(back.protection(0).protected);
    }
}
