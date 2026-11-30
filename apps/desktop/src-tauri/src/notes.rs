//! Notas das células (os "comentários" antigos do Excel). O motor lê as que
//! o arquivo traz, mas não as edita nem as grava; o Abacus as guarda, as
//! acompanha quando linhas e colunas mudam e as grava no `.xlsx`.

use serde::{Deserialize, Serialize};

use crate::charts::{escape, parse_cell};
use crate::engine::Engine;
use crate::package;

const XML_DECLARATION: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const REL_COMMENTS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments";
const REL_VML: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/vmlDrawing";
const NOTES_REL: &str = "rIdAbacusNotes";
const VML_REL: &str = "rIdAbacusNotesVml";
/// Tags que vêm depois de `legacyDrawing` numa planilha.
const AFTER_LEGACY: [&str; 8] = [
    "<legacyDrawingHF",
    "<drawingHF",
    "<picture",
    "<oleObjects",
    "<controls",
    "<webPublishItems",
    "<tableParts",
    "<extLst",
];
/// Tamanho máximo de uma nota, em caracteres.
const MAX_LEN: usize = 32_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    #[serde(default)]
    pub sheet: u32,
    pub col: u32,
    pub row: u32,
    pub text: String,
    #[serde(default)]
    pub author: String,
}

impl Engine {
    pub fn notes(&self, sheet: u32) -> Vec<Note> {
        self.notes.iter().filter(|note| note.sheet == sheet).cloned().collect()
    }

    /// Cria, troca ou (com texto vazio) apaga a nota de uma célula.
    pub fn set_note(&mut self, sheet: u32, col: u32, row: u32, text: &str) -> Result<(), String> {
        self.ensure_sheet_open(sheet)?;
        if text.chars().count() > MAX_LEN {
            return Err("a nota é longa demais".into());
        }
        let text = text.trim_end();
        self.open_undo_step()?;
        self.notes.retain(|note| !(note.sheet == sheet && note.col == col && note.row == row));
        if !text.trim().is_empty() {
            self.notes.push(Note { sheet, col, row, text: text.to_string(), author: String::new() });
            self.notes.sort_by_key(|note| (note.sheet, note.row, note.col));
        }
        self.note_state();
        Ok(())
    }

    /// As notas acompanham as linhas e colunas inseridas ou excluídas.
    pub(crate) fn follow_notes(&mut self, sheet: u32, rows: bool, index: u32, count: u32, insert: bool) {
        self.notes.retain_mut(|note| {
            if note.sheet != sheet {
                return true;
            }
            let at = if rows { &mut note.row } else { &mut note.col };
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

    pub(crate) fn drop_notes_of(&mut self, sheet: u32) {
        self.notes.retain(|note| note.sheet != sheet);
        for note in &mut self.notes {
            if note.sheet > sheet {
                note.sheet -= 1;
            }
        }
    }

    /// As notas que o motor leu do arquivo.
    pub(crate) fn read_notes(&mut self) {
        let mut found = Vec::new();
        for sheet in 0..self.sheet_names().len() as u32 {
            let Ok(worksheet) = self.model.get_model().workbook.worksheet(sheet) else { continue };
            for comment in &worksheet.comments {
                if let Some((col, row)) = parse_cell(&comment.cell_ref) {
                    found.push(Note {
                        sheet,
                        col,
                        row,
                        text: comment.text.clone(),
                        author: comment.author_name.clone(),
                    });
                }
            }
        }
        self.notes = found;
    }
}

// ---------------------------------------------------------------------------
// Gravação
// ---------------------------------------------------------------------------

fn comments_xml(notes: &[&Note]) -> String {
    let mut authors: Vec<&str> = Vec::new();
    let mut list = String::new();
    for note in notes {
        let author = if note.author.is_empty() { "Abacus" } else { note.author.as_str() };
        let id = authors.iter().position(|a| *a == author).unwrap_or_else(|| {
            authors.push(author);
            authors.len() - 1
        });
        list.push_str(&format!(
            "<comment ref=\"{}{}\" authorId=\"{id}\"><text><r><t xml:space=\"preserve\">{}</t></r></text></comment>",
            crate::charts::col_letters(note.col),
            note.row + 1,
            escape(&note.text)
        ));
    }
    let authors: String = authors.iter().map(|a| format!("<author>{}</author>", escape(a))).collect();
    format!(
        "{XML_DECLARATION}\n<comments xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><authors>{authors}</authors><commentList>{list}</commentList></comments>"
    )
}

/// O desenho antigo (VML) que o Excel exige para mostrar as notas.
fn vml_xml(notes: &[&Note], number: usize) -> String {
    let shapes: String = notes
        .iter()
        .enumerate()
        .map(|(k, note)| {
            format!(
                "<v:shape id=\"_x0000_s{id}\" type=\"#_x0000_t202\" style=\"position:absolute;margin-left:80pt;margin-top:5pt;width:140pt;height:70pt;z-index:{z};visibility:hidden\" fillcolor=\"#ffffe1\" o:insetmode=\"auto\"><v:fill color2=\"#ffffe1\"/><v:shadow on=\"t\" color=\"black\" obscured=\"t\"/><v:path o:connecttype=\"none\"/><v:textbox style=\"mso-direction-alt:auto\"><div style=\"text-align:left\"></div></v:textbox><x:ClientData ObjectType=\"Note\"><x:MoveWithCells/><x:SizeWithCells/><x:Anchor>{c1}, 15, {r0}, 2, {c3}, 15, {r4}, 16</x:Anchor><x:AutoFill>False</x:AutoFill><x:Row>{row}</x:Row><x:Column>{col}</x:Column></x:ClientData></v:shape>",
                id = 1024 * number + 1 + k,
                z = k + 1,
                c1 = note.col + 1,
                c3 = note.col + 4,
                r0 = note.row.saturating_sub(1),
                r4 = note.row + 4,
                row = note.row,
                col = note.col,
            )
        })
        .collect();
    format!(
        "<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"{number}\"/></o:shapelayout><v:shapetype id=\"_x0000_t202\" coordsize=\"21600,21600\" o:spt=\"202\" path=\"m,l,21600r21600,l21600,xe\"><v:stroke joinstyle=\"miter\"/><v:path gradientshapeok=\"t\" o:connecttype=\"rect\"/></v:shapetype>{shapes}</xml>"
    )
}

pub fn write_into(xlsx: Vec<u8>, sheet_names: &[String], notes: &[Note]) -> Result<Vec<u8>, String> {
    if notes.is_empty() {
        return Ok(xlsx);
    }
    let mut parts = package::read_parts(&xlsx)?;
    let mut content_types =
        package::take_text(&mut parts, "[Content_Types].xml").ok_or("o arquivo não tem [Content_Types].xml")?;
    let mut overrides = String::new();
    for (index, part) in package::sheet_parts(&xlsx, sheet_names) {
        let here: Vec<&Note> = notes.iter().filter(|note| note.sheet as usize == index).collect();
        if here.is_empty() {
            continue;
        }
        let number = index + 1;
        parts.push((format!("xl/comments{number}.xml"), comments_xml(&here).into_bytes()));
        parts.push((format!("xl/drawings/vmlDrawingNotes{number}.vml"), vml_xml(&here, number).into_bytes()));
        overrides.push_str(&format!(
            "<Override PartName=\"/xl/comments{number}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml\"/>"
        ));

        let mut xml = package::take_text(&mut parts, &part).ok_or("planilha não encontrada no arquivo")?;
        let tag = format!("<legacyDrawing r:id=\"{VML_REL}\"/>");
        let at = AFTER_LEGACY
            .iter()
            .filter_map(|t| xml.find(t))
            .min()
            .or_else(|| xml.rfind("</worksheet>"))
            .ok_or("planilha inválida")?;
        xml.insert_str(at, &tag);
        parts.push((part.clone(), xml.into_bytes()));

        let (dir, file) = part.rsplit_once('/').ok_or("caminho de planilha inválido")?;
        let rels_part = format!("{dir}/_rels/{file}.rels");
        let links = format!(
            "<Relationship Id=\"{NOTES_REL}\" Type=\"{REL_COMMENTS}\" Target=\"../comments{number}.xml\"/><Relationship Id=\"{VML_REL}\" Type=\"{REL_VML}\" Target=\"../drawings/vmlDrawingNotes{number}.vml\"/>"
        );
        let rels = match package::take_text(&mut parts, &rels_part) {
            Some(mut existing) => {
                let at = existing.rfind("</Relationships>").ok_or("relações inválidas")?;
                existing.insert_str(at, &links);
                existing
            }
            None => format!(
                "{XML_DECLARATION}\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{links}</Relationships>"
            ),
        };
        parts.push((rels_part, rels.into_bytes()));
    }
    if !content_types.contains("Extension=\"vml\"") {
        overrides.push_str(
            "<Default Extension=\"vml\" ContentType=\"application/vnd.openxmlformats-officedocument.vmlDrawing\"/>",
        );
    }
    let at = content_types.rfind("</Types>").ok_or("[Content_Types].xml inválido")?;
    content_types.insert_str(at, &overrides);
    parts.insert(0, ("[Content_Types].xml".to_string(), content_types.into_bytes()));
    package::write_parts(parts)
}
