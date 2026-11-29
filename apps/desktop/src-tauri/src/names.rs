//! Nomes definidos: apelidos para intervalos (ou fórmulas) usados em fórmulas
//! e na caixa de nome.

use ironcalc::base::DefinedNameEntry;
use serde::{Deserialize, Serialize};

use crate::engine::{Engine, Range};
use crate::print::{area_text, parse_cell};

/// Um nome definido, como a interface o vê.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinedName {
    pub name: String,
    /// A que se refere, sem o `=` (ex.: `'Vendas'!$A$1:$A$10`).
    pub formula: String,
    /// Planilha a que o nome pertence; ausente quando vale para a pasta toda.
    pub scope: Option<u32>,
    /// Intervalo, quando a fórmula é só uma referência a ele: planilha e células.
    #[serde(skip_deserializing)]
    pub target: Option<NameTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NameTarget {
    pub sheet: u32,
    pub range: Range,
}

impl Engine {
    /// A que intervalo uma fórmula como `'Vendas'!$A$1:$B$2` ou `Plan1!A1` aponta.
    fn target_of(&self, formula: &str) -> Option<NameTarget> {
        let (sheet_part, cells) = formula.rsplit_once('!')?;
        let sheet_name = sheet_part.trim_matches('\'').replace("''", "'");
        let sheet = self.sheet_names().iter().position(|n| n.eq_ignore_ascii_case(&sheet_name))? as u32;
        let cells = cells.replace('$', "");
        let (first, last) = cells.split_once(':').unwrap_or((cells.as_str(), cells.as_str()));
        let ((col, row), (last_col, last_row)) = (parse_cell(first)?, parse_cell(last)?);
        (last_col >= col && last_row >= row).then_some(NameTarget {
            sheet,
            range: Range { col, row, cols: last_col - col + 1, rows: last_row - row + 1 },
        })
    }

    /// Os nomes definidos visíveis, em ordem alfabética.
    pub fn defined_names(&self) -> Vec<DefinedName> {
        let mut names: Vec<DefinedName> = self
            .model
            .get_defined_name_list()
            .into_iter()
            .filter(|entry| !entry.hidden && !entry.name.starts_with("_xlnm."))
            .map(|entry| DefinedName {
                target: self.target_of(&entry.formula),
                name: entry.name,
                formula: entry.formula,
                scope: entry.scope,
            })
            .collect();
        names.sort_by_key(|n| n.name.to_lowercase());
        names
    }

    /// Define um nome; se já existir com o mesmo escopo, troca a que ele se refere.
    pub fn define_name(&mut self, name: &str, formula: &str, scope: Option<u32>) -> Result<(), String> {
        let formula = formula.trim().trim_start_matches('=');
        if formula.is_empty() {
            return Err("diga a que o nome se refere".into());
        }
        let depth = self.model.undo_depth();
        let exists =
            self.model.get_defined_name_list().iter().any(|e| e.scope == scope && e.name.eq_ignore_ascii_case(name));
        let result = (if exists { self.model.delete_defined_name(name, scope) } else { Ok(()) }).and_then(|()| {
            self.model.new_defined_name(DefinedNameEntry { scope, ..DefinedNameEntry::new(name, formula) })
        });
        self.model.group_undo_since(depth);
        if result.is_err() && exists {
            // A troca falhou depois de apagar o nome antigo: volta atrás.
            self.model.undo()?;
        }
        result
    }

    /// Define um nome para um intervalo de uma planilha.
    pub fn define_name_for_range(
        &mut self,
        name: &str,
        sheet: u32,
        range: Range,
        scope: Option<u32>,
    ) -> Result<(), String> {
        let sheet_name = self.sheet_names().get(sheet as usize).cloned().ok_or("planilha inexistente")?;
        self.define_name(name, &area_text(&sheet_name, range), scope)
    }

    pub fn delete_name(&mut self, name: &str, scope: Option<u32>) -> Result<(), String> {
        self.model.delete_defined_name(name, scope)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Engine {
        let mut e = Engine::new().unwrap();
        e.set_cell(0, 0, 0, "10").unwrap();
        e.set_cell(0, 0, 1, "20").unwrap();
        e
    }

    #[test]
    fn name_works_in_formulas_and_resolves_target() {
        let mut e = sample();
        e.define_name_for_range("Vendas", 0, Range { col: 0, row: 0, cols: 1, rows: 2 }, None).unwrap();
        e.set_cell(0, 2, 0, "=SOMA(Vendas)").unwrap();
        assert_eq!(e.view_of_cell(0, 2, 0).unwrap().unwrap().display, "30");
        let names = e.defined_names();
        assert_eq!(names.len(), 1);
        assert_eq!(names[0].target.as_ref().unwrap().range, Range { col: 0, row: 0, cols: 1, rows: 2 });
    }

    #[test]
    fn redefine_delete_and_validate() {
        let mut e = sample();
        let sheet = e.sheet_names()[0].clone();
        e.define_name("Total", &format!("{sheet}!$A$1"), None).unwrap();
        e.define_name("Total", &format!("{sheet}!$A$2"), None).unwrap();
        assert_eq!(e.defined_names().len(), 1);
        assert!(e.defined_names()[0].formula.contains("$A$2"));
        assert!(e.define_name("1abc", "$A$1", None).is_err());
        assert!(e.define_name("A1", "$A$1", None).is_err());
        assert!(e.define_name("Vazio", " ", None).is_err());
        assert!(e.define_name("Total", "ÇÇ(", None).is_err());
        assert_eq!(e.defined_names().len(), 1, "o nome antigo deve sobreviver a uma troca inválida");
        e.delete_name("Total", None).unwrap();
        assert!(e.defined_names().is_empty());
    }

    #[test]
    fn names_survive_save_and_print_area_is_not_duplicated() {
        let mut e = sample();
        e.define_name_for_range("Dados", 0, Range { col: 0, row: 0, cols: 1, rows: 2 }, None).unwrap();
        e.set_page_setup(
            0,
            crate::print::PageSetup {
                print_area: Some(Range { col: 0, row: 0, cols: 1, rows: 2 }),
                ..Default::default()
            },
        )
        .unwrap();
        let path = std::env::temp_dir().join("abacus_names_roundtrip.xlsx");
        e.save(&path).unwrap();
        let back = Engine::open(&path).unwrap();
        e = back;
        e.save(&path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).ok();
        let parts = crate::package::read_parts(&bytes).unwrap();
        let workbook =
            String::from_utf8_lossy(&parts.iter().find(|(n, _)| n == "xl/workbook.xml").unwrap().1).into_owned();
        assert_eq!(workbook.matches("_xlnm.Print_Area").count(), 1);
        assert_eq!(e.defined_names().len(), 1);
        assert_eq!(e.defined_names()[0].name, "Dados");
    }
}
