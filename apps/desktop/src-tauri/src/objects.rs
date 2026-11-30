//! Imagens e formas desenhadas sobre a planilha. Ficam presas a células,
//! como os gráficos; o motor não as conhece, então o Abacus as guarda (com
//! desfazer) e as grava e lê no desenho (`drawing`) do `.xlsx`.

use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};

use crate::charts::{Node, escape, parse_xml, rels_path, resolve, shift_point};
use crate::engine::{Engine, MAX_COLS as COLS, MAX_ROWS as ROWS};

const MAX_COLS: u32 = COLS as u32;
const MAX_ROWS: u32 = ROWS as u32;
use crate::package;

const XML_DECLARATION: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const REL_DRAWING: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing";
const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
/// Tamanho máximo de uma imagem, em bytes.
const MAX_IMAGE: usize = 12 * 1024 * 1024;
/// Pixels por célula padrão, para ler âncoras de um só canto.
const EMU: u32 = 9525;
/// Tags que vêm depois de `drawing` numa planilha.
const AFTER_DRAWING: [&str; 8] = [
    "<legacyDrawing",
    "<legacyDrawingHF",
    "<drawingHF",
    "<picture",
    "<oleObjects",
    "<controls",
    "<tableParts",
    "<extLst",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ShapeKind {
    Rect,
    Rounded,
    Ellipse,
    Triangle,
    Line,
    Arrow,
}

impl ShapeKind {
    fn preset(self) -> &'static str {
        match self {
            ShapeKind::Rect => "rect",
            ShapeKind::Rounded => "roundRect",
            ShapeKind::Ellipse => "ellipse",
            ShapeKind::Triangle => "triangle",
            ShapeKind::Line | ShapeKind::Arrow => "line",
        }
    }

    fn is_line(self) -> bool {
        matches!(self, ShapeKind::Line | ShapeKind::Arrow)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    Picture { ext: String, data: Arc<Vec<u8>> },
    Shape { shape: ShapeKind, fill: String, line: String, text: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Object {
    pub id: u32,
    pub sheet: u32,
    pub from_col: u32,
    pub from_row: u32,
    pub to_col: u32,
    pub to_row: u32,
    pub body: Body,
}

/// O que a interface recebe de cada objeto (a imagem em si vem à parte).
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectView {
    pub id: u32,
    pub from_col: u32,
    pub from_row: u32,
    pub to_col: u32,
    pub to_row: u32,
    /// `picture` ou o nome da forma.
    pub kind: String,
    pub fill: String,
    pub line: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectEdit {
    pub id: u32,
    pub from_col: u32,
    pub from_row: u32,
    pub to_col: u32,
    pub to_row: u32,
    #[serde(default)]
    pub fill: String,
    #[serde(default)]
    pub line: String,
    #[serde(default)]
    pub text: String,
}

fn clean_color(color: &str, fallback: &str) -> String {
    let hex = color.trim().trim_start_matches('#');
    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        format!("#{}", hex.to_lowercase())
    } else {
        fallback.into()
    }
}

fn image_ext(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("png")
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        Some("jpeg")
    } else if bytes.starts_with(b"GIF8") {
        Some("gif")
    } else if bytes.starts_with(b"BM") {
        Some("bmp")
    } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

impl Engine {
    pub fn objects(&self, sheet: u32) -> Vec<ObjectView> {
        self.objects
            .iter()
            .filter(|o| o.sheet == sheet)
            .map(|o| {
                let (kind, fill, line, text) = match &o.body {
                    Body::Picture { .. } => ("picture".to_string(), String::new(), String::new(), String::new()),
                    Body::Shape { shape, fill, line, text } => {
                        let name = serde_json::to_value(shape)
                            .ok()
                            .and_then(|v| v.as_str().map(String::from))
                            .unwrap_or_default();
                        (name, fill.clone(), line.clone(), text.clone())
                    }
                };
                ObjectView {
                    id: o.id,
                    from_col: o.from_col,
                    from_row: o.from_row,
                    to_col: o.to_col,
                    to_row: o.to_row,
                    kind,
                    fill,
                    line,
                    text,
                }
            })
            .collect()
    }

    /// A imagem como endereço de dados (`data:image/png;base64,…`).
    pub fn object_image(&self, id: u32) -> Result<String, String> {
        match self.objects.iter().find(|o| o.id == id).map(|o| &o.body) {
            Some(Body::Picture { ext, data }) => {
                Ok(format!("data:image/{ext};base64,{}", STANDARD.encode(data.as_slice())))
            }
            _ => Err("a imagem não existe mais".into()),
        }
    }

    fn next_object_id(&self) -> u32 {
        self.objects.iter().map(|o| o.id).max().unwrap_or(0) + 1
    }

    /// Quantas colunas (e linhas) cabem em `width` por `height` pixels a partir da célula.
    fn cells_for(&self, sheet: u32, col: u32, row: u32, width: f64, height: f64) -> Result<(u32, u32), String> {
        let (r0, c0) = crate::engine::to_ironcalc(col, row)?;
        let (mut used, mut cols) = (0.0, 0);
        while used < width && col + cols < MAX_COLS {
            used += self.model.get_column_width(sheet, c0 + cols as i32).unwrap_or(64.0);
            cols += 1;
        }
        let (mut used, mut rows) = (0.0, 0);
        while used < height && row + rows < MAX_ROWS {
            used += self.model.get_row_height(sheet, r0 + rows as i32).unwrap_or(20.0);
            rows += 1;
        }
        Ok((cols.max(1), rows.max(1)))
    }

    /// Insere uma imagem (os bytes do arquivo) com o canto em `col`, `row`.
    /// `width` e `height`, em pixels, dizem o tamanho que ela deve ter.
    pub fn add_picture(
        &mut self,
        sheet: u32,
        col: u32,
        row: u32,
        bytes: Vec<u8>,
        width: f64,
        height: f64,
    ) -> Result<ObjectView, String> {
        self.ensure_sheet_open(sheet)?;
        if bytes.len() > MAX_IMAGE {
            return Err("a imagem é grande demais (máximo de 12 MB)".into());
        }
        let ext = image_ext(&bytes).ok_or("formato de imagem não reconhecido (use PNG, JPEG, GIF, BMP ou WebP)")?;
        let (cols, rows) = self.cells_for(sheet, col, row, width.clamp(8.0, 3000.0), height.clamp(8.0, 3000.0))?;
        let object = Object {
            id: self.next_object_id(),
            sheet,
            from_col: col,
            from_row: row,
            to_col: (col + cols - 1).min(MAX_COLS - 1),
            to_row: (row + rows - 1).min(MAX_ROWS - 1),
            body: Body::Picture { ext: ext.into(), data: Arc::new(bytes) },
        };
        self.push_object(object)
    }

    pub fn add_shape(&mut self, sheet: u32, col: u32, row: u32, shape: ShapeKind) -> Result<ObjectView, String> {
        self.ensure_sheet_open(sheet)?;
        let (cols, rows) = if shape.is_line() { (3, 1) } else { (3, 4) };
        let object = Object {
            id: self.next_object_id(),
            sheet,
            from_col: col,
            from_row: row,
            to_col: (col + cols - 1).min(MAX_COLS - 1),
            to_row: (row + rows - 1).min(MAX_ROWS - 1),
            body: Body::Shape {
                shape,
                fill: if shape.is_line() { String::new() } else { "#4472c4".into() },
                line: "#2f5496".into(),
                text: String::new(),
            },
        };
        self.push_object(object)
    }

    fn push_object(&mut self, object: Object) -> Result<ObjectView, String> {
        let id = object.id;
        self.open_undo_step()?;
        self.objects.push(object);
        self.note_state();
        self.objects(self.objects.last().map(|o| o.sheet).unwrap_or(0))
            .into_iter()
            .find(|v| v.id == id)
            .ok_or_else(|| "não foi possível criar o objeto".into())
    }

    /// Move, redimensiona ou muda as cores e o texto de um objeto.
    pub fn update_object(&mut self, edit: ObjectEdit) -> Result<(), String> {
        let Some(old) = self.objects.iter().find(|o| o.id == edit.id) else {
            return Err("o objeto não existe mais".into());
        };
        let _ = old;
        if edit.to_col < edit.from_col
            || edit.to_row < edit.from_row
            || edit.to_col >= MAX_COLS
            || edit.to_row >= MAX_ROWS
        {
            return Err("posição inválida".into());
        }
        self.open_undo_step()?;
        if let Some(o) = self.objects.iter_mut().find(|o| o.id == edit.id) {
            o.from_col = edit.from_col;
            o.from_row = edit.from_row;
            o.to_col = edit.to_col;
            o.to_row = edit.to_row;
            if let Body::Shape { fill, line, text, shape } = &mut o.body {
                *fill = if shape.is_line() { String::new() } else { clean_color(&edit.fill, "#4472c4") };
                *line = clean_color(&edit.line, "#2f5496");
                *text = edit.text.chars().take(2000).collect();
            }
        }
        self.note_state();
        Ok(())
    }

    pub fn delete_object(&mut self, id: u32) -> Result<(), String> {
        if !self.objects.iter().any(|o| o.id == id) {
            return Err("o objeto não existe mais".into());
        }
        self.open_undo_step()?;
        self.objects.retain(|o| o.id != id);
        self.note_state();
        Ok(())
    }

    pub(crate) fn follow_objects(&mut self, sheet: u32, rows: bool, index: u32, count: u32, insert: bool) {
        self.objects.retain_mut(|o| {
            if o.sheet != sheet {
                return true;
            }
            let (first, last) = if rows { (&mut o.from_row, &mut o.to_row) } else { (&mut o.from_col, &mut o.to_col) };
            if !insert && *first >= index && *last < index + count {
                return false;
            }
            let a = shift_point(*first, index, count, insert, false);
            let b = shift_point(*last, index, count, insert, true).max(a);
            *first = a;
            *last = b;
            true
        });
    }

    pub(crate) fn drop_objects_of(&mut self, sheet: u32) {
        self.objects.retain(|o| o.sheet != sheet);
        for o in &mut self.objects {
            if o.sheet > sheet {
                o.sheet -= 1;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Gravação
// ---------------------------------------------------------------------------

fn rgb(color: &str) -> String {
    color.trim_start_matches('#').to_uppercase()
}

fn anchor_xml(o: &Object, extra: &str) -> String {
    format!(
        "<xdr:twoCellAnchor editAs=\"oneCell\"><xdr:from><xdr:col>{}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>{}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>{extra}<xdr:clientData/></xdr:twoCellAnchor>",
        o.from_col,
        o.from_row,
        o.to_col + 1,
        o.to_row + 1
    )
}

fn object_xml(o: &Object, rel_id: Option<&str>) -> String {
    let id = 1000 + o.id;
    let xfrm = "<a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/></a:xfrm>";
    match &o.body {
        Body::Picture { .. } => anchor_xml(
            o,
            &format!(
                "<xdr:pic><xdr:nvPicPr><xdr:cNvPr id=\"{id}\" name=\"Imagem {}\"/><xdr:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></xdr:cNvPicPr></xdr:nvPicPr><xdr:blipFill><a:blip xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:embed=\"{}\"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr>{xfrm}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic>",
                o.id,
                rel_id.unwrap_or_default()
            ),
        ),
        Body::Shape { shape, line, .. } if shape.is_line() => {
            let tail = if *shape == ShapeKind::Arrow { "<a:tailEnd type=\"triangle\"/>" } else { "" };
            anchor_xml(
                o,
                &format!(
                    "<xdr:cxnSp macro=\"\"><xdr:nvCxnSpPr><xdr:cNvPr id=\"{id}\" name=\"Linha {}\"/><xdr:cNvCxnSpPr/></xdr:nvCxnSpPr><xdr:spPr>{xfrm}<a:prstGeom prst=\"line\"><a:avLst/></a:prstGeom><a:ln w=\"19050\"><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill>{tail}</a:ln></xdr:spPr></xdr:cxnSp>",
                    o.id,
                    rgb(line)
                ),
            )
        }
        Body::Shape { shape, fill, line, text } => {
            let body = if text.is_empty() {
                "<xdr:txBody><a:bodyPr rtlCol=\"0\" anchor=\"ctr\"/><a:lstStyle/><a:p><a:endParaRPr lang=\"pt-BR\"/></a:p></xdr:txBody>".to_string()
            } else {
                let paragraphs: String = text
                    .lines()
                    .map(|l| format!("<a:p><a:pPr algn=\"ctr\"/><a:r><a:rPr lang=\"pt-BR\" sz=\"1100\"><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill></a:rPr><a:t>{}</a:t></a:r></a:p>", escape(l)))
                    .collect();
                format!(
                    "<xdr:txBody><a:bodyPr vertOverflow=\"clip\" rtlCol=\"0\" anchor=\"ctr\"/><a:lstStyle/>{paragraphs}</xdr:txBody>"
                )
            };
            anchor_xml(
                o,
                &format!(
                    "<xdr:sp macro=\"\" textlink=\"\"><xdr:nvSpPr><xdr:cNvPr id=\"{id}\" name=\"Forma {}\"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr>{xfrm}<a:prstGeom prst=\"{}\"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill><a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill></a:ln></xdr:spPr>{body}</xdr:sp>",
                    o.id,
                    shape.preset(),
                    rgb(fill),
                    rgb(line)
                ),
            )
        }
    }
}

pub fn write_into(xlsx: Vec<u8>, sheet_names: &[String], objects: &[Object]) -> Result<Vec<u8>, String> {
    if objects.is_empty() {
        return Ok(xlsx);
    }
    let mut parts = package::read_parts(&xlsx)?;
    let mut content_types =
        package::take_text(&mut parts, "[Content_Types].xml").ok_or("o arquivo não tem [Content_Types].xml")?;
    let mut extra_types = String::new();
    let mut media = 0usize;
    for (index, part) in package::sheet_parts(&xlsx, sheet_names) {
        let here: Vec<&Object> = objects.iter().filter(|o| o.sheet as usize == index).collect();
        if here.is_empty() {
            continue;
        }
        let number = index + 1;
        // O desenho que a planilha já tem (o dos gráficos) ou um novo.
        let sheet_rels_part = rels_path(&part);
        let mut sheet_rels = package::take_text(&mut parts, &sheet_rels_part);
        let existing = sheet_rels.as_deref().map(str::as_bytes).and_then(parse_xml).and_then(|root| {
            root.children
                .iter()
                .find(|r| r.attr("Type") == Some(REL_DRAWING))
                .and_then(|r| r.attr("Target").map(|t| resolve(&part, t)))
        });
        let (drawing_part, fresh) = match existing {
            Some(path) => (path, false),
            None => (format!("xl/drawings/drawingObjects{number}.xml"), true),
        };
        let drawing_rels_part = rels_path(&drawing_part);
        let mut drawing = if fresh {
            format!(
                "{XML_DECLARATION}\n<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"></xdr:wsDr>"
            )
        } else {
            package::take_text(&mut parts, &drawing_part).ok_or("desenho não encontrado no arquivo")?
        };
        let mut drawing_rels = package::take_text(&mut parts, &drawing_rels_part).unwrap_or_else(|| {
            format!("{XML_DECLARATION}\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"></Relationships>")
        });

        let mut anchors = String::new();
        let mut links = String::new();
        for o in &here {
            let rel = if let Body::Picture { ext, data } = &o.body {
                media += 1;
                let id = format!("rIdAbacusImg{media}");
                parts.push((format!("xl/media/abacus{media}.{ext}"), data.as_ref().clone()));
                links.push_str(&format!(
                    "<Relationship Id=\"{id}\" Type=\"{REL_IMAGE}\" Target=\"../media/abacus{media}.{ext}\"/>"
                ));
                if !content_types.contains(&format!("Extension=\"{ext}\""))
                    && !extra_types.contains(&format!("Extension=\"{ext}\""))
                {
                    extra_types.push_str(&format!("<Default Extension=\"{ext}\" ContentType=\"image/{ext}\"/>"));
                }
                Some(id)
            } else {
                None
            };
            anchors.push_str(&object_xml(o, rel.as_deref()));
        }
        let at = drawing.rfind("</xdr:wsDr>").ok_or("desenho inválido")?;
        drawing.insert_str(at, &anchors);
        let at = drawing_rels.rfind("</Relationships>").ok_or("relações inválidas")?;
        drawing_rels.insert_str(at, &links);
        parts.push((drawing_part.clone(), drawing.into_bytes()));
        parts.push((drawing_rels_part, drawing_rels.into_bytes()));

        if fresh {
            extra_types.push_str(&format!(
                "<Override PartName=\"/{drawing_part}\" ContentType=\"application/vnd.openxmlformats-officedocument.drawing+xml\"/>"
            ));
            let mut xml = package::take_text(&mut parts, &part).ok_or("planilha não encontrada no arquivo")?;
            let at = AFTER_DRAWING
                .iter()
                .filter_map(|t| xml.find(t))
                .min()
                .or_else(|| xml.rfind("</worksheet>"))
                .ok_or("planilha inválida")?;
            xml.insert_str(at, "<drawing r:id=\"rIdAbacusObjects\"/>");
            parts.push((part.clone(), xml.into_bytes()));
            let link = format!(
                "<Relationship Id=\"rIdAbacusObjects\" Type=\"{REL_DRAWING}\" Target=\"../drawings/drawingObjects{number}.xml\"/>"
            );
            let rels = match sheet_rels.take() {
                Some(mut text) => {
                    let at = text.rfind("</Relationships>").ok_or("relações inválidas")?;
                    text.insert_str(at, &link);
                    text
                }
                None => format!(
                    "{XML_DECLARATION}\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{link}</Relationships>"
                ),
            };
            parts.push((sheet_rels_part, rels.into_bytes()));
        } else if let Some(text) = sheet_rels {
            parts.push((sheet_rels_part, text.into_bytes()));
        }
    }
    let at = content_types.rfind("</Types>").ok_or("[Content_Types].xml inválido")?;
    content_types.insert_str(at, &extra_types);
    parts.insert(0, ("[Content_Types].xml".to_string(), content_types.into_bytes()));
    package::write_parts(parts)
}

// ---------------------------------------------------------------------------
// Leitura
// ---------------------------------------------------------------------------

fn corner(anchor: &Node, name: &str) -> Option<(u32, u32, u32, u32)> {
    let node = anchor.child(name)?;
    let number = |field: &str| node.child(field)?.text.trim().parse::<u32>().ok();
    Some((number("col")?, number("row")?, number("colOff")?, number("rowOff")?))
}

fn color_of(node: &Node, fallback: &str) -> String {
    node.first("srgbClr")
        .and_then(|c| c.attr("val"))
        .map(|v| clean_color(v, fallback))
        .unwrap_or_else(|| fallback.into())
}

/// Imagens e formas simples que o arquivo traz.
pub fn read_from(xlsx: &[u8], sheet_names: &[String]) -> Vec<Object> {
    let Ok(parts) = package::read_parts(xlsx) else { return Vec::new() };
    let find = |name: &str| parts.iter().find(|(n, _)| n == name).map(|(_, bytes)| bytes.as_slice());
    let rels_of = |name: &str| -> Vec<(String, String, String)> {
        let Some(root) = find(&rels_path(name)).and_then(parse_xml) else { return Vec::new() };
        root.children
            .iter()
            .map(|r| {
                (
                    r.attr("Id").unwrap_or_default().into(),
                    r.attr("Type").unwrap_or_default().into(),
                    r.attr("Target").unwrap_or_default().into(),
                )
            })
            .collect()
    };
    let mut found: Vec<Object> = Vec::new();
    for (index, part) in package::sheet_parts(xlsx, sheet_names) {
        let Some((_, _, target)) = rels_of(&part).into_iter().find(|r| r.1 == REL_DRAWING) else { continue };
        let drawing_part = resolve(&part, &target);
        let Some(drawing) = find(&drawing_part).and_then(parse_xml) else { continue };
        let rels = rels_of(&drawing_part);
        for anchor in &drawing.children {
            let Some((from_col, from_row, _, _)) = corner(anchor, "from") else { continue };
            let (to_col, to_row) = match corner(anchor, "to") {
                Some((col, row, col_off, row_off)) => (
                    if col_off == 0 && col > from_col { col - 1 } else { col },
                    if row_off == 0 && row > from_row { row - 1 } else { row },
                ),
                None => {
                    let Some(ext) = anchor.child("ext") else { continue };
                    let size = |f: &str| ext.attr(f).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
                    (from_col + (size("cx") / EMU / 64).max(1) - 1, from_row + (size("cy") / EMU / 20).max(1) - 1)
                }
            };
            let body = if let Some(pic) = anchor.first("pic") {
                let Some(id) = pic.first("blip").and_then(|b| b.attr("embed")) else { continue };
                let Some((_, _, image)) = rels.iter().find(|r| r.0 == id) else { continue };
                let Some(bytes) = find(&resolve(&drawing_part, image)) else { continue };
                let Some(ext) = image_ext(bytes) else { continue };
                Body::Picture { ext: ext.into(), data: Arc::new(bytes.to_vec()) }
            } else if let Some(shape) = anchor.child("sp").or_else(|| anchor.child("cxnSp")) {
                let preset = shape.first("prstGeom").and_then(|g| g.attr("prst")).unwrap_or("rect");
                let arrow = shape.first("tailEnd").is_some() || shape.first("headEnd").is_some();
                let kind = match preset {
                    "roundRect" => ShapeKind::Rounded,
                    "ellipse" => ShapeKind::Ellipse,
                    "triangle" => ShapeKind::Triangle,
                    "line" | "straightConnector1" => {
                        if arrow {
                            ShapeKind::Arrow
                        } else {
                            ShapeKind::Line
                        }
                    }
                    "rect" => ShapeKind::Rect,
                    _ => continue,
                };
                let props = shape.child("spPr");
                let fill = props
                    .and_then(|p| p.child("solidFill"))
                    .map(|f| color_of(f, "#4472c4"))
                    .unwrap_or_else(|| "#4472c4".into());
                let line = props
                    .and_then(|p| p.child("ln"))
                    .map(|l| color_of(l, "#2f5496"))
                    .unwrap_or_else(|| "#2f5496".into());
                let mut texts = Vec::new();
                shape.all("t", &mut texts);
                let text = texts.iter().map(|t| t.text.as_str()).collect::<Vec<_>>().join("\n");
                Body::Shape { shape: kind, fill: if kind.is_line() { String::new() } else { fill }, line, text }
            } else {
                continue;
            };
            found.push(Object {
                id: found.len() as u32 + 1,
                sheet: index as u32,
                from_col,
                from_row,
                to_col,
                to_row,
                body,
            });
        }
    }
    found
}
