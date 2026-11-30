//! Hiperlinks de células. O motor guarda, desfaz e grava no `.xlsx`; aqui
//! ficam os comandos que a interface usa e a abertura do endereço.

use serde::{Deserialize, Serialize};

use ironcalc::base::types::Link;

use crate::engine::{Engine, Range, to_ironcalc};

/// Um hiperlink e a célula em que está.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CellLink {
    pub col: u32,
    pub row: u32,
    /// `external` (página, e-mail, arquivo) ou `internal` (local deste documento).
    pub kind: String,
    /// Endereço ou local (`Planilha1!A1`).
    pub target: String,
    #[serde(default)]
    pub tooltip: String,
    /// Criado por uma fórmula HYPERLINK: só a fórmula o muda.
    #[serde(default)]
    pub dynamic: bool,
}

fn tip(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

impl Engine {
    pub fn links(&self, sheet: u32) -> Result<Vec<CellLink>, String> {
        Ok(self
            .model
            .get_links_list(sheet)?
            .into_iter()
            .map(|view| {
                let (kind, target, tooltip) = match view.link {
                    Link::External { target, tooltip } => ("external", target, tooltip),
                    Link::Internal { location, tooltip } => ("internal", location, tooltip),
                };
                CellLink {
                    col: (view.column - 1) as u32,
                    row: (view.row - 1) as u32,
                    kind: kind.into(),
                    target,
                    tooltip: tooltip.unwrap_or_default(),
                    dynamic: view.dynamic,
                }
            })
            .collect())
    }

    /// Liga a célula a um endereço. `label` troca o texto da célula; sem ele
    /// o texto fica como está (e, se a célula estiver vazia, mostra o endereço).
    pub fn set_link(
        &mut self,
        sheet: u32,
        col: u32,
        row: u32,
        link: &CellLink,
        label: Option<&str>,
    ) -> Result<(), String> {
        self.ensure_unlocked(sheet, Range { col, row, cols: 1, rows: 1 })?;
        let target = link.target.trim();
        if target.is_empty() {
            return Err("escreva o endereço do link".into());
        }
        let (ic_row, ic_col) = to_ironcalc(col, row)?;
        let value = match link.kind.as_str() {
            "internal" => Link::Internal { location: target.to_string(), tooltip: tip(&link.tooltip) },
            _ => Link::External { target: target.to_string(), tooltip: tip(&link.tooltip) },
        };
        let empty = self.model.get_cell_content(sheet, ic_row, ic_col)?.is_empty();
        let label = match label.map(str::trim) {
            Some(text) if !text.is_empty() => Some(text.to_string()),
            _ if empty => Some(target.to_string()),
            _ => None,
        };
        self.model.set_cell_link(sheet, ic_row, ic_col, value, label.as_deref())
    }

    pub fn remove_link(&mut self, sheet: u32, col: u32, row: u32) -> Result<(), String> {
        self.ensure_unlocked(sheet, Range { col, row, cols: 1, rows: 1 })?;
        let (ic_row, ic_col) = to_ironcalc(col, row)?;
        self.model.delete_cell_link(sheet, ic_row, ic_col)
    }
}

/// Abre um endereço no programa padrão do sistema. Só páginas, e-mails e
/// arquivos: nada que rode comandos.
pub fn open_target(target: &str) -> Result<(), String> {
    let target = target.trim();
    let lower = target.to_lowercase();
    let allowed = ["http://", "https://", "mailto:", "file://"].iter().any(|scheme| lower.starts_with(scheme));
    if !allowed {
        return Err("só é possível abrir endereços http, https, mailto e arquivos".into());
    }
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = std::process::Command::new("rundll32");
        command.args(["url.dll,FileProtocolHandler", target]);
        command
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = std::process::Command::new("open");
        command.arg(target);
        command
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(target);
        command
    };
    command.spawn().map(|_| ()).map_err(|e| format!("não foi possível abrir o endereço: {e}"))
}
