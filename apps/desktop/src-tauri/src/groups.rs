//! Estrutura de tópicos: grupos de linhas ou colunas que se recolhem. O motor
//! só sabe ocultar; o Abacus guarda os grupos (com desfazer) e os grava no
//! `.xlsx` como `outlineLevel` em `<row>` e `<col>`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::charts::parse_xml;
use crate::engine::{Axis, Engine};
use crate::package;

/// Níveis de grupo dentro de grupo, como no Excel.
const MAX_LEVEL: u32 = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    #[serde(default)]
    pub sheet: u32,
    pub rows: bool,
    pub first: u32,
    pub last: u32,
    pub collapsed: bool,
}

fn is_rows(axis: Axis) -> bool {
    matches!(axis, Axis::Rows)
}

impl Engine {
    pub fn groups(&self, sheet: u32) -> Vec<Group> {
        self.groups.iter().filter(|g| g.sheet == sheet).cloned().collect()
    }

    /// Agrupa `count` linhas ou colunas a partir de `first`.
    pub fn group(&mut self, sheet: u32, axis: Axis, first: u32, count: u32) -> Result<(), String> {
        self.ensure_sheet_open(sheet)?;
        let rows = is_rows(axis);
        if count == 0 {
            return Err("selecione o que agrupar".into());
        }
        let last = first.saturating_add(count - 1);
        let limit = if rows { crate::engine::MAX_ROWS } else { crate::engine::MAX_COLS } as u32;
        if last >= limit {
            return Err("o intervalo passa do fim da planilha".into());
        }
        for g in self.groups.iter().filter(|g| g.sheet == sheet && g.rows == rows) {
            let disjoint = last < g.first || first > g.last;
            let inside = first >= g.first && last <= g.last;
            let around = first <= g.first && last >= g.last;
            if !(disjoint || inside || around) {
                return Err("o grupo cruza outro; escolha um intervalo que contenha o outro ou fique fora dele".into());
            }
        }
        let level = (first..=last).map(|i| self.level_at(sheet, rows, i)).max().unwrap_or(0);
        if level >= MAX_LEVEL {
            return Err(format!("no máximo {MAX_LEVEL} níveis de grupo"));
        }
        self.open_undo_step()?;
        self.groups.push(Group { sheet, rows, first, last, collapsed: false });
        self.note_state();
        Ok(())
    }

    /// Desfaz o grupo mais interno que toca a seleção.
    pub fn ungroup(&mut self, sheet: u32, axis: Axis, first: u32, count: u32) -> Result<(), String> {
        self.ensure_sheet_open(sheet)?;
        let rows = is_rows(axis);
        let last = first.saturating_add(count.max(1) - 1);
        let target = self
            .groups
            .iter()
            .enumerate()
            .filter(|(_, g)| g.sheet == sheet && g.rows == rows && g.first <= last && g.last >= first)
            .min_by_key(|(_, g)| g.last - g.first)
            .map(|(i, _)| i);
        let Some(target) = target else { return Err("não há grupo na seleção".into()) };
        let depth = self.model.undo_depth();
        let group = self.groups[target].clone();
        if group.collapsed {
            self.show_group(&group)?;
        }
        if self.model.undo_depth() == depth {
            self.open_undo_step()?;
        }
        self.groups.remove(target);
        self.model.group_undo_since(depth);
        self.note_state();
        Ok(())
    }

    /// Recolhe ou expande um grupo, achado pelos limites.
    pub fn set_group_collapsed(
        &mut self,
        sheet: u32,
        axis: Axis,
        first: u32,
        last: u32,
        collapsed: bool,
    ) -> Result<(), String> {
        self.ensure_sheet_open(sheet)?;
        let rows = is_rows(axis);
        let Some(at) =
            self.groups.iter().rposition(|g| g.sheet == sheet && g.rows == rows && g.first == first && g.last == last)
        else {
            return Err("o grupo não existe mais".into());
        };
        let depth = self.model.undo_depth();
        self.groups[at].collapsed = collapsed;
        let group = self.groups[at].clone();
        if collapsed {
            self.set_hidden(sheet, axis, first, last - first + 1, true)?;
        } else {
            self.show_group(&group)?;
        }
        if self.model.undo_depth() == depth {
            self.open_undo_step()?;
        }
        self.model.group_undo_since(depth);
        self.note_state();
        Ok(())
    }

    /// Recolhe ou expande todos os grupos da planilha.
    pub fn set_all_groups_collapsed(&mut self, sheet: u32, collapsed: bool) -> Result<(), String> {
        self.ensure_sheet_open(sheet)?;
        let all: Vec<Group> = self.groups(sheet);
        if all.is_empty() {
            return Err("não há grupos nesta planilha".into());
        }
        let depth = self.model.undo_depth();
        for g in &all {
            let axis = if g.rows { Axis::Rows } else { Axis::Cols };
            if collapsed {
                self.set_hidden(sheet, axis, g.first, g.last - g.first + 1, true)?;
            } else {
                self.set_hidden(sheet, axis, g.first, g.last - g.first + 1, false)?;
            }
        }
        for g in self.groups.iter_mut().filter(|g| g.sheet == sheet) {
            g.collapsed = collapsed;
        }
        if self.model.undo_depth() == depth {
            self.open_undo_step()?;
        }
        self.model.group_undo_since(depth);
        self.note_state();
        Ok(())
    }

    /// Reexibe o grupo, mantendo ocultos os subgrupos que continuam recolhidos.
    fn show_group(&mut self, group: &Group) -> Result<(), String> {
        let axis = if group.rows { Axis::Rows } else { Axis::Cols };
        self.set_hidden(group.sheet, axis, group.first, group.last - group.first + 1, false)?;
        let inner: Vec<Group> = self
            .groups
            .iter()
            .filter(|g| {
                g.sheet == group.sheet
                    && g.rows == group.rows
                    && g.collapsed
                    && g != &group
                    && g.first >= group.first
                    && g.last <= group.last
            })
            .cloned()
            .collect();
        for g in inner {
            self.set_hidden(g.sheet, axis, g.first, g.last - g.first + 1, true)?;
        }
        Ok(())
    }

    fn level_at(&self, sheet: u32, rows: bool, index: u32) -> u32 {
        self.groups.iter().filter(|g| g.sheet == sheet && g.rows == rows && g.first <= index && index <= g.last).count()
            as u32
    }

    pub(crate) fn follow_groups(&mut self, sheet: u32, rows: bool, index: u32, count: u32, insert: bool) {
        self.groups.retain_mut(|g| {
            if g.sheet != sheet || g.rows != rows {
                return true;
            }
            if insert {
                if index <= g.first {
                    g.first += count;
                    g.last += count;
                } else if index <= g.last {
                    g.last += count;
                }
                return true;
            }
            let end = index + count; // exclusivo
            let shift = |i: u32| if i >= end { i - count } else { i.min(index) };
            let (first, last) = (g.first, g.last);
            if first >= index && last < end {
                return false;
            }
            g.first = if first >= index && first < end { index } else { shift(first) };
            g.last = if last >= end {
                last - count
            } else if last >= index {
                index - 1
            } else {
                last
            };
            g.first <= g.last
        });
    }

    pub(crate) fn drop_groups_of(&mut self, sheet: u32) {
        self.groups.retain(|g| g.sheet != sheet);
        for g in &mut self.groups {
            if g.sheet > sheet {
                g.sheet -= 1;
            }
        }
    }

    /// Ao abrir um arquivo, um grupo está recolhido se todas as linhas dele estão ocultas.
    pub(crate) fn refresh_group_collapsed(&mut self) {
        let mut groups = std::mem::take(&mut self.groups);
        for g in &mut groups {
            let axis = if g.rows { Axis::Rows } else { Axis::Cols };
            let runs = self.hidden_runs(g.sheet, axis, g.first as i32 + 1, g.last as i32 + 1).unwrap_or_default();
            g.collapsed = runs.len() == 1 && runs[0] == (g.first as i32 + 1, g.last as i32 + 1);
        }
        self.groups = groups;
    }
}

// ---------------------------------------------------------------------------
// Gravação e leitura
// ---------------------------------------------------------------------------

fn levels(groups: &[Group], sheet: usize, rows: bool) -> BTreeMap<u32, u32> {
    let mut map = BTreeMap::new();
    for g in groups.iter().filter(|g| g.sheet as usize == sheet && g.rows == rows) {
        for i in g.first..=g.last {
            *map.entry(i).or_insert(0) += 1;
        }
    }
    map
}

fn attr_of<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let at = tag.find(&key)? + key.len();
    let end = tag[at..].find('"')?;
    Some(&tag[at..at + end])
}

fn write_rows(xml: &mut String, levels: &BTreeMap<u32, u32>) -> Option<()> {
    if levels.is_empty() {
        return Some(());
    }
    if xml.contains("<sheetData/>") {
        *xml = xml.replace("<sheetData/>", "<sheetData></sheetData>");
    }
    let open = xml.find("<sheetData")?;
    let body_start = open + xml[open..].find('>')? + 1;
    let body_end = xml.find("</sheetData>")?;
    // (posição, linha, texto a inserir)
    let mut inserts: Vec<(usize, u32, String)> = Vec::new();
    let mut existing: Vec<(u32, usize)> = Vec::new();
    let mut from = body_start;
    while let Some(found) = xml[from..body_end].find("<row ") {
        let start = from + found;
        let tag_end = start + xml[start..].find('>')?;
        let r: u32 = attr_of(&xml[start..=tag_end], "r")?.parse().ok()?;
        existing.push((r, start));
        from = tag_end;
    }
    for (&index, &level) in levels {
        let r = index + 1;
        if let Some(&(_, start)) = existing.iter().find(|(row, _)| *row == r) {
            inserts.push((start + 4, r, format!(" outlineLevel=\"{level}\"")));
        } else {
            let pos = existing.iter().find(|(row, _)| *row > r).map_or(body_end, |(_, s)| *s);
            inserts.push((pos, r, format!("<row r=\"{r}\" outlineLevel=\"{level}\"/>")));
        }
    }
    inserts.sort_by_key(|(pos, r, _)| (*pos, *r));
    for (pos, _, text) in inserts.into_iter().rev() {
        xml.insert_str(pos, &text);
    }
    Some(())
}

fn write_cols(xml: &mut String, levels: &BTreeMap<u32, u32>) -> Option<()> {
    if levels.is_empty() {
        return Some(());
    }
    // Colunas já descritas: (min, max, demais atributos), em base 1.
    let mut old: Vec<(u32, u32, String)> = Vec::new();
    let region = xml.find("<cols>").and_then(|s| xml.find("</cols>").map(|e| (s, e + "</cols>".len())));
    if let Some((s, e)) = region {
        let mut from = s;
        while let Some(found) = xml[from..e].find("<col ") {
            let start = from + found;
            let end = start + xml[start..].find("/>")? + 2;
            let tag = &xml[start..end];
            let min: u32 = attr_of(tag, "min")?.parse().ok()?;
            let max: u32 = attr_of(tag, "max")?.parse().ok()?;
            let rest: Vec<&str> = tag
                .trim_start_matches("<col")
                .trim_end_matches("/>")
                .split_whitespace()
                .filter(|a| !a.starts_with("min=") && !a.starts_with("max=") && !a.starts_with("outlineLevel="))
                .collect();
            old.push((min, max, rest.join(" ")));
            from = end;
        }
    }
    let level_of = |c: u32| levels.get(&(c - 1)).copied().unwrap_or(0);
    let mut out: Vec<(u32, u32, String, u32)> = Vec::new();
    for (min, max, rest) in &old {
        let mut start = *min;
        for c in *min..=*max {
            if c == *max || level_of(c + 1) != level_of(c) {
                out.push((start, c, rest.clone(), level_of(c)));
                start = c + 1;
            }
        }
    }
    let covered = |c: u32| old.iter().any(|(min, max, _)| *min <= c && c <= *max);
    let mut run: Option<(u32, u32, u32)> = None;
    for (&index, &level) in levels {
        let c = index + 1;
        if covered(c) {
            continue;
        }
        match &mut run {
            Some((_, end, l)) if *end + 1 == c && *l == level => *end = c,
            _ => {
                if let Some((s, e, l)) = run.take() {
                    out.push((s, e, "width=\"9.140625\"".into(), l));
                }
                run = Some((c, c, level));
            }
        }
    }
    if let Some((s, e, l)) = run {
        out.push((s, e, "width=\"9.140625\"".into(), l));
    }
    out.sort_by_key(|(min, ..)| *min);
    let body: String = out
        .iter()
        .map(|(min, max, rest, level)| {
            let level = if *level > 0 { format!(" outlineLevel=\"{level}\"") } else { String::new() };
            let rest = if rest.is_empty() { String::new() } else { format!(" {rest}") };
            format!("<col min=\"{min}\" max=\"{max}\"{rest}{level}/>")
        })
        .collect();
    let block = format!("<cols>{body}</cols>");
    match region {
        Some((s, e)) => xml.replace_range(s..e, &block),
        None => {
            let at = xml.find("<sheetData")?;
            xml.insert_str(at, &block);
        }
    }
    Some(())
}

pub fn write_into(xlsx: Vec<u8>, sheet_names: &[String], groups: &[Group]) -> Result<Vec<u8>, String> {
    if groups.is_empty() {
        return Ok(xlsx);
    }
    let mut parts = package::read_parts(&xlsx)?;
    for (index, part) in package::sheet_parts(&xlsx, sheet_names) {
        if !groups.iter().any(|g| g.sheet as usize == index) {
            continue;
        }
        let mut xml = package::take_text(&mut parts, &part).ok_or("planilha não encontrada no arquivo")?;
        write_cols(&mut xml, &levels(groups, index, false)).ok_or("não foi possível gravar os grupos de colunas")?;
        write_rows(&mut xml, &levels(groups, index, true)).ok_or("não foi possível gravar os grupos de linhas")?;
        parts.push((part, xml.into_bytes()));
    }
    package::write_parts(parts)
}

pub fn read_from(xlsx: &[u8], sheet_names: &[String]) -> Vec<Group> {
    let Ok(parts) = package::read_parts(xlsx) else { return Vec::new() };
    let mut found = Vec::new();
    for (index, part) in package::sheet_parts(xlsx, sheet_names) {
        let Some(root) = parts.iter().find(|(name, _)| *name == part).and_then(|(_, bytes)| parse_xml(bytes)) else {
            continue;
        };
        for rows in [true, false] {
            let mut list = Vec::new();
            root.all(if rows { "row" } else { "col" }, &mut list);
            let mut map: BTreeMap<u32, u32> = BTreeMap::new();
            for node in list {
                let Some(level) = node.attr("outlineLevel").and_then(|v| v.parse::<u32>().ok()).filter(|l| *l > 0)
                else {
                    continue;
                };
                let (min, max) = if rows {
                    let Some(r) = node.attr("r").and_then(|v| v.parse::<u32>().ok()) else { continue };
                    (r, r)
                } else {
                    let (Some(a), Some(b)) = (
                        node.attr("min").and_then(|v| v.parse::<u32>().ok()),
                        node.attr("max").and_then(|v| v.parse::<u32>().ok()),
                    ) else {
                        continue;
                    };
                    (a, b.min(a + 20_000))
                };
                for i in min..=max {
                    map.insert(i - 1, level);
                }
            }
            let top = map.values().copied().max().unwrap_or(0);
            for level in 1..=top {
                let mut run: Option<(u32, u32)> = None;
                for (&i, &l) in &map {
                    if l < level {
                        continue;
                    }
                    match &mut run {
                        Some((_, end)) if *end + 1 == i => *end = i,
                        _ => {
                            if let Some((first, last)) = run.take() {
                                found.push(Group { sheet: index as u32, rows, first, last, collapsed: false });
                            }
                            run = Some((i, i));
                        }
                    }
                }
                if let Some((first, last)) = run {
                    found.push(Group { sheet: index as u32, rows, first, last, collapsed: false });
                }
            }
        }
    }
    found
}
