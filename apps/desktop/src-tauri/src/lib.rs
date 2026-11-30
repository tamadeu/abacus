//! Casca desktop do Abacus: guarda a pasta de trabalho aberta e expõe o
//! motor de planilhas para a interface por meio de comandos do Tauri.

mod analysis;
mod chart_trend;
mod charts;
mod clipboard_html;
mod conditional;
mod engine;
mod groups;
mod html_paste;
mod links;
mod names;
mod notes;
mod objects;
mod package;
mod pivot;
mod pivot_sheet;
mod pivot_xlsx;
mod print;
mod protection;
mod scenarios;
mod sparkline;
mod special;
mod validation;

use std::path::PathBuf;
use std::sync::Mutex;

use charts::{Chart, ChartKind};
use conditional::CondRule;
use engine::{
    Axis, BorderKind, CellPos, ChartView, Direction, Engine, FillAxis, FilterOptions, PaintStyle, Range, SheetInfo,
    Stats, Structure, StyleProperty, TableStyle, View,
};
use pivot::Pivot;
use tauri::{AppHandle, State};
use tauri_plugin_clipboard_manager::ClipboardExt;
use validation::Validation;

/// Pasta de trabalho aberta na janela.
struct AppState {
    engine: Mutex<Engine>,
    /// O arquivo que a linha de comando mandou abrir, até a interface perguntar por ele.
    startup: Mutex<Option<String>>,
}

impl AppState {
    fn with<T>(&self, action: impl FnOnce(&mut Engine) -> Result<T, String>) -> Result<T, String> {
        let mut engine = self.engine.lock().map_err(|e| e.to_string())?;
        action(&mut engine)
    }
}

/// Confere se o caminho termina na extensão pedida.
fn path_with_extension(path: String, extension: &str, message: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(path);
    if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case(extension)) { Ok(path) } else { Err(message.into()) }
}

/// Confere se o caminho termina em `.xlsx`, o único formato em que se salva a pasta.
fn xlsx_path(path: String) -> Result<PathBuf, String> {
    path_with_extension(path, "xlsx", "o Abacus só salva a pasta de trabalho em arquivos .xlsx")
}

/// Grava o conteúdo de uma célula. Texto vazio apaga a célula.
#[tauri::command]
fn set_cell(
    state: State<'_, AppState>,
    sheet: u32,
    col: u32,
    row: u32,
    input: String,
    confirmed: Option<bool>,
) -> Result<(), String> {
    state.with(|engine| engine.set_cell_confirmed(sheet, col, row, &input, confirmed.unwrap_or(false)))
}

/// Devolve o que cabe numa tela de `width` por `height` pixels a partir da
/// célula dada.
#[tauri::command]
fn get_view(
    state: State<'_, AppState>,
    sheet: u32,
    first_col: u32,
    first_row: u32,
    width: f64,
    height: f64,
) -> Result<View, String> {
    state.with(|engine| engine.view(sheet, first_col, first_row, width, height))
}

/// Altera uma propriedade de estilo nas células do intervalo.
#[tauri::command]
fn format_cells(
    state: State<'_, AppState>,
    sheet: u32,
    range: Range,
    property: StyleProperty,
    value: String,
) -> Result<(), String> {
    state.with(|engine| engine.format(sheet, range, property, &value))
}

/// Aplica o estilo de uma célula ao intervalo, num passo só do desfazer.
#[tauri::command]
fn paint_cells(state: State<'_, AppState>, sheet: u32, range: Range, style: PaintStyle) -> Result<(), String> {
    state.with(|engine| engine.paint(sheet, range, &style))
}

/// Formata o intervalo como tabela (cabeçalho e linhas alternadas).
#[tauri::command]
fn format_as_table(state: State<'_, AppState>, sheet: u32, range: Range, style: TableStyle) -> Result<(), String> {
    state.with(|engine| engine.format_as_table(sheet, range, &style))
}

/// Apaga o conteúdo das células do intervalo, mantendo o estilo.
#[tauri::command]
fn clear_cells(state: State<'_, AppState>, sheet: u32, range: Range) -> Result<(), String> {
    state.with(|engine| engine.clear(sheet, range))
}

/// Mescla o intervalo numa célula só, centralizada.
#[tauri::command]
fn merge_cells(state: State<'_, AppState>, sheet: u32, range: Range) -> Result<(), String> {
    state.with(|engine| engine.merge(sheet, range))
}

/// Desfaz as áreas mescladas que tocam o intervalo.
#[tauri::command]
fn unmerge_cells(state: State<'_, AppState>, sheet: u32, range: Range) -> Result<(), String> {
    state.with(|engine| engine.unmerge(sheet, range))
}

/// Desenha (ou remove) bordas no intervalo.
#[tauri::command]
fn set_border(state: State<'_, AppState>, sheet: u32, range: Range, kind: BorderKind) -> Result<(), String> {
    state.with(|engine| engine.set_border(sheet, range, kind))
}

/// Insere ou exclui `count` linhas ou colunas a partir de `index`.
#[tauri::command]
fn change_structure(
    state: State<'_, AppState>,
    sheet: u32,
    change: Structure,
    index: u32,
    count: u32,
) -> Result<(), String> {
    state.with(|engine| engine.change_structure(sheet, change, index, count))
}

/// Congela as primeiras colunas e linhas da planilha; zero descongela.
#[tauri::command]
fn set_frozen(state: State<'_, AppState>, sheet: u32, cols: u32, rows: u32) -> Result<(), String> {
    state.with(|engine| engine.set_frozen(sheet, cols, rows))
}

/// Oculta ou reexibe linhas ou colunas.
#[tauri::command]
fn set_hidden(
    state: State<'_, AppState>,
    sheet: u32,
    axis: Axis,
    first: u32,
    count: u32,
    hidden: bool,
) -> Result<(), String> {
    state.with(|engine| engine.set_hidden(sheet, axis, first, count, hidden))
}

/// Células da planilha que contêm o texto.
#[tauri::command]
fn find_cells(state: State<'_, AppState>, sheet: u32, query: String) -> Result<Vec<CellPos>, String> {
    state.with(|engine| engine.find(sheet, &query))
}

/// Células de um tipo (fórmulas, vazias, erros…) na seleção ou na planilha.
#[tauri::command]
fn find_special(
    state: State<'_, AppState>,
    sheet: u32,
    range: Range,
    kind: special::Special,
) -> Result<Vec<CellPos>, String> {
    state.with(|engine| engine.find_special(sheet, range, kind))
}

/// Cenários da planilha.
#[tauri::command]
fn get_scenarios(state: State<'_, AppState>, sheet: u32) -> Result<Vec<scenarios::Scenario>, String> {
    state.with(|engine| Ok(engine.scenarios(sheet)))
}

/// Guarda os valores de agora das células como um cenário.
#[tauri::command]
fn save_scenario(
    state: State<'_, AppState>,
    sheet: u32,
    name: String,
    cells: Vec<(u32, u32)>,
    comment: String,
) -> Result<(), String> {
    state.with(|engine| engine.save_scenario(sheet, &name, &cells, &comment))
}

/// Aplica um cenário; devolve quantas células mudou.
#[tauri::command]
fn apply_scenario(state: State<'_, AppState>, sheet: u32, name: String) -> Result<usize, String> {
    state.with(|engine| engine.apply_scenario(sheet, &name))
}

/// Apaga um cenário.
#[tauri::command]
fn delete_scenario(state: State<'_, AppState>, sheet: u32, name: String) -> Result<(), String> {
    state.with(|engine| engine.delete_scenario(sheet, &name))
}

/// O que a fórmula de uma célula usa.
#[tauri::command]
fn get_precedents(
    state: State<'_, AppState>,
    sheet: u32,
    col: u32,
    row: u32,
) -> Result<Vec<analysis::RefRange>, String> {
    state.with(|engine| engine.precedents(sheet, col, row))
}

/// As células cujas fórmulas usam esta.
#[tauri::command]
fn get_dependents(
    state: State<'_, AppState>,
    sheet: u32,
    col: u32,
    row: u32,
) -> Result<Vec<analysis::RefRange>, String> {
    state.with(|engine| engine.dependents(sheet, col, row))
}

/// Atingir meta: acha o valor da célula `changing` que leva `target` até `goal`.
#[tauri::command]
fn goal_seek(
    state: State<'_, AppState>,
    sheet: u32,
    target: (u32, u32),
    goal: f64,
    changing: (u32, u32),
) -> Result<analysis::GoalResult, String> {
    state.with(|engine| engine.goal_seek(sheet, target, goal, changing))
}

/// Tabela de dados: refaz uma fórmula para vários valores de uma ou duas entradas.
#[tauri::command]
fn data_table(
    state: State<'_, AppState>,
    sheet: u32,
    range: Range,
    row_input: Option<(u32, u32)>,
    col_input: Option<(u32, u32)>,
) -> Result<Range, String> {
    state.with(|engine| engine.data_table(sheet, range, row_input, col_input))
}

/// Imagens e formas da planilha.
#[tauri::command]
fn get_objects(state: State<'_, AppState>, sheet: u32) -> Result<Vec<objects::ObjectView>, String> {
    state.with(|engine| Ok(engine.objects(sheet)))
}

/// A imagem de um objeto, como endereço de dados.
#[tauri::command]
fn get_object_image(state: State<'_, AppState>, id: u32) -> Result<String, String> {
    state.with(|engine| engine.object_image(id))
}

/// Insere uma imagem; `data` é o arquivo em base64.
#[tauri::command]
fn add_picture(
    state: State<'_, AppState>,
    sheet: u32,
    col: u32,
    row: u32,
    data: String,
    width: f64,
    height: f64,
) -> Result<objects::ObjectView, String> {
    use base64::Engine as _;
    let bytes =
        base64::engine::general_purpose::STANDARD.decode(data.trim()).map_err(|_| "imagem inválida".to_string())?;
    state.with(|engine| engine.add_picture(sheet, col, row, bytes, width, height))
}

/// Insere uma forma.
#[tauri::command]
fn add_shape(
    state: State<'_, AppState>,
    sheet: u32,
    col: u32,
    row: u32,
    shape: objects::ShapeKind,
) -> Result<objects::ObjectView, String> {
    state.with(|engine| engine.add_shape(sheet, col, row, shape))
}

/// Move, redimensiona ou formata um objeto.
#[tauri::command]
fn update_object(state: State<'_, AppState>, edit: objects::ObjectEdit) -> Result<(), String> {
    state.with(|engine| engine.update_object(edit))
}

/// Apaga um objeto.
#[tauri::command]
fn delete_object(state: State<'_, AppState>, id: u32) -> Result<(), String> {
    state.with(|engine| engine.delete_object(id))
}

/// Minigráficos da planilha, com os valores que mostram.
#[tauri::command]
fn get_sparklines(state: State<'_, AppState>, sheet: u32) -> Result<Vec<sparkline::SparkView>, String> {
    state.with(|engine| Ok(engine.sparklines(sheet)))
}

/// Cria minigráficos; devolve quantos.
#[tauri::command]
fn add_sparklines(
    state: State<'_, AppState>,
    sheet: u32,
    data: Range,
    location: Range,
    kind: sparkline::SparkKind,
    color: String,
) -> Result<usize, String> {
    state.with(|engine| engine.add_sparklines(sheet, data, location, kind, &color))
}

/// Apaga os minigráficos das células; devolve quantos.
#[tauri::command]
fn remove_sparklines(state: State<'_, AppState>, sheet: u32, range: Range) -> Result<usize, String> {
    state.with(|engine| engine.remove_sparklines(sheet, range))
}

/// Notas da planilha.
#[tauri::command]
fn get_notes(state: State<'_, AppState>, sheet: u32) -> Result<Vec<notes::Note>, String> {
    state.with(|engine| Ok(engine.notes(sheet)))
}

/// Cria, troca ou (texto vazio) apaga a nota de uma célula.
#[tauri::command]
fn set_note(state: State<'_, AppState>, sheet: u32, col: u32, row: u32, text: String) -> Result<(), String> {
    state.with(|engine| engine.set_note(sheet, col, row, &text))
}

/// Hiperlinks da planilha.
#[tauri::command]
fn get_links(state: State<'_, AppState>, sheet: u32) -> Result<Vec<links::CellLink>, String> {
    state.with(|engine| engine.links(sheet))
}

/// Liga uma célula a um endereço; `label` troca o texto dela.
#[tauri::command]
fn set_link(
    state: State<'_, AppState>,
    sheet: u32,
    col: u32,
    row: u32,
    link: links::CellLink,
    label: Option<String>,
) -> Result<(), String> {
    state.with(|engine| engine.set_link(sheet, col, row, &link, label.as_deref()))
}

/// Tira o link de uma célula, mantendo o texto.
#[tauri::command]
fn remove_link(state: State<'_, AppState>, sheet: u32, col: u32, row: u32) -> Result<(), String> {
    state.with(|engine| engine.remove_link(sheet, col, row))
}

/// Abre o endereço de um link no sistema.
#[tauri::command]
fn open_link(target: String) -> Result<(), String> {
    links::open_target(&target)
}

/// Troca o texto procurado numa célula. Devolve se havia o que trocar.
#[tauri::command]
fn replace_cell(
    state: State<'_, AppState>,
    sheet: u32,
    col: u32,
    row: u32,
    query: String,
    replacement: String,
) -> Result<bool, String> {
    state.with(|engine| engine.replace(sheet, col, row, &query, &replacement))
}

/// Troca o texto na planilha inteira. Devolve quantas células mudaram.
#[tauri::command]
fn replace_all(state: State<'_, AppState>, sheet: u32, query: String, replacement: String) -> Result<u32, String> {
    state.with(|engine| engine.replace_all(sheet, &query, &replacement))
}

/// Classifica as linhas da seleção (ou da tabela em volta de uma célula) por uma coluna.
#[tauri::command]
fn sort_cells(
    state: State<'_, AppState>,
    sheet: u32,
    range: Range,
    key_col: u32,
    descending: bool,
) -> Result<Range, String> {
    state.with(|engine| engine.sort(sheet, range, key_col, descending))
}

/// Valores que dá para filtrar na coluna da célula.
#[tauri::command]
fn filter_options(state: State<'_, AppState>, sheet: u32, col: u32, row: u32) -> Result<FilterOptions, String> {
    state.with(|engine| engine.filter_options(sheet, col, row))
}

/// Mostra só as linhas com os valores escolhidos. Devolve quantas ficaram ocultas.
#[tauri::command]
fn apply_filter(
    state: State<'_, AppState>,
    sheet: u32,
    range: Range,
    col: u32,
    allowed: Vec<String>,
) -> Result<u32, String> {
    state.with(|engine| engine.apply_filter(sheet, range, col, &allowed))
}

/// Preenche a partir do intervalo até a linha ou coluna `to`, como ao
/// arrastar a alça da seleção.
#[tauri::command]
fn fill_cells(state: State<'_, AppState>, sheet: u32, range: Range, axis: FillAxis, to: u32) -> Result<(), String> {
    state.with(|engine| engine.fill(sheet, range, axis, to))
}

/// Copia (ou recorta) o intervalo para a área de transferência do sistema.
#[tauri::command]
fn copy_cells(app: AppHandle, state: State<'_, AppState>, sheet: u32, range: Range, cut: bool) -> Result<(), String> {
    let (text, html) = state.with(|engine| Ok((engine.copy(sheet, range, cut)?, engine.copy_html(sheet, range)?)))?;
    let failed =
        |e: tauri_plugin_clipboard_manager::Error| format!("não foi possível gravar na área de transferência: {e}");
    // Com HTML, outros programas colam com a formatação; o texto continua sendo
    // o que o Abacus usa para reconhecer a própria cópia.
    match html {
        Some(html) => app.clipboard().write_html(html, Some(text)),
        None => app.clipboard().write_text(text),
    }
    .map_err(failed)
}

/// Cola a área de transferência do sistema a partir da célula dada e devolve
/// o intervalo preenchido, ou `None` se não havia o que colar.
#[tauri::command]
fn paste_cells(
    app: AppHandle,
    state: State<'_, AppState>,
    sheet: u32,
    col: u32,
    row: u32,
) -> Result<Option<Range>, String> {
    // A leitura falha quando a área de transferência está vazia ou guarda
    // algo que não é texto, como uma imagem; nos dois casos não há o que colar.
    let text = app.clipboard().read_text().unwrap_or_default();
    // Tabelas copiadas de outros programas trazem a formatação em HTML.
    let html = arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get().html()).ok();
    state.with(|engine| engine.paste(sheet, col, row, &text, html.as_deref()))
}

#[tauri::command]
fn get_sheets(state: State<'_, AppState>) -> Result<Vec<SheetInfo>, String> {
    state.with(|engine| Ok(engine.sheets()))
}

/// Cria uma planilha vazia e devolve o índice dela.
#[tauri::command]
fn add_sheet(state: State<'_, AppState>) -> Result<u32, String> {
    state.with(Engine::add_sheet)
}

#[tauri::command]
fn rename_sheet(state: State<'_, AppState>, sheet: u32, name: String) -> Result<(), String> {
    state.with(|engine| engine.rename_sheet(sheet, &name))
}

#[tauri::command]
fn set_sheet_color(state: State<'_, AppState>, sheet: u32, color: String) -> Result<(), String> {
    state.with(|engine| engine.set_sheet_color(sheet, &color))
}

#[tauri::command]
fn hide_sheet(state: State<'_, AppState>, sheet: u32) -> Result<(), String> {
    state.with(|engine| engine.hide_sheet(sheet))
}

#[tauri::command]
fn unhide_sheet(state: State<'_, AppState>, sheet: u32) -> Result<(), String> {
    state.with(|engine| engine.unhide_sheet(sheet))
}

#[tauri::command]
fn hidden_sheets(state: State<'_, AppState>) -> Result<Vec<SheetInfo>, String> {
    state.with(|engine| Ok(engine.hidden_sheets()))
}

#[tauri::command]
fn get_groups(state: State<'_, AppState>, sheet: u32) -> Result<Vec<groups::Group>, String> {
    state.with(|engine| Ok(engine.groups(sheet)))
}

#[tauri::command]
fn group_cells(state: State<'_, AppState>, sheet: u32, axis: Axis, first: u32, count: u32) -> Result<(), String> {
    state.with(|engine| engine.group(sheet, axis, first, count))
}

#[tauri::command]
fn ungroup_cells(state: State<'_, AppState>, sheet: u32, axis: Axis, first: u32, count: u32) -> Result<(), String> {
    state.with(|engine| engine.ungroup(sheet, axis, first, count))
}

#[tauri::command]
fn collapse_group(
    state: State<'_, AppState>,
    sheet: u32,
    axis: Axis,
    first: u32,
    last: u32,
    collapsed: bool,
) -> Result<(), String> {
    state.with(|engine| engine.set_group_collapsed(sheet, axis, first, last, collapsed))
}

#[tauri::command]
fn collapse_all_groups(state: State<'_, AppState>, sheet: u32, collapsed: bool) -> Result<(), String> {
    state.with(|engine| engine.set_all_groups_collapsed(sheet, collapsed))
}

#[tauri::command]
fn delete_sheet(state: State<'_, AppState>, sheet: u32) -> Result<(), String> {
    state.with(|engine| engine.delete_sheet(sheet))
}

/// Define a largura de uma coluna, em pixels.
#[tauri::command]
fn set_col_width(state: State<'_, AppState>, sheet: u32, col: u32, width: f64) -> Result<(), String> {
    state.with(|engine| engine.set_col_width(sheet, col, width))
}

/// Define a altura de uma linha, em pixels.
#[tauri::command]
fn set_row_height(state: State<'_, AppState>, sheet: u32, row: u32, height: f64) -> Result<(), String> {
    state.with(|engine| engine.set_row_height(sheet, row, height))
}

#[tauri::command]
fn undo(state: State<'_, AppState>) -> Result<(), String> {
    state.with(Engine::undo)
}

#[tauri::command]
fn redo(state: State<'_, AppState>) -> Result<(), String> {
    state.with(Engine::redo)
}

/// Troca a pasta de trabalho aberta pelo conteúdo de um arquivo `.xlsx`.
/// Se o arquivo não puder ser lido, a pasta atual continua aberta.
#[tauri::command]
fn open_file(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    let opened = match path.extension().and_then(|ext| ext.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("xlsx") => Engine::open(&path)?,
        Some("csv") => Engine::from_csv(&path)?,
        _ => return Err("o Abacus só abre arquivos .xlsx e .csv".into()),
    };
    state.with(|engine| {
        *engine = opened;
        Ok(())
    })
}

/// O arquivo aberto na partida (`abacus arquivo.xlsx`), uma vez só.
#[tauri::command]
fn startup_file(state: State<'_, AppState>) -> Option<String> {
    state.startup.lock().ok().and_then(|mut path| path.take())
}

/// Grava um gráfico exportado, como imagem PNG ou como PDF.
#[tauri::command]
fn write_image(path: String, bytes: Vec<u8>) -> Result<(), String> {
    const PNG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let lower = path.to_lowercase();
    let valid = (lower.ends_with(".png") && bytes.starts_with(&PNG))
        || (lower.ends_with(".pdf") && bytes.starts_with(b"%PDF-"));
    if !valid {
        return Err("só dá para gravar imagens PNG ou arquivos PDF".into());
    }
    std::fs::write(&path, bytes).map_err(|e| format!("não foi possível gravar {path}: {e}"))
}

/// Grava uma planilha como CSV, sem alterar a pasta aberta.
#[tauri::command]
fn export_csv(state: State<'_, AppState>, sheet: u32, path: String) -> Result<(), String> {
    let path = path_with_extension(path, "csv", "o arquivo precisa terminar em .csv")?;
    state.with(|engine| engine.save_csv(sheet, &path))
}

/// Abre numa planilha nova os registros por trás de uma célula da tabela dinâmica.
#[tauri::command]
fn paste_special(
    state: State<'_, AppState>,
    sheet: u32,
    col: u32,
    row: u32,
    options: special::PasteSpecial,
) -> Result<Range, String> {
    state.with(|engine| engine.paste_special(sheet, col, row, options))
}

#[tauri::command]
fn text_to_columns(
    state: State<'_, AppState>,
    sheet: u32,
    range: Range,
    split: special::Split,
) -> Result<Range, String> {
    state.with(|engine| engine.text_to_columns(sheet, range, &split))
}

#[tauri::command]
fn remove_duplicates(
    state: State<'_, AppState>,
    sheet: u32,
    range: Range,
    columns: Vec<u32>,
    has_header: bool,
) -> Result<(u32, u32), String> {
    state.with(|engine| engine.remove_duplicates(sheet, range, &columns, has_header))
}

#[tauri::command]
fn pivot_marks(state: State<'_, AppState>, sheet: u32) -> Result<Vec<pivot_sheet::PivotMark>, String> {
    state.with(|engine| Ok(engine.pivot_marks(sheet)))
}

#[tauri::command]
fn pivot_toggle(
    state: State<'_, AppState>,
    id: u32,
    axis: String,
    key: Vec<String>,
    collapsed: bool,
) -> Result<Pivot, String> {
    state.with(|engine| engine.pivot_toggle(id, &axis, key, collapsed))
}

#[tauri::command]
fn pivot_fold_all(state: State<'_, AppState>, id: u32, axis: String, collapse: bool) -> Result<Pivot, String> {
    state.with(|engine| engine.pivot_fold_all(id, &axis, collapse))
}

#[tauri::command]
fn pivot_detail(state: State<'_, AppState>, id: u32, row: u32, col: u32) -> Result<u32, String> {
    state.with(|engine| engine.pivot_detail(id, row, col))
}

/// A proteção de uma planilha.
#[tauri::command]
fn get_protection(state: State<'_, AppState>, sheet: u32) -> Result<protection::ProtectionView, String> {
    state.with(|engine| Ok(engine.protection(sheet)))
}

/// Protege ou desprotege uma planilha.
#[tauri::command]
fn set_protected(state: State<'_, AppState>, sheet: u32, protected: bool) -> Result<(), String> {
    state.with(|engine| {
        engine.set_sheet_protected(sheet, protected);
        Ok(())
    })
}

/// Bloqueia ou desbloqueia as células de um intervalo.
#[tauri::command]
fn set_unlocked(state: State<'_, AppState>, sheet: u32, range: Range, unlocked: bool) -> Result<(), String> {
    state.with(|engine| engine.set_range_unlocked(sheet, range, unlocked))
}

/// Os nomes definidos da pasta.
#[tauri::command]
fn list_names(state: State<'_, AppState>) -> Result<Vec<names::DefinedName>, String> {
    state.with(|engine| Ok(engine.defined_names()))
}

/// Define (ou redefine) um nome.
#[tauri::command]
fn define_name(state: State<'_, AppState>, name: String, formula: String, scope: Option<u32>) -> Result<(), String> {
    state.with(|engine| engine.define_name(&name, &formula, scope))
}

/// Define um nome para um intervalo.
#[tauri::command]
fn define_name_for_range(
    state: State<'_, AppState>,
    name: String,
    sheet: u32,
    range: Range,
    scope: Option<u32>,
) -> Result<(), String> {
    state.with(|engine| engine.define_name_for_range(&name, sheet, range, scope))
}

/// Remove um nome.
#[tauri::command]
fn delete_name(state: State<'_, AppState>, name: String, scope: Option<u32>) -> Result<(), String> {
    state.with(|engine| engine.delete_name(&name, scope))
}

/// A configuração de página de uma planilha.
#[tauri::command]
fn get_page_setup(state: State<'_, AppState>, sheet: u32) -> Result<print::PageSetup, String> {
    state.with(|engine| Ok(engine.page_setup(sheet)))
}

/// Define a configuração de página de uma planilha.
#[tauri::command]
fn set_page_setup(state: State<'_, AppState>, sheet: u32, setup: print::PageSetup) -> Result<(), String> {
    state.with(|engine| engine.set_page_setup(sheet, setup))
}

/// Grava a planilha, paginada como sairia na impressora, em PDF.
#[tauri::command]
fn export_pdf(state: State<'_, AppState>, sheet: u32, path: String) -> Result<(), String> {
    let path = path_with_extension(path, "pdf", "o arquivo precisa terminar em .pdf")?;
    let pdf = state.with(|engine| engine.print_pdf(sheet))?;
    std::fs::write(path, pdf).map_err(|e| format!("não foi possível gravar o arquivo: {e}"))
}

/// Regras de formatação condicional de uma planilha.
#[tauri::command]
fn list_cond_rules(state: State<'_, AppState>, sheet: u32) -> Result<Vec<CondRule>, String> {
    state.with(|engine| engine.cond_rules(sheet))
}

/// Cria uma regra de formatação condicional.
#[tauri::command]
fn add_cond_rule(state: State<'_, AppState>, sheet: u32, rule: CondRule) -> Result<(), String> {
    state.with(|engine| engine.add_cond_rule(sheet, rule))
}

/// Troca uma regra de formatação condicional.
#[tauri::command]
fn update_cond_rule(state: State<'_, AppState>, sheet: u32, rule: CondRule) -> Result<(), String> {
    state.with(|engine| engine.update_cond_rule(sheet, rule))
}

/// Apaga uma regra de formatação condicional.
#[tauri::command]
fn delete_cond_rule(state: State<'_, AppState>, sheet: u32, index: u32) -> Result<(), String> {
    state.with(|engine| engine.delete_cond_rule(sheet, index))
}

/// Regras de validação de dados de uma planilha.
#[tauri::command]
fn list_validations(state: State<'_, AppState>, sheet: u32) -> Result<Vec<Validation>, String> {
    state.with(|engine| Ok(engine.validations(sheet)))
}

/// Cria uma regra de validação de dados.
#[tauri::command]
fn add_validation(state: State<'_, AppState>, sheet: u32, rule: Validation) -> Result<Validation, String> {
    state.with(|engine| engine.add_validation(sheet, rule))
}

/// Troca uma regra de validação de dados.
#[tauri::command]
fn update_validation(state: State<'_, AppState>, sheet: u32, rule: Validation) -> Result<Validation, String> {
    state.with(|engine| engine.update_validation(sheet, rule))
}

/// Apaga uma regra de validação de dados.
#[tauri::command]
fn delete_validation(state: State<'_, AppState>, id: u32) -> Result<(), String> {
    state.with(|engine| engine.delete_validation(id))
}

/// Itens da lista suspensa de uma célula, se ela tiver uma.
#[tauri::command]
fn list_options(state: State<'_, AppState>, sheet: u32, col: u32, row: u32) -> Result<Option<Vec<String>>, String> {
    state.with(|engine| engine.list_options(sheet, col, row))
}

/// Tabelas dinâmicas que aparecem numa planilha.
#[tauri::command]
fn list_pivots(state: State<'_, AppState>, sheet: u32) -> Result<Vec<Pivot>, String> {
    state.with(|engine| Ok(engine.pivots(sheet)))
}

/// Nomes dos campos de uma origem de dados.
#[tauri::command]
fn pivot_fields(state: State<'_, AppState>, sheet: u32, source: String) -> Result<Vec<String>, String> {
    state.with(|engine| engine.pivot_fields(sheet, &source))
}

/// Itens de um campo, para escolher o que filtrar.
#[tauri::command]
fn pivot_items(
    state: State<'_, AppState>,
    sheet: u32,
    source: String,
    field: pivot::Field,
) -> Result<Vec<String>, String> {
    state.with(|engine| engine.pivot_items(sheet, &source, field))
}

/// Cria uma tabela dinâmica.
#[tauri::command]
fn add_pivot(state: State<'_, AppState>, pivot: Pivot) -> Result<Pivot, String> {
    state.with(|engine| engine.add_pivot(pivot))
}

/// Troca a definição de uma tabela dinâmica e a redesenha.
#[tauri::command]
fn update_pivot(state: State<'_, AppState>, pivot: Pivot) -> Result<Pivot, String> {
    state.with(|engine| engine.update_pivot(pivot))
}

/// Lê a origem de novo e redesenha a tabela dinâmica.
#[tauri::command]
fn refresh_pivot(state: State<'_, AppState>, id: u32) -> Result<Pivot, String> {
    state.with(|engine| engine.refresh_pivot(id))
}

/// Atualiza todas as tabelas dinâmicas.
#[tauri::command]
fn refresh_all_pivots(state: State<'_, AppState>) -> Result<u32, String> {
    state.with(|engine| engine.refresh_all_pivots())
}

/// Apaga a definição de uma tabela dinâmica (e a grade, se `clear`).
#[tauri::command]
fn delete_pivot(state: State<'_, AppState>, id: u32, clear: bool) -> Result<(), String> {
    state.with(|engine| engine.delete_pivot(id, clear))
}

/// O bloco de dados contínuo em volta de uma célula.
#[tauri::command]
fn data_region(state: State<'_, AppState>, sheet: u32, col: u32, row: u32) -> Result<Range, String> {
    state.with(|engine| engine.data_region(sheet, col, row))
}

/// Gráficos de uma planilha, com os dados que mostram.
#[tauri::command]
fn list_charts(state: State<'_, AppState>, sheet: u32) -> Result<Vec<ChartView>, String> {
    state.with(|engine| Ok(engine.charts(sheet)))
}

/// Cria um gráfico com os dados do intervalo.
#[tauri::command]
fn add_pivot_chart(state: State<'_, AppState>, id: u32, kind: ChartKind) -> Result<ChartView, String> {
    state.with(|engine| engine.add_pivot_chart(id, kind))
}

#[tauri::command]
fn add_chart(state: State<'_, AppState>, sheet: u32, kind: ChartKind, range: Range) -> Result<ChartView, String> {
    state.with(|engine| engine.add_chart(sheet, kind, range))
}

/// Grava o novo estado de um gráfico.
#[tauri::command]
fn update_chart(state: State<'_, AppState>, chart: Chart) -> Result<ChartView, String> {
    state.with(|engine| engine.update_chart(chart))
}

/// Apaga um gráfico.
#[tauri::command]
fn delete_chart(state: State<'_, AppState>, id: u32) -> Result<(), String> {
    state.with(|engine| engine.delete_chart(id))
}

/// Contagem e soma das células da seleção.
#[tauri::command]
fn selection_stats(state: State<'_, AppState>, sheet: u32, range: Range) -> Result<Stats, String> {
    state.with(|engine| engine.stats(sheet, range))
}

/// Para onde vai a célula ativa com Ctrl+seta.
#[tauri::command]
fn jump_cell(
    state: State<'_, AppState>,
    sheet: u32,
    col: u32,
    row: u32,
    direction: Direction,
) -> Result<CellPos, String> {
    state.with(|engine| engine.jump(sheet, col, row, direction))
}

/// A última célula preenchida da planilha.
#[tauri::command]
fn last_cell(state: State<'_, AppState>, sheet: u32) -> Result<CellPos, String> {
    state.with(|engine| engine.last_cell(sheet))
}

/// Salva a pasta de trabalho num arquivo `.xlsx`.
#[tauri::command]
fn save_file(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let path = xlsx_path(path)?;
    state.with(|engine| engine.save(&path))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // `abacus arquivo.xlsx` (ou .csv) abre o arquivo já na partida.
    let requested = std::env::args().nth(1).map(PathBuf::from).filter(|path| path.is_file());
    let opened = requested.as_ref().and_then(|path| {
        match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
            Some("xlsx") => Engine::open(path).ok(),
            Some("csv") => Engine::from_csv(path).ok(),
            _ => None,
        }
    });
    let startup = opened.as_ref().and(requested).map(|path| path.to_string_lossy().into_owned());
    let engine = match opened {
        Some(engine) => engine,
        None => Engine::new().expect("erro ao criar a pasta de trabalho"),
    };
    tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState { engine: Mutex::new(engine), startup: Mutex::new(startup) })
        .invoke_handler(tauri::generate_handler![
            set_cell,
            get_view,
            format_cells,
            paint_cells,
            format_as_table,
            clear_cells,
            merge_cells,
            unmerge_cells,
            set_border,
            change_structure,
            fill_cells,
            find_special,
            get_scenarios,
            save_scenario,
            apply_scenario,
            delete_scenario,
            get_precedents,
            get_dependents,
            goal_seek,
            data_table,
            get_objects,
            get_object_image,
            add_picture,
            add_shape,
            update_object,
            delete_object,
            get_sparklines,
            add_sparklines,
            remove_sparklines,
            get_notes,
            set_note,
            get_links,
            set_link,
            remove_link,
            open_link,
            list_cond_rules,
            add_cond_rule,
            update_cond_rule,
            delete_cond_rule,
            list_validations,
            add_validation,
            update_validation,
            delete_validation,
            list_options,
            list_pivots,
            pivot_fields,
            pivot_items,
            add_pivot,
            update_pivot,
            refresh_pivot,
            refresh_all_pivots,
            delete_pivot,
            data_region,
            list_charts,
            write_image,
            add_chart,
            add_pivot_chart,
            update_chart,
            delete_chart,
            set_frozen,
            set_hidden,
            set_sheet_color,
            hide_sheet,
            unhide_sheet,
            hidden_sheets,
            get_groups,
            group_cells,
            ungroup_cells,
            collapse_group,
            collapse_all_groups,
            find_cells,
            replace_cell,
            replace_all,
            sort_cells,
            filter_options,
            apply_filter,
            copy_cells,
            paste_cells,
            get_sheets,
            add_sheet,
            rename_sheet,
            delete_sheet,
            set_col_width,
            set_row_height,
            undo,
            redo,
            open_file,
            startup_file,
            save_file,
            export_csv,
            pivot_detail,
            pivot_marks,
            paste_special,
            text_to_columns,
            remove_duplicates,
            pivot_toggle,
            pivot_fold_all,
            get_protection,
            set_protected,
            set_unlocked,
            list_names,
            define_name,
            define_name_for_range,
            delete_name,
            get_page_setup,
            set_page_setup,
            export_pdf,
            selection_stats,
            jump_cell,
            last_cell
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o Abacus");
}
