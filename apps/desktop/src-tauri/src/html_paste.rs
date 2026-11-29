//! Lê a primeira tabela de um trecho de HTML (o que Excel, Word, Google
//! Planilhas e navegadores põem na área de transferência) para colar com a
//! formatação: negrito, itálico, sublinhado, tachado, cores e alinhamento.

use std::collections::HashMap;

/// Uma célula da tabela colada.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct PastedCell {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// Cor do texto, como `#RRGGBB`; `None` é a padrão (preto).
    pub color: Option<String>,
    /// Cor de fundo, como `#RRGGBB`; `None` é sem fundo (ou branco).
    pub fill: Option<String>,
    /// `left`, `center` ou `right`.
    pub align: Option<&'static str>,
}

impl PastedCell {
    /// Se a célula tem algo além do texto a aplicar.
    pub fn is_styled(&self) -> bool {
        self.bold
            || self.italic
            || self.underline
            || self.strike
            || self.color.is_some()
            || self.fill.is_some()
            || self.align.is_some()
    }
}

/// Estilo declarado por CSS ou por marcas de formatação; `None` deixa o valor
/// de quem vem antes (a classe, a célula).
#[derive(Debug, Default, Clone)]
struct Look {
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
    color: Option<Option<String>>,
    fill: Option<Option<String>>,
    align: Option<Option<&'static str>>,
}

impl Look {
    /// Põe por cima o que `other` declara.
    fn over(&mut self, other: &Look) {
        macro_rules! take {
            ($($field:ident),*) => { $(if other.$field.is_some() { self.$field = other.$field.clone(); })* };
        }
        take!(bold, italic, underline, strike, color, fill, align);
    }

    fn apply(&self, cell: &mut PastedCell) {
        cell.bold = self.bold.unwrap_or(false);
        cell.italic = self.italic.unwrap_or(false);
        cell.underline = self.underline.unwrap_or(false);
        cell.strike = self.strike.unwrap_or(false);
        cell.color = self.color.clone().flatten();
        cell.fill = self.fill.clone().flatten();
        cell.align = self.align.flatten();
    }
}

const NAMED_COLORS: &[(&str, &str)] = &[
    ("black", "#000000"),
    ("white", "#ffffff"),
    ("red", "#ff0000"),
    ("green", "#008000"),
    ("lime", "#00ff00"),
    ("blue", "#0000ff"),
    ("yellow", "#ffff00"),
    ("orange", "#ffa500"),
    ("purple", "#800080"),
    ("gray", "#808080"),
    ("grey", "#808080"),
    ("silver", "#c0c0c0"),
    ("navy", "#000080"),
    ("teal", "#008080"),
    ("maroon", "#800000"),
    ("aqua", "#00ffff"),
    ("cyan", "#00ffff"),
    ("fuchsia", "#ff00ff"),
    ("magenta", "#ff00ff"),
    ("olive", "#808000"),
    ("pink", "#ffc0cb"),
    ("brown", "#a52a2a"),
];

/// Uma cor CSS como `#rrggbb`, ou `None` se não é uma cor opaca reconhecida.
fn parse_color(value: &str) -> Option<String> {
    let value = value.trim().to_ascii_lowercase();
    let value = value.trim_end_matches("!important").trim();
    if let Some(hex) = value.strip_prefix('#') {
        return match hex.len() {
            6 if hex.chars().all(|c| c.is_ascii_hexdigit()) => Some(format!("#{hex}")),
            3 if hex.chars().all(|c| c.is_ascii_hexdigit()) => {
                Some(format!("#{}", hex.chars().flat_map(|c| [c, c]).collect::<String>()))
            }
            _ => None,
        };
    }
    if let Some(args) = value.strip_prefix("rgb(").and_then(|rest| rest.strip_suffix(')')) {
        let parts: Vec<u8> = args
            .split(',')
            .filter_map(|part| part.trim().parse::<f32>().ok())
            .map(|n| n.clamp(0.0, 255.0) as u8)
            .collect();
        if let [r, g, b] = parts[..] {
            return Some(format!("#{r:02x}{g:02x}{b:02x}"));
        }
        return None;
    }
    NAMED_COLORS.iter().find(|(name, _)| *name == value).map(|(_, hex)| hex.to_string())
}

/// Preto e branco são o padrão da planilha: aplicá-los só sujaria o estilo.
fn meaningful(color: Option<String>, default: &str) -> Option<String> {
    color.filter(|color| color != default)
}

/// Lê as declarações de um bloco CSS (`font-weight:bold; color:red`).
fn parse_declarations(css: &str) -> Look {
    let mut look = Look::default();
    for declaration in css.split(';') {
        let Some((name, value)) = declaration.split_once(':') else { continue };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim().to_ascii_lowercase();
        let value = value.trim_end_matches("!important").trim();
        match name.as_str() {
            "font-weight" => {
                look.bold = Some(value == "bold" || value == "bolder" || value.parse::<u32>().is_ok_and(|n| n >= 600));
            }
            "font-style" => look.italic = Some(value == "italic" || value == "oblique"),
            "text-decoration" | "text-decoration-line" => {
                look.underline = Some(value.contains("underline"));
                look.strike = Some(value.contains("line-through"));
            }
            "color" => look.color = Some(meaningful(parse_color(value), "#000000")),
            "background" | "background-color" => {
                // `background` aceita muita coisa; só a cor interessa.
                let first = value.split_whitespace().next().unwrap_or("");
                look.fill =
                    Some(meaningful(parse_color(if first.starts_with("rgb(") { value } else { first }), "#ffffff"));
            }
            "text-align" => {
                look.align = Some(match value {
                    "left" => Some("left"),
                    "center" => Some("center"),
                    "right" => Some("right"),
                    _ => None,
                });
            }
            _ => {}
        }
    }
    look
}

/// As regras `.classe { … }` e `td { … }` de um bloco `<style>`.
fn parse_stylesheet(css: &str, rules: &mut HashMap<String, Look>) {
    // Os comentários de Excel (`<!-- … -->`) e de CSS atrapalham a leitura.
    let css = css.replace("<!--", "").replace("-->", "");
    let mut rest = css.as_str();
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else { break };
        let selectors = &rest[..open];
        let body = &rest[open + 1..open + close];
        let look = parse_declarations(body);
        for selector in selectors.split(',') {
            let selector = selector.trim().trim_start_matches(|c: char| c == '/' || c == '*' || c.is_whitespace());
            // Só `td`, `th` e `.classe` (ou `td.classe`) valem.
            let name = selector.rsplit('}').next().unwrap_or(selector).trim();
            if let Some(class) = name.rsplit('.').next().filter(|_| name.contains('.')) {
                rules.entry(format!(".{class}")).or_default().over(&look);
            } else if name == "td" || name == "th" {
                rules.entry(name.to_string()).or_default().over(&look);
            }
        }
        rest = &rest[open + close + 1..];
    }
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some(end) = rest.find(';').filter(|end| *end <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let decoded = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => name
                .strip_prefix('#')
                .and_then(|num| match num.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                    None => num.parse().ok(),
                })
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Nome da marca e atributos (já em minúsculas) de `<td class="x" style='…'>`.
fn parse_tag(inner: &str) -> (String, bool, HashMap<String, String>) {
    let inner = inner.trim();
    let closing = inner.starts_with('/');
    let inner = inner.trim_start_matches('/').trim_end_matches('/').trim();
    let name_end = inner.find(|c: char| c.is_whitespace()).unwrap_or(inner.len());
    let name = inner[..name_end].to_ascii_lowercase();
    let mut attrs = HashMap::new();
    let mut rest = inner[name_end..].trim_start();
    while !rest.is_empty() {
        let key_end = rest.find(|c: char| c == '=' || c.is_whitespace()).unwrap_or(rest.len());
        let key = rest[..key_end].to_ascii_lowercase();
        rest = rest[key_end..].trim_start();
        let mut value = String::new();
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            if let Some(quote) = after.chars().next().filter(|c| *c == '"' || *c == '\'') {
                let body = &after[1..];
                let end = body.find(quote).unwrap_or(body.len());
                value = body[..end].to_string();
                rest = body.get(end + 1..).unwrap_or("").trim_start();
            } else {
                let end = after.find(|c: char| c.is_whitespace()).unwrap_or(after.len());
                value = after[..end].to_string();
                rest = after[end..].trim_start();
            }
        }
        if !key.is_empty() {
            attrs.insert(key, decode_entities(&value));
        }
    }
    (name, closing, attrs)
}

/// Marcas de formatação dentro de uma célula.
fn tag_look(name: &str, attrs: &HashMap<String, String>) -> Look {
    let mut look = Look::default();
    match name {
        "b" | "strong" => look.bold = Some(true),
        "i" | "em" => look.italic = Some(true),
        "u" | "ins" => look.underline = Some(true),
        "s" | "strike" | "del" => look.strike = Some(true),
        "font" => {
            if let Some(color) = attrs.get("color") {
                look.color = Some(meaningful(parse_color(color), "#000000"));
            }
        }
        _ => {}
    }
    if let Some(style) = attrs.get("style") {
        look.over(&parse_declarations(style));
    }
    look
}

/// A primeira tabela do HTML, linha por linha. `None` se não há tabela ou ela é vazia.
pub fn parse_table(html: &str) -> Option<Vec<Vec<PastedCell>>> {
    let mut rules: HashMap<String, Look> = HashMap::new();
    let mut rows: Vec<Vec<PastedCell>> = Vec::new();
    let mut depth = 0usize;
    let mut done = false;
    // A célula em leitura.
    let mut cell: Option<(PastedCell, Look)> = None;
    let mut text = String::new();
    let mut spans = 1usize;
    // Formatação aberta dentro da célula, e a que valeu para o primeiro texto.
    let mut open: Vec<(String, Look)> = Vec::new();
    let mut inner_look: Option<Look> = None;

    let mut rest = html;
    while !rest.is_empty() && !done {
        let Some(lt) = rest.find('<') else {
            if cell.is_some() {
                text.push_str(&decode_entities(rest));
            }
            break;
        };
        let chunk = &rest[..lt];
        if cell.is_some() && !chunk.is_empty() {
            let decoded = decode_entities(chunk);
            if inner_look.is_none() && !decoded.trim().is_empty() {
                let mut look = Look::default();
                for (_, item) in &open {
                    look.over(item);
                }
                inner_look = Some(look);
            }
            text.push_str(&decoded);
        }
        rest = &rest[lt..];
        if rest.starts_with("<!--") {
            // Os comentários condicionais de Excel (`<![if …]>`) também terminam em `>`.
            let end = rest.find("-->").map_or(rest.len(), |end| end + 3);
            rest = &rest[end..];
            continue;
        }
        let Some(gt) = rest.find('>') else { break };
        let (name, closing, attrs) = parse_tag(&rest[1..gt]);
        rest = &rest[gt + 1..];
        match name.as_str() {
            "style" if !closing => {
                let end = rest.to_ascii_lowercase().find("</style").unwrap_or(rest.len());
                parse_stylesheet(&rest[..end], &mut rules);
                rest = &rest[end..];
            }
            "script" if !closing => {
                let end = rest.to_ascii_lowercase().find("</script").unwrap_or(rest.len());
                rest = &rest[end..];
            }
            "table" => {
                if closing {
                    depth = depth.saturating_sub(1);
                    done = depth == 0 && !rows.is_empty();
                } else {
                    depth += 1;
                }
            }
            "tr" if depth == 1 && !closing => rows.push(Vec::new()),
            "td" | "th" if depth == 1 => {
                if closing {
                    if let Some((mut done_cell, base)) = cell.take() {
                        let mut look = base;
                        if let Some(inner) = inner_look.take() {
                            look.over(&inner);
                        }
                        look.apply(&mut done_cell);
                        done_cell.text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                        // Quebras de linha de `<br>` ficam marcadas com `\u{1}`.
                        done_cell.text = done_cell.text.replace('\u{1}', "\n").trim().to_string();
                        if let Some(row) = rows.last_mut() {
                            for _ in 1..spans {
                                row.push(PastedCell {
                                    text: String::new(),
                                    fill: done_cell.fill.clone(),
                                    ..PastedCell::default()
                                });
                            }
                            row.insert(row.len() - (spans - 1), done_cell);
                        }
                    }
                } else {
                    if rows.is_empty() {
                        rows.push(Vec::new());
                    }
                    let mut base = rules.get(&name).cloned().unwrap_or_default();
                    for class in attrs.get("class").map(String::as_str).unwrap_or("").split_whitespace() {
                        if let Some(rule) = rules.get(&format!(".{class}")) {
                            base.over(rule);
                        }
                    }
                    if let Some(style) = attrs.get("style") {
                        base.over(&parse_declarations(style));
                    }
                    if let Some(align) = attrs.get("align") {
                        base.over(&parse_declarations(&format!("text-align:{align}")));
                    }
                    if let Some(color) = attrs.get("bgcolor") {
                        base.fill = Some(meaningful(parse_color(color), "#ffffff"));
                    }
                    spans = attrs.get("colspan").and_then(|n| n.parse().ok()).unwrap_or(1).clamp(1, 200);
                    cell = Some((PastedCell::default(), base));
                    text.clear();
                    open.clear();
                    inner_look = None;
                }
            }
            "br" if cell.is_some() => text.push('\u{1}'),
            _ if cell.is_some() => {
                if closing {
                    if let Some(index) = open.iter().rposition(|(open_name, _)| *open_name == name) {
                        open.truncate(index);
                    }
                } else if !matches!(name.as_str(), "p" | "div" | "o:p") || attrs.contains_key("style") {
                    open.push((name.clone(), tag_look(&name, &attrs)));
                }
            }
            _ => {}
        }
    }
    rows.retain(|row| !row.is_empty());
    (!rows.is_empty()).then_some(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_inline_formatting_and_text() {
        let html = r##"<html><body><table>
            <tr><td style="font-weight:700;color:#FF0000">Total &amp; mais</td><td><b><i>x</i></b></td></tr>
            <tr><td align="right" bgcolor="#ffff00">12</td><td style="text-decoration:underline line-through">y</td></tr>
        </table></body></html>"##;
        let table = parse_table(html).unwrap();
        assert_eq!(table.len(), 2);
        assert_eq!(table[0][0].text, "Total & mais");
        assert!(table[0][0].bold);
        assert_eq!(table[0][0].color.as_deref(), Some("#ff0000"));
        assert!(table[0][1].bold && table[0][1].italic);
        assert_eq!(table[1][0].align, Some("right"));
        assert_eq!(table[1][0].fill.as_deref(), Some("#ffff00"));
        assert!(table[1][1].underline && table[1][1].strike);
    }

    #[test]
    fn reads_classes_from_style_block_like_excel() {
        let html = r##"<style><!--
            td {padding:0px; color:windowtext;}
            .xl65 {font-weight:700; background:#4F46E5; color:white;}
            .xl66 {text-align:center;}
            --></style>
            <table><tr><td class=xl65>A</td><td class=xl66>B</td><td>C</td></tr></table>"##;
        let row = &parse_table(html).unwrap()[0];
        assert!(row[0].bold);
        assert_eq!(row[0].fill.as_deref(), Some("#4f46e5"));
        // Texto branco é uma cor de verdade e deve ser mantido.
        assert_eq!(row[0].color.as_deref(), Some("#ffffff"));
        assert_eq!(row[1].align, Some("center"));
        assert!(!row[2].is_styled());
    }

    #[test]
    fn ignores_default_colors_and_pads_colspan() {
        let html = r##"<table><tr><td colspan=2 style="background:white;color:black">ab</td><td>c</td></tr></table>"##;
        let row = &parse_table(html).unwrap()[0];
        assert_eq!(row.len(), 3);
        assert_eq!(row[0].text, "ab");
        assert!(!row[0].is_styled());
        assert_eq!(row[1].text, "");
        assert_eq!(row[2].text, "c");
    }

    #[test]
    fn keeps_line_breaks_and_collapses_whitespace() {
        let html = "<table><tr><td>uma\n   linha<br>outra&nbsp;linha</td></tr></table>";
        assert_eq!(parse_table(html).unwrap()[0][0].text, "uma linha\noutra linha");
    }

    #[test]
    fn only_the_first_table_and_none_without_one() {
        assert!(parse_table("<p>texto solto</p>").is_none());
        let html = "<table><tr><td>1</td></tr></table><table><tr><td>2</td></tr></table>";
        let table = parse_table(html).unwrap();
        assert_eq!(table.len(), 1);
        assert_eq!(table[0][0].text, "1");
    }
}
