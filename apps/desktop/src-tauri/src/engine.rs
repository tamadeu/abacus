//! Ponte entre o Abacus e o motor de planilhas [IronCalc](https://www.ironcalc.com).
//!
//! A interface usa planilhas, colunas e linhas contadas a partir de zero; o
//! IronCalc conta linhas e colunas a partir de um. A conversão acontece só
//! aqui.

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use ironcalc::base::BorderArea;
use ironcalc::base::ClipboardData;
use ironcalc::base::UserModel;
use ironcalc::base::cell::CellValue;
use ironcalc::base::expressions::types::Area;
use ironcalc::base::types::{BorderItem, BorderStyle, CellType, Color, HorizontalAlignment, Style, VerticalAlignment};
use ironcalc::base::worksheet::NavigationDirection;
use ironcalc::export::save_xlsx_to_writer;
use ironcalc::import::load_from_xlsx;
use serde::{Deserialize, Serialize};

use crate::charts::{self, CellInfo, Chart, ChartData, ChartKind, MAX_CHART_COLS, MAX_CHART_ROWS};

/// Localidade dos números, datas e moeda: português do Brasil. Vem do fork
/// do IronCalc declarado no `Cargo.toml`; o IronCalc 0.9 não a tem.
const LOCALE: &str = "pt";
/// Idioma dos nomes de função e dos erros (`SOMA`, `#NOME?`), do mesmo fork.
const LANGUAGE: &str = "pt";
const TIMEZONE: &str = "America/Sao_Paulo";
/// Máximo de linhas ou colunas ocultadas de uma vez.
const MAX_HIDE: i64 = 100_000;
/// Limites de quantas colunas e linhas uma única tela pode pedir, para o
/// caso de muitas delas estarem ocultas (largura ou altura zero).
const MAX_VIEW_COLS: usize = 500;
const MAX_VIEW_ROWS: usize = 2000;

/// O pedaço de uma planilha que cabe na tela.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// Quantas colunas, a partir da primeira da planilha, ficam congeladas à
    /// esquerda da tela.
    pub frozen_cols: u32,
    /// Quantas linhas ficam congeladas no topo da tela.
    pub frozen_rows: u32,
    /// Largura, em pixels, de cada coluna da tela: primeiro as congeladas,
    /// depois as visíveis a partir da primeira pedida. Uma coluna oculta tem
    /// largura zero.
    pub col_widths: Vec<f64>,
    /// Altura, em pixels, de cada linha da tela, na mesma ordem.
    pub row_heights: Vec<f64>,
    /// Células com conteúdo ou estilo, já calculadas. Inclui a célula
    /// principal de cada área mesclada da tela, mesmo que ela esteja fora.
    pub cells: Vec<CellView>,
    /// Áreas mescladas que aparecem na tela.
    pub merges: Vec<Range>,
    /// Tamanho (em pontos) e nome da fonte padrão da pasta, base do `size` e do `font` das células.
    pub base_size: u32,
    pub base_font: String,
}

/// Contas sobre as células de uma seleção, para a barra de status.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Stats {
    /// Células com algum conteúdo.
    pub count: u32,
    /// Células cujo valor é um número (datas incluídas).
    pub numbers: u32,
    pub sum: f64,
}

/// Direção de uma viagem até a borda de um bloco de dados (Ctrl+seta).
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

/// Posição de uma célula, a partir de zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CellPos {
    pub col: u32,
    pub row: u32,
}

/// Linhas ou colunas.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    Rows,
    Cols,
}

/// O que dá para filtrar numa coluna de uma tabela.
#[derive(Debug, Serialize)]
pub struct FilterOptions {
    /// Linhas de dados da tabela, sem o cabeçalho.
    pub range: Range,
    /// Coluna filtrada.
    pub col: u32,
    /// Valores distintos da coluna, em ordem.
    pub values: Vec<FilterValue>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct FilterValue {
    /// Texto mostrado na célula; vazio para as células em branco.
    pub text: String,
    /// Há pelo menos uma linha com este valor à mostra.
    pub shown: bool,
}

/// Um retângulo de células, com coluna e linha iniciais a partir de zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Range {
    pub col: u32,
    pub row: u32,
    pub cols: u32,
    pub rows: u32,
}

/// Quais bordas de um intervalo desenhar.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BorderKind {
    /// Todas as linhas, por dentro e por fora.
    All,
    /// Só o contorno do intervalo.
    Outer,
    Top,
    Bottom,
    Left,
    Right,
    /// Remove as bordas.
    None,
}

/// Inserção ou exclusão de linhas ou colunas inteiras.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Structure {
    InsertRows,
    DeleteRows,
    InsertCols,
    DeleteCols,
}

/// Direção de um preenchimento com a alça da seleção.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FillAxis {
    /// Para baixo ou para cima.
    Rows,
    /// Para a direita ou para a esquerda.
    Cols,
}

/// Propriedades de estilo que a interface pode alterar.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StyleProperty {
    /// `"true"` ou `"false"`.
    Bold,
    Italic,
    Underline,
    Strike,
    /// Cor do texto, como `#RRGGBB`; vazio volta à cor padrão.
    Color,
    /// Cor de fundo, como `#RRGGBB`; vazio remove o fundo.
    Fill,
    /// `"left"`, `"center"`, `"right"` ou `"general"`.
    Align,
    /// Formato numérico do Excel, como `0.00%`.
    Format,
    /// Quebra de texto: `"true"` ou `"false"`.
    Wrap,
    /// Variação do tamanho da fonte, em pontos: `"1"` aumenta, `"-1"` diminui.
    Size,
    /// Alinhamento vertical: `"top"`, `"center"` ou `"bottom"`.
    Valign,
    /// Nome da fonte.
    Font,
    /// Tamanho da fonte, em pontos.
    Fontsize,
}

impl StyleProperty {
    /// Caminho da propriedade no estilo do IronCalc.
    fn path(self) -> &'static str {
        match self {
            StyleProperty::Bold => "font.b",
            StyleProperty::Italic => "font.i",
            StyleProperty::Underline => "font.u",
            StyleProperty::Strike => "font.strike",
            StyleProperty::Color => "font.color",
            StyleProperty::Fill => "fill.color",
            StyleProperty::Align => "alignment.horizontal",
            StyleProperty::Format => "num_fmt",
            StyleProperty::Wrap => "alignment.wrap_text",
            StyleProperty::Size => "font.size_delta",
            StyleProperty::Valign => "alignment.vertical",
            StyleProperty::Font => "font.name",
            StyleProperty::Fontsize => "font.size",
        }
    }
}

/// O que a interface precisa saber para desenhar uma célula.
#[derive(Debug, Serialize)]
pub struct CellView {
    pub col: u32,
    pub row: u32,
    /// Conteúdo editável (o que aparece na barra de fórmulas).
    pub input: String,
    /// Texto mostrado na grade, já formatado.
    pub display: String,
    pub kind: CellKind,
    /// Ausente quando a célula usa o estilo padrão.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<CellStyle>,
    /// Barra de dados da formatação condicional, se a célula tem uma.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar: Option<DataBarView>,
}

/// Uma barra de dados: onde ela começa e termina, de 0 a 1 da largura da célula.
#[derive(Debug, PartialEq, Serialize)]
pub struct DataBarView {
    /// Posição do valor.
    pub value: f64,
    /// Posição do zero.
    pub axis: f64,
    /// Cor da barra, como `#RRGGBB`.
    pub color: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CellKind {
    Number,
    Text,
    Error,
}

/// Cores de um estilo de tabela: o cabeçalho e as linhas alternadas.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableStyle {
    /// Fundo do cabeçalho, `#RRGGBB`; vazio deixa sem fundo.
    pub header_fill: String,
    /// Cor do texto do cabeçalho, `#RRGGBB`; vazio usa a padrão.
    pub header_text: String,
    /// Fundo das linhas ímpares de dados, `#RRGGBB`; vazio deixa sem fundo.
    pub band_fill: String,
    /// Contorno e linha sob o cabeçalho.
    pub borders: bool,
}

/// O estilo de uma célula, para copiar para outras (pincel de formatação).
#[derive(Debug, Deserialize)]
pub struct PaintStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// `#RRGGBB`; vazio volta à cor padrão.
    pub color: String,
    /// `#RRGGBB`; vazio remove o fundo.
    pub fill: String,
    pub align: String,
    pub valign: String,
    pub wrap: bool,
    pub num_fmt: String,
    /// Tamanho em pontos; zero deixa o tamanho como está.
    pub pt: i32,
    /// Nome da fonte; vazio deixa a fonte como está.
    pub font: String,
}

/// Parte do estilo de uma célula que a grade sabe desenhar.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct CellStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// Cor do texto, como `#RRGGBB`.
    pub color: Option<String>,
    /// Cor de fundo, como `#RRGGBB`.
    pub fill: Option<String>,
    /// Alinhamento horizontal explícito. Sem ele, números ficam à direita e
    /// texto à esquerda.
    pub align: Option<Align>,
    /// Alinhamento vertical. Sem ele, o conteúdo fica embaixo, como no Excel.
    pub valign: Option<VAlign>,
    /// Tamanho da fonte em porcentagem do tamanho padrão da pasta (200 é o
    /// dobro). Ausente quando é o padrão.
    pub size: Option<u16>,
    /// O texto quebra em várias linhas dentro da célula.
    pub wrap: bool,
    /// Nome da fonte, quando difere da padrão da pasta.
    pub font: Option<String>,
    /// Formato numérico (`#,##0.00`, `0%`…); ausente quando é o geral.
    #[serde(rename = "numFmt")]
    pub num_fmt: Option<String>,
    /// Bordas da célula, na ordem: cima, direita, baixo, esquerda.
    pub borders: [Option<BorderLine>; 4],
}

/// Uma borda de célula, reduzida ao que a grade desenha.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct BorderLine {
    /// Cor, como `#RRGGBB`.
    pub color: String,
    /// Espessura em pixels: 1 (fina), 2 (média) ou 3 (grossa ou dupla).
    pub width: u8,
    /// Tracejada ou pontilhada.
    pub dashed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum VAlign {
    Top,
    Center,
}

/// Uma planilha visível da pasta de trabalho.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct SheetInfo {
    /// Índice usado nas demais chamadas.
    pub index: u32,
    pub name: String,
    /// Cor da aba em `#RRGGBB`, ou vazio sem cor.
    pub color: String,
}

/// O que foi copiado ou recortado por último dentro do Abacus.
pub(crate) struct Copied {
    pub(crate) sheet: u32,
    /// Intervalo de origem, no formato do IronCalc: linhas e colunas a
    /// partir de um, (primeira linha, primeira coluna, última linha, última coluna).
    pub(crate) range: (i32, i32, i32, i32),
    /// Conteúdo e estilo de cada célula.
    pub(crate) data: ClipboardData,
    /// O mesmo conteúdo como texto separado por tabulações, que é o que vai
    /// para a área de transferência do sistema.
    pub(crate) text: String,
    /// Veio de um recortar: colar apaga a origem.
    pub(crate) cut: bool,
}

/// A pasta de trabalho aberta.
pub struct Engine {
    pub(crate) model: UserModel<'static>,
    pub(crate) copied: Option<Copied>,
    /// Gráficos de todas as planilhas; o motor não os conhece.
    pub(crate) charts: Vec<Chart>,
    /// Regras de validação de dados; o motor não as conhece.
    pub(crate) validations: Vec<crate::validation::Validation>,
    /// Notas das células; o motor não as edita.
    pub(crate) notes: Vec<crate::notes::Note>,
    /// Minigráficos; o motor não os conhece.
    pub(crate) sparks: Vec<crate::sparkline::Sparkline>,
    /// Imagens e formas; o motor não as conhece.
    pub(crate) objects: Vec<crate::objects::Object>,
    /// Cenários; o motor não os conhece.
    pub(crate) scenarios: Vec<crate::scenarios::Scenario>,
    /// Grupos de linhas e colunas; o motor só sabe ocultar.
    pub(crate) groups: Vec<crate::groups::Group>,
    /// Tabelas dinâmicas; o motor não as conhece.
    pub(crate) pivots: Vec<crate::pivot::Pivot>,
    /// O que o motor não guarda (tabelas dinâmicas, gráficos, validações) em cada ponto do desfazer.
    pub(crate) snaps: std::collections::BTreeMap<usize, Snapshot>,
    /// Configuração de página de cada planilha; o motor não a conhece.
    /// Proteção das planilhas; o motor não a conhece.
    pub(crate) protections: crate::protection::Protections,
    pub(crate) page_setups: std::collections::BTreeMap<u32, crate::print::PageSetup>,
}

/// O que o Abacus guarda fora do motor e que entra no desfazer.
#[derive(Clone, Default)]
pub(crate) struct Snapshot {
    pub pivots: Vec<crate::pivot::Pivot>,
    pub charts: Vec<Chart>,
    pub validations: Vec<crate::validation::Validation>,
    pub notes: Vec<crate::notes::Note>,
    pub sparks: Vec<crate::sparkline::Sparkline>,
    pub objects: Vec<crate::objects::Object>,
    pub scenarios: Vec<crate::scenarios::Scenario>,
    pub groups: Vec<crate::groups::Group>,
}

/// Um gráfico com os dados que ele mostra agora.
#[derive(Debug, Serialize)]
pub struct ChartView {
    #[serde(flatten)]
    pub chart: Chart,
    pub data: ChartData,
}

impl Engine {
    /// Pasta nova, com uma planilha vazia.
    pub fn new() -> Result<Self, String> {
        let model = UserModel::new_empty("Pasta1", LOCALE, TIMEZONE, LANGUAGE)?;
        Ok(Self {
            model,
            copied: None,
            charts: Vec::new(),
            validations: Vec::new(),
            notes: Vec::new(),
            sparks: Vec::new(),
            objects: Vec::new(),
            scenarios: Vec::new(),
            groups: Vec::new(),
            pivots: Vec::new(),
            snaps: Default::default(),
            page_setups: Default::default(),
            protections: Default::default(),
        })
    }

    /// Abre um arquivo `.xlsx`.
    pub fn open(path: &Path) -> Result<Self, String> {
        let file_name = path.to_str().ok_or("o caminho do arquivo não é um texto válido")?;
        let model = load_from_xlsx(file_name, LOCALE, TIMEZONE, LANGUAGE).map_err(|e| e.to_string())?;
        let mut model = UserModel::from_model(model);
        model.evaluate();
        let mut engine = Self {
            model,
            copied: None,
            charts: Vec::new(),
            validations: Vec::new(),
            notes: Vec::new(),
            sparks: Vec::new(),
            objects: Vec::new(),
            scenarios: Vec::new(),
            groups: Vec::new(),
            pivots: Vec::new(),
            snaps: Default::default(),
            page_setups: Default::default(),
            protections: Default::default(),
        };
        if let Ok(bytes) = fs::read(path) {
            engine.charts = charts::read_from(&bytes, &engine.sheet_names());
            engine.validations = crate::validation::read_from(&bytes, &engine.sheet_names());
            engine.read_notes();
            engine.sparks = crate::sparkline::read_from(&bytes, &engine.sheet_names());
            engine.objects = crate::objects::read_from(&bytes, &engine.sheet_names());
            engine.scenarios = crate::scenarios::read_from(&bytes, &engine.sheet_names());
            engine.groups = crate::groups::read_from(&bytes, &engine.sheet_names());
            engine.refresh_group_collapsed();
            engine.page_setups = crate::print::read_from(&bytes, &engine.sheet_names());
            engine.protections = crate::protection::read_from(&bytes, &engine.sheet_names());
            engine.pivots = crate::pivot_sheet::read_from(&bytes);
            engine.note_opened_state();
        }
        Ok(engine)
    }

    /// Abre um arquivo CSV como uma pasta nova, com uma planilha só. Aceita
    /// `;`, vírgula ou tabulação, texto em UTF-8 (com ou sem BOM) ou Windows-1252.
    pub fn from_csv(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|e| format!("não foi possível ler o arquivo: {e}"))?;
        let text = decode_text(&bytes);
        let records = parse_csv(&text, detect_delimiter(&text));
        if records.len() > MAX_ROWS as usize || records.iter().any(|record| record.len() > MAX_COLS as usize) {
            return Err("o arquivo tem mais linhas ou colunas do que uma planilha comporta".into());
        }
        let mut engine = Self::new()?;
        if !records.is_empty() {
            // O motor lê texto separado por tabulações; é o mesmo caminho da colagem.
            let area = Area { sheet: 0, row: 1, column: 1, width: 1, height: 1 };
            engine.model.paste_csv_string(&area, &write_csv(records.iter().map(Vec::as_slice), '\t'))?;
        }
        Ok(engine)
    }

    /// Grava a planilha como CSV: o que a grade mostra, separado por `;`
    /// (como o Excel em português), em UTF-8 com BOM para o Excel acertar os acentos.
    pub fn save_csv(&self, sheet: u32, path: &Path) -> Result<(), String> {
        let dimension = self.model.get_model().workbook.worksheet(sheet)?.dimension();
        let mut rows = Vec::new();
        for row in 1..=dimension.max_row {
            let mut fields = Vec::new();
            for col in 1..=dimension.max_column {
                fields.push(self.model.get_formatted_cell_value(sheet, row, col)?);
            }
            rows.push(fields);
        }
        let mut data = vec![0xEF, 0xBB, 0xBF];
        data.extend(write_csv(rows.iter().map(Vec::as_slice), ';').into_bytes());
        fs::write(path, data).map_err(|e| format!("não foi possível gravar o arquivo: {e}"))
    }

    /// Salva a pasta como `.xlsx`, substituindo o arquivo se já existir.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let buffer = save_xlsx_to_writer(self.model.get_model(), Cursor::new(Vec::new()))
            .map_err(|e| e.to_string())?
            .into_inner();
        let with_data: Vec<(Chart, ChartData)> =
            self.charts.iter().map(|chart| (chart.clone(), self.data_of(chart))).collect();
        let buffer = crate::validation::write_into(buffer, &self.sheet_names(), &self.validations)?;
        let buffer = crate::print::write_into(buffer, &self.sheet_names(), &self.page_setups)?;
        let buffer = crate::protection::write_into(buffer, &self.sheet_names(), &self.protections)?;
        let buffer = crate::pivot_sheet::write_into(buffer, &self.pivots)?;
        let buffer = charts::write_into(buffer, &self.sheet_names(), &with_data)?;
        let buffer = crate::scenarios::write_into(buffer, &self.sheet_names(), &self.scenarios)?;
        let buffer = crate::groups::write_into(buffer, &self.sheet_names(), &self.groups)?;
        let buffer = crate::objects::write_into(buffer, &self.sheet_names(), &self.objects)?;
        let buffer = crate::notes::write_into(buffer, &self.sheet_names(), &self.notes)?;
        let buffer = crate::sparkline::write_into(buffer, &self.sheet_names(), &self.sparks)?;
        let buffer = self.write_native_pivots(buffer)?;
        // Grava num arquivo temporário e troca no fim, para uma falha no meio
        // do caminho não estragar o arquivo que já existia.
        let mut temp = path.as_os_str().to_owned();
        temp.push(".tmp");
        let temp = PathBuf::from(temp);
        fs::write(&temp, buffer).map_err(|e| format!("não foi possível gravar o arquivo: {e}"))?;
        fs::rename(&temp, path).map_err(|e| {
            let _ = fs::remove_file(&temp);
            format!("não foi possível gravar o arquivo: {e}")
        })
    }

    /// Planilhas visíveis, na ordem das abas.
    pub fn sheets(&self) -> Vec<SheetInfo> {
        self.model
            .get_worksheets_properties()
            .into_iter()
            .enumerate()
            .filter(|(_, sheet)| sheet.state == "visible")
            .map(|(index, sheet)| SheetInfo {
                index: index as u32,
                name: sheet.name,
                color: match sheet.color {
                    Color::Rgb(rgb) => rgb,
                    _ => String::new(),
                },
            })
            .collect()
    }

    /// Planilhas ocultas, para reexibir.
    pub fn hidden_sheets(&self) -> Vec<SheetInfo> {
        self.model
            .get_worksheets_properties()
            .into_iter()
            .enumerate()
            .filter(|(_, sheet)| sheet.state != "visible")
            .map(|(index, sheet)| SheetInfo { index: index as u32, name: sheet.name, color: String::new() })
            .collect()
    }

    /// Pinta a aba; cor vazia tira a cor.
    pub fn set_sheet_color(&mut self, sheet: u32, color: &str) -> Result<(), String> {
        self.ensure_sheet_open(sheet)?;
        let color = Color::from_param(color)?;
        self.model.set_sheet_color(sheet, &color)
    }

    /// Oculta uma planilha; a pasta precisa manter ao menos uma visível.
    pub fn hide_sheet(&mut self, sheet: u32) -> Result<(), String> {
        self.ensure_sheet_open(sheet)?;
        if self.sheets().len() <= 1 {
            return Err("a pasta de trabalho precisa ter pelo menos uma planilha visível".into());
        }
        self.model.hide_sheet(sheet)
    }

    /// Reexibe uma planilha oculta.
    pub fn unhide_sheet(&mut self, sheet: u32) -> Result<(), String> {
        self.model.unhide_sheet(sheet)
    }

    /// Cria uma planilha vazia no fim e devolve o índice dela.
    pub fn add_sheet(&mut self) -> Result<u32, String> {
        self.model.new_sheet()?;
        Ok(self.model.get_selected_sheet())
    }

    /// Muda o nome de uma planilha.
    pub fn rename_sheet(&mut self, sheet: u32, name: &str) -> Result<(), String> {
        self.ensure_sheet_open(sheet)?;
        let name = name.trim();
        if name.is_empty() {
            return Err("o nome da planilha não pode ficar vazio".into());
        }
        self.model.rename_sheet(sheet, name)
    }

    /// Exclui uma planilha. A pasta precisa ficar com pelo menos uma visível.
    pub fn delete_sheet(&mut self, sheet: u32) -> Result<(), String> {
        self.ensure_sheet_open(sheet)?;
        let visible = self.sheets();
        if visible.len() == 1 && visible[0].index == sheet {
            return Err("a pasta de trabalho precisa ter pelo menos uma planilha".into());
        }
        // O que foi copiado guarda o índice da planilha de origem, que muda.
        self.copied = None;
        self.model.delete_sheet(sheet)?;
        // Os gráficos da planilha somem com ela; os das seguintes sobem um índice.
        self.drop_validations_of(sheet);
        self.drop_notes_of(sheet);
        self.drop_sparks_of(sheet);
        self.drop_objects_of(sheet);
        self.drop_scenarios_of(sheet);
        self.drop_groups_of(sheet);
        self.drop_protection_of(sheet);
        self.drop_pivots_of(sheet);
        self.charts.retain(|chart| chart.sheet != sheet);
        for chart in &mut self.charts {
            if chart.sheet > sheet {
                chart.sheet -= 1;
            }
        }
        Ok(())
    }

    /// Nomes de todas as planilhas, inclusive as ocultas, na ordem das abas.
    pub(crate) fn sheet_names(&self) -> Vec<String> {
        self.model.get_worksheets_properties().into_iter().map(|sheet| sheet.name).collect()
    }

    /// O que o gráfico mostra, lido das células.
    pub(crate) fn data_of(&self, chart: &Chart) -> ChartData {
        charts::data_for(chart, |row, col| {
            let Ok((row, col)) = to_ironcalc(col, row) else {
                return CellInfo { text: String::new(), number: None };
            };
            let number = match self.model.get_model().get_cell_value_by_index(chart.sheet, row, col) {
                Ok(CellValue::Number(number)) => Some(number),
                _ => None,
            };
            CellInfo { text: self.model.get_formatted_cell_value(chart.sheet, row, col).unwrap_or_default(), number }
        })
    }

    /// Os gráficos de uma planilha.
    pub fn charts(&self, sheet: u32) -> Vec<ChartView> {
        self.charts
            .iter()
            .filter(|chart| chart.sheet == sheet)
            .map(|chart| ChartView { chart: chart.clone(), data: self.data_of(chart) })
            .collect()
    }

    /// Confere o intervalo e a posição de um gráfico.
    fn check_chart(&self, chart: &Chart) -> Result<(), String> {
        if usize::try_from(chart.sheet).map_or(true, |sheet| sheet >= self.sheet_names().len()) {
            return Err("a planilha do gráfico não existe".into());
        }
        let range = chart.range;
        if range.cols == 0 || range.rows == 0 {
            return Err("o intervalo do gráfico está vazio".into());
        }
        if range.cols > MAX_CHART_COLS || range.rows > MAX_CHART_ROWS {
            return Err(format!("o gráfico aceita até {MAX_CHART_COLS} colunas e {MAX_CHART_ROWS} linhas de dados"));
        }
        if range.col + range.cols > MAX_COLS as u32 || range.row + range.rows > MAX_ROWS as u32 {
            return Err("o intervalo do gráfico passa do limite da planilha".into());
        }
        if chart.to_col < chart.from_col
            || chart.to_row < chart.from_row
            || chart.to_col >= MAX_COLS as u32
            || chart.to_row >= MAX_ROWS as u32
        {
            return Err("a posição do gráfico é inválida".into());
        }
        Ok(())
    }

    /// Cria um gráfico com os dados do intervalo, ao lado dele.
    pub fn add_chart(&mut self, sheet: u32, kind: ChartKind, range: Range) -> Result<ChartView, String> {
        let from_col = (range.col + range.cols + 1).min(MAX_COLS as u32 - 8);
        let mut chart = Chart {
            id: self.charts.iter().map(|chart| chart.id).max().unwrap_or(0) + 1,
            sheet,
            kind,
            title: String::new(),
            range,
            from_col,
            from_row: range.row,
            to_col: from_col + 7,
            to_row: (range.row + 14).min(MAX_ROWS as u32 - 1),
            opts: Default::default(),
        };
        self.check_chart(&chart)?;
        // Como no Excel, uma série só dá o título ao gráfico.
        let data = self.data_of(&chart);
        if data.series.len() == 1 && data.has_header {
            chart.title = data.series[0].name.clone();
        }
        self.open_undo_step()?;
        self.charts.push(chart.clone());
        self.note_state();
        Ok(ChartView { chart, data })
    }

    /// Troca um gráfico (tipo, título, dados ou posição) pelo seu novo estado.
    pub fn update_chart(&mut self, mut chart: Chart) -> Result<ChartView, String> {
        chart.normalize();
        self.check_chart(&chart)?;
        let Some(old) = self.charts.iter().find(|c| c.id == chart.id) else {
            return Err("o gráfico não existe mais".into());
        };
        // Trocar os dados à mão solta o gráfico da tabela dinâmica.
        if old.range != chart.range {
            chart.opts.pivot = None;
            chart.opts.names.clear();
        }
        self.open_undo_step()?;
        if let Some(slot) = self.charts.iter_mut().find(|c| c.id == chart.id) {
            *slot = chart.clone();
        }
        self.note_state();
        Ok(ChartView { data: self.data_of(&chart), chart })
    }

    /// Regrava o gráfico sem abrir outro passo no desfazer.
    pub(crate) fn update_chart_raw(&mut self, chart: &Chart) -> Result<(), String> {
        self.check_chart(chart)?;
        if let Some(slot) = self.charts.iter_mut().find(|c| c.id == chart.id) {
            *slot = chart.clone();
        }
        self.note_state();
        Ok(())
    }

    /// Apaga um gráfico.
    pub fn delete_chart(&mut self, id: u32) -> Result<(), String> {
        if !self.charts.iter().any(|chart| chart.id == id) {
            return Err("o gráfico não existe mais".into());
        }
        self.open_undo_step()?;
        self.charts.retain(|chart| chart.id != id);
        self.note_state();
        Ok(())
    }

    /// Define a largura de uma coluna, em pixels.
    pub fn set_col_width(&mut self, sheet: u32, col: u32, width: f64) -> Result<(), String> {
        self.ensure_sheet_open(sheet)?;
        let (_, col) = to_ironcalc(col, 0)?;
        self.model.set_columns_width(sheet, col, col, check_size(width)?)
    }

    /// Abre um passo no desfazer sem mudar nada que se veja: regrava a largura de uma coluna como está.
    pub(crate) fn open_undo_step(&mut self) -> Result<(), String> {
        let width = self.model.get_column_width(0, 1).map_err(|e| e.to_string())?;
        self.model.set_columns_width(0, 1, 1, width)
    }

    /// Define a altura de uma linha, em pixels.
    pub fn set_row_height(&mut self, sheet: u32, row: u32, height: f64) -> Result<(), String> {
        self.ensure_sheet_open(sheet)?;
        let (row, _) = to_ironcalc(0, row)?;
        self.model.set_rows_height(sheet, row, row, check_size(height)?)
    }

    /// Grava o conteúdo de uma célula. Texto vazio apaga a célula.
    pub fn set_cell(&mut self, sheet: u32, col: u32, row: u32, input: &str) -> Result<(), String> {
        self.set_cell_confirmed(sheet, col, row, input, false)
    }

    /// Como `set_cell`; com `confirmed`, passa o que só as regras de validação
    /// do tipo aviso ou informação recusariam.
    pub fn set_cell_confirmed(
        &mut self,
        sheet: u32,
        col: u32,
        row: u32,
        input: &str,
        confirmed: bool,
    ) -> Result<(), String> {
        self.ensure_unlocked(sheet, Range { col, row, cols: 1, rows: 1 })?;
        self.check_input(sheet, col, row, input, confirmed)?;
        let (r, c) = to_ironcalc(col, row)?;
        let input = if input.trim().is_empty() { "" } else { input };
        let depth = self.model.undo_depth();
        self.model.set_user_input(sheet, r, c, input)?;
        self.refresh_pivots_fed_by(sheet, col, row);
        // A edição e as tabelas que ela refez voltam juntas no desfazer.
        self.model.group_undo_since(depth);
        self.note_state();
        Ok(())
    }

    /// O que cabe numa tela de `width` por `height` pixels: as linhas e
    /// colunas congeladas e, depois delas, o que vem a partir da célula dada.
    pub fn view(&self, sheet: u32, first_col: u32, first_row: u32, width: f64, height: f64) -> Result<View, String> {
        let frozen_cols = self.model.get_frozen_columns_count(sheet)?.clamp(0, MAX_VIEW_COLS as i32);
        let frozen_rows = self.model.get_frozen_rows_count(sheet)?.clamp(0, MAX_VIEW_ROWS as i32);
        let (top, left) = to_ironcalc(first_col, first_row)?;
        // A parte que rola nunca começa dentro da parte congelada.
        let (top, left) = (top.max(frozen_rows + 1), left.max(frozen_cols + 1));

        let col_width = |col| self.model.get_column_width(sheet, col);
        let row_height = |row| self.model.get_row_height(sheet, row);
        let mut col_widths = (1..=frozen_cols).map(col_width).collect::<Result<Vec<_>, _>>()?;
        let mut row_heights = (1..=frozen_rows).map(row_height).collect::<Result<Vec<_>, _>>()?;
        let scroll_width = (width - col_widths.iter().sum::<f64>()).max(1.0);
        let scroll_height = (height - row_heights.iter().sum::<f64>()).max(1.0);
        let scroll_cols = sizes(left, MAX_COLS, MAX_VIEW_COLS, scroll_width, col_width)?;
        let scroll_rows = sizes(top, MAX_ROWS, MAX_VIEW_ROWS, scroll_height, row_height)?;
        let last_col = left + scroll_cols.len() as i32 - 1;
        let last_row = top + scroll_rows.len() as i32 - 1;
        col_widths.extend(scroll_cols);
        row_heights.extend(scroll_rows);

        let col_on_screen = |col: i32| col <= frozen_cols || (left..=last_col).contains(&col);
        let row_on_screen = |row: i32| row <= frozen_rows || (top..=last_row).contains(&row);
        let mut cells = Vec::new();
        // Áreas mescladas que cruzam a tela. A célula principal de cada uma
        // entra na lista mesmo estando fora, porque é ela que tem o conteúdo.
        let mut merges = Vec::new();
        for merge in self.model.get_merged_cells(sheet)? {
            let touches_rows = (merge.row..merge.row + merge.height).any(row_on_screen)
                || (merge.row < top && merge.row + merge.height > top);
            let touches_cols = (merge.column..merge.column + merge.width).any(col_on_screen)
                || (merge.column < left && merge.column + merge.width > left);
            if !touches_rows || !touches_cols {
                continue;
            }
            merges.push(Range {
                col: (merge.column - 1) as u32,
                row: (merge.row - 1) as u32,
                cols: merge.width as u32,
                rows: merge.height as u32,
            });
            if !row_on_screen(merge.row) || !col_on_screen(merge.column) {
                cells.extend(self.cell_view(sheet, merge.row, merge.column)?);
            }
        }
        // Percorre a tela inteira, e não só a parte com dados, porque uma
        // linha ou coluna formatada por inteiro tem estilo em células vazias.
        for row in (1..=frozen_rows).chain(top..=last_row) {
            for col in (1..=frozen_cols).chain(left..=last_col) {
                cells.extend(self.cell_view(sheet, row, col)?);
            }
        }
        Ok(View {
            frozen_cols: frozen_cols as u32,
            frozen_rows: frozen_rows as u32,
            col_widths,
            row_heights,
            cells,
            merges,
            base_size: self.base_font_size() as u32,
            base_font: self
                .model
                .get_model()
                .workbook
                .styles
                .fonts
                .first()
                .map(|font| font.name.clone())
                .unwrap_or_default(),
        })
    }

    /// Contagem e soma das células da seleção que têm algo. Só olha as
    /// células que existem, então uma coluna inteira custa o mesmo que os dados dela.
    pub fn stats(&self, sheet: u32, range: Range) -> Result<Stats, String> {
        let (first_row, first_col) = to_ironcalc(range.col, range.row)?;
        let last_row = first_row.saturating_add(to_i32(range.rows)?) - 1;
        let last_col = first_col.saturating_add(to_i32(range.cols)?) - 1;
        let positions: Vec<(i32, i32)> = {
            let worksheet = self.model.get_model().workbook.worksheet(sheet)?;
            worksheet
                .sheet_data
                .cells()
                .filter(|(row, col, _)| (first_row..=last_row).contains(row) && (first_col..=last_col).contains(col))
                .map(|(row, col, _)| (row, col))
                .collect()
        };
        let mut stats = Stats::default();
        for (row, col) in positions {
            match self.model.get_model().get_cell_value_by_index(sheet, row, col)? {
                CellValue::None => {}
                CellValue::Number(number) => {
                    stats.count += 1;
                    stats.numbers += 1;
                    stats.sum += number;
                }
                _ => stats.count += 1,
            }
        }
        Ok(stats)
    }

    /// Para onde vai a célula ativa com Ctrl+seta: até a última célula
    /// preenchida do bloco em que está ou, se está num vazio ou no fim de um
    /// bloco, até a próxima preenchida; sem nenhuma, até a borda da planilha.
    pub fn jump(&self, sheet: u32, col: u32, row: u32, direction: Direction) -> Result<CellPos, String> {
        let (row, col) = to_ironcalc(col, row)?;
        let direction = match direction {
            Direction::Left => NavigationDirection::Left,
            Direction::Right => NavigationDirection::Right,
            Direction::Up => NavigationDirection::Up,
            Direction::Down => NavigationDirection::Down,
        };
        let (row, col) =
            self.model.get_model().workbook.worksheet(sheet)?.navigate_to_edge_in_direction(row, col, direction)?;
        Ok(CellPos { col: (col - 1) as u32, row: (row - 1) as u32 })
    }

    /// A última célula da planilha que tem algo, de baixo e à direita (Ctrl+End).
    pub fn last_cell(&self, sheet: u32) -> Result<CellPos, String> {
        let dimension = self.model.get_model().workbook.worksheet(sheet)?.dimension();
        Ok(CellPos { col: (dimension.max_column - 1) as u32, row: (dimension.max_row - 1) as u32 })
    }

    /// Congela as primeiras `cols` colunas e `rows` linhas; zero descongela.
    pub fn set_frozen(&mut self, sheet: u32, cols: u32, rows: u32) -> Result<(), String> {
        self.ensure_sheet_open(sheet)?;
        let depth = self.model.undo_depth();
        let result = self
            .model
            .set_frozen_columns_count(sheet, to_i32(cols)?)
            .and_then(|()| self.model.set_frozen_rows_count(sheet, to_i32(rows)?));
        self.model.group_undo_since(depth);
        result
    }

    /// Oculta ou reexibe `count` linhas ou colunas a partir de `first`, como
    /// um único passo de desfazer.
    pub fn set_hidden(&mut self, sheet: u32, axis: Axis, first: u32, count: u32, hidden: bool) -> Result<(), String> {
        self.ensure_sheet_open(sheet)?;
        let (limit, name) = match axis {
            Axis::Rows => (MAX_ROWS, "linhas"),
            Axis::Cols => (MAX_COLS, "colunas"),
        };
        let start = to_i32(first)?.saturating_add(1);
        let end = start.saturating_add(to_i32(count)?).saturating_sub(1).min(limit);
        if count == 0 || start > limit {
            return Err(format!("não há {name} nesse intervalo"));
        }
        // Ao reexibir, mexe só no que está oculto: a seleção pode ser a
        // planilha inteira, e o motor trata as linhas uma a uma.
        let runs = if hidden {
            if i64::from(end - start) >= MAX_HIDE {
                return Err(format!("são {name} demais para ocultar de uma vez"));
            }
            vec![(start, end)]
        } else {
            self.hidden_runs(sheet, axis, start, end)?
        };
        let depth = self.model.undo_depth();
        let mut result = Ok(());
        for (from, to) in runs {
            result = match axis {
                Axis::Rows => self.model.set_rows_hidden(sheet, from, to, hidden),
                Axis::Cols => self.model.set_columns_hidden(sheet, from, to, hidden),
            };
            if result.is_err() {
                break;
            }
        }
        self.model.group_undo_since(depth);
        result
    }

    /// Sequências de linhas ou colunas ocultas entre `start` e `end` (a
    /// partir de um, como no IronCalc).
    pub(crate) fn hidden_runs(&self, sheet: u32, axis: Axis, start: i32, end: i32) -> Result<Vec<(i32, i32)>, String> {
        let worksheet = self.model.get_model().workbook.worksheet(sheet)?;
        let mut runs: Vec<(i32, i32)> = match axis {
            Axis::Rows => worksheet.rows.iter().filter(|row| row.hidden).map(|row| (row.r, row.r)).collect(),
            Axis::Cols => worksheet.cols.iter().filter(|col| col.hidden).map(|col| (col.min, col.max)).collect(),
        };
        runs.retain(|(from, to)| *from <= end && *to >= start);
        runs.sort_unstable();
        let mut merged: Vec<(i32, i32)> = Vec::new();
        for (from, to) in runs {
            let (from, to) = (from.max(start), to.min(end));
            match merged.last_mut() {
                Some(last) if from <= last.1 + 1 => last.1 = last.1.max(to),
                _ => merged.push((from, to)),
            }
        }
        Ok(merged)
    }

    /// Células da planilha em que o texto aparece, sem diferenciar maiúsculas
    /// de minúsculas, no que foi digitado ou no que é mostrado. Em ordem de
    /// leitura: linha a linha, da esquerda para a direita.
    pub fn find(&self, sheet: u32, query: &str) -> Result<Vec<CellPos>, String> {
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let positions: Vec<(i32, i32)> = {
            let worksheet = self.model.get_model().workbook.worksheet(sheet)?;
            worksheet.sheet_data.cells().map(|(row, col, _)| (row, col)).collect()
        };
        let mut found = Vec::new();
        for (row, col) in positions {
            let matches = find_ignoring_case(&self.model.get_cell_content(sheet, row, col)?, query).is_some()
                || find_ignoring_case(&self.model.get_formatted_cell_value(sheet, row, col)?, query).is_some();
            if matches {
                found.push(CellPos { col: (col - 1) as u32, row: (row - 1) as u32 });
            }
        }
        found.sort_by_key(|cell| (cell.row, cell.col));
        Ok(found)
    }

    /// Troca o texto procurado pelo novo no conteúdo de uma célula. Devolve
    /// `false` se o conteúdo digitado não contém o texto (o texto pode estar
    /// só no valor mostrado, como no resultado de uma fórmula).
    pub fn replace(&mut self, sheet: u32, col: u32, row: u32, query: &str, replacement: &str) -> Result<bool, String> {
        self.ensure_unlocked(sheet, Range { col, row, cols: 1, rows: 1 })?;
        let (ic_row, ic_col) = to_ironcalc(col, row)?;
        let input = self.model.get_cell_content(sheet, ic_row, ic_col)?;
        match replace_ignoring_case(&input, query, replacement) {
            Some(replaced) => self.set_cell(sheet, col, row, &replaced).map(|()| true),
            None => Ok(false),
        }
    }

    /// Troca o texto em todas as células da planilha, como um único passo de
    /// desfazer. Devolve quantas células mudaram.
    pub fn replace_all(&mut self, sheet: u32, query: &str, replacement: &str) -> Result<u32, String> {
        self.ensure_sheet_open(sheet)?;
        let depth = self.model.undo_depth();
        let mut changed = 0;
        let mut result = Ok(());
        for cell in self.find(sheet, query)? {
            match self.replace(sheet, cell.col, cell.row, query, replacement) {
                Ok(true) => changed += 1,
                Ok(false) => {}
                Err(error) => {
                    result = Err(error);
                    break;
                }
            }
        }
        self.model.group_undo_since(depth);
        result.map(|()| changed)
    }

    /// A tabela em volta de uma célula: o maior retângulo de células
    /// preenchidas e vizinhas entre si que a contém.
    pub fn data_region(&self, sheet: u32, col: u32, row: u32) -> Result<Range, String> {
        let (row, col) = to_ironcalc(col, row)?;
        let filled = |row: i32, col: i32| -> Result<bool, String> {
            Ok((1..=MAX_ROWS).contains(&row)
                && (1..=MAX_COLS).contains(&col)
                && !self.model.get_cell_content(sheet, row, col)?.is_empty())
        };
        let (mut top, mut bottom, mut left, mut right) = (row, row, col, col);
        // Cresce para cada lado enquanto a faixa vizinha tiver algo.
        loop {
            let mut grew = false;
            let strip_has = |rows: std::ops::RangeInclusive<i32>, cols: std::ops::RangeInclusive<i32>| {
                for r in rows {
                    for c in cols.clone() {
                        if filled(r, c)? {
                            return Ok::<bool, String>(true);
                        }
                    }
                }
                Ok(false)
            };
            if strip_has(top - 1..=top - 1, left - 1..=right + 1)? {
                top -= 1;
                grew = true;
            }
            if strip_has(bottom + 1..=bottom + 1, left - 1..=right + 1)? {
                bottom += 1;
                grew = true;
            }
            if strip_has(top..=bottom, left - 1..=left - 1)? {
                left -= 1;
                grew = true;
            }
            if strip_has(top..=bottom, right + 1..=right + 1)? {
                right += 1;
                grew = true;
            }
            if !grew || (bottom - top + 1) as u64 * (right - left + 1) as u64 > 1_000_000 {
                break;
            }
        }
        Ok(Range {
            col: (left - 1) as u32,
            row: (top - 1) as u32,
            cols: (right - left + 1) as u32,
            rows: (bottom - top + 1) as u32,
        })
    }

    /// Classifica linhas pelo valor da coluna `key_col` e devolve o intervalo
    /// classificado. Números vêm antes de textos e as células vazias ficam
    /// sempre no fim.
    ///
    /// Com uma célula só selecionada, classifica a tabela em volta dela; se a
    /// primeira linha dessa tabela for um cabeçalho (um texto sobre uma
    /// coluna de números), ela fica no lugar. Com várias células selecionadas,
    /// classifica exatamente a seleção.
    pub fn sort(&mut self, sheet: u32, selection: Range, key_col: u32, descending: bool) -> Result<Range, String> {
        self.ensure_sheet_open(sheet)?;
        let mut range = selection;
        if selection.cols == 1 && selection.rows == 1 {
            range = self.data_region(sheet, selection.col, selection.row)?;
            if range.rows > 1 && self.looks_like_header(sheet, key_col, range.row)? {
                range.row += 1;
                range.rows -= 1;
            }
        }
        if !(range.col..range.col + range.cols).contains(&key_col) {
            return Err("a coluna de classificação precisa estar dentro do intervalo".into());
        }
        let area = small_area(sheet, range)?;
        // As linhas ocultas continuariam ocultas no mesmo lugar, escondendo
        // outros dados: um filtro deixaria de mostrar o que diz.
        if !self.hidden_runs(sheet, Axis::Rows, area.row, area.row + area.height - 1)?.is_empty() {
            return Err("há linhas ocultas no intervalo; limpe o filtro ou reexiba as linhas antes".into());
        }
        let (first_col, last_col) = (area.column, area.column + area.width - 1);
        let key_column = to_i32(key_col)? + 1;

        // Ordem das linhas de origem. A ordenação é estável: empates mantêm
        // a ordem em que estavam.
        let mut keys = Vec::new();
        for row in area.row..area.row + area.height {
            keys.push((row, self.model.get_model().get_cell_value_by_index(sheet, row, key_column)?));
        }
        keys.sort_by(|(_, a), (_, b)| compare_values(a, b, descending));

        // Copia tudo antes de mexer, e então cola cada linha no lugar novo.
        // Colar ajusta as referências das fórmulas à nova linha.
        self.select(sheet, area.row, first_col, area.row + area.height - 1, last_col)?;
        let invalid = |e: serde_json::Error| format!("cópia inválida: {e}");
        let mut clipboard = serde_json::to_value(self.model.copy_to_clipboard()?).map_err(invalid)?;
        let mut data: ClipboardData = serde_json::from_value(clipboard["data"].take()).map_err(invalid)?;

        let depth = self.model.undo_depth();
        let mut result = Ok(());
        for (index, (source, _)) in keys.iter().enumerate() {
            let target = area.row + index as i32;
            let Some(cells) = data.remove(source) else {
                continue;
            };
            if *source == target {
                continue;
            }
            let moved = ClipboardData::from([(*source, cells)]);
            result = self.select(sheet, target, first_col, target, first_col).and_then(|()| {
                self.model.paste_from_clipboard(sheet, (*source, first_col, *source, last_col), &moved, false)
            });
            if result.is_err() {
                break;
            }
        }
        self.model.group_undo_since(depth);
        result.map(|()| range)
    }

    /// Diz se a linha parece um cabeçalho da coluna: um texto logo acima de um número.
    fn looks_like_header(&self, sheet: u32, col: u32, row: u32) -> Result<bool, String> {
        let (row, col) = to_ironcalc(col, row)?;
        let model = self.model.get_model();
        Ok(matches!(model.get_cell_value_by_index(sheet, row, col)?, CellValue::String(_))
            && matches!(model.get_cell_value_by_index(sheet, row + 1, col)?, CellValue::Number(_)))
    }

    /// Valores que dá para filtrar na coluna da célula dada. A tabela é a que
    /// está em volta da célula, e a primeira linha dela é o cabeçalho.
    pub fn filter_options(&self, sheet: u32, col: u32, row: u32) -> Result<FilterOptions, String> {
        let mut range = self.data_region(sheet, col, row)?;
        if range.rows < 2 {
            return Err("não há uma tabela com cabeçalho e dados em volta desta célula".into());
        }
        range.row += 1;
        range.rows -= 1;
        let area = small_area(sheet, range)?;
        let column = to_i32(col)? + 1;
        let mut values: Vec<FilterValue> = Vec::new();
        for row in area.row..area.row + area.height {
            let text = self.model.get_formatted_cell_value(sheet, row, column)?;
            let shown = !self.model.get_model().is_row_hidden(sheet, row)?;
            match values.iter_mut().find(|value| value.text == text) {
                Some(value) => value.shown |= shown,
                None => values.push(FilterValue { text, shown }),
            }
        }
        values.sort_by_key(|value| value.text.to_lowercase());
        Ok(FilterOptions { range, col, values })
    }

    /// Filtra as linhas do intervalo pelos valores da coluna, como um único
    /// passo de desfazer: oculta as que têm um valor fora de `allowed` e
    /// reexibe as que têm um valor de `allowed` que estava todo oculto. As
    /// demais ficam como estão, para o filtro de outra coluna continuar
    /// valendo. Devolve quantas linhas do intervalo ficaram ocultas.
    pub fn apply_filter(&mut self, sheet: u32, range: Range, col: u32, allowed: &[String]) -> Result<u32, String> {
        self.ensure_sheet_open(sheet)?;
        let area = small_area(sheet, range)?;
        let column = to_i32(col)? + 1;
        let mut rows = Vec::new();
        for row in area.row..area.row + area.height {
            let text = self.model.get_formatted_cell_value(sheet, row, column)?;
            let hidden = self.model.get_model().is_row_hidden(sheet, row)?;
            rows.push((text, hidden));
        }
        let was_shown = |text: &String| rows.iter().any(|(other, hidden)| other == text && !hidden);
        let hide: Vec<bool> = rows
            .iter()
            .map(|(text, hidden)| if allowed.contains(text) { *hidden && was_shown(text) } else { true })
            .collect();

        let depth = self.model.undo_depth();
        let mut result = Ok(());
        // Uma chamada por sequência de linhas que mudam para o mesmo estado.
        let changes = |index: usize| hide[index] != rows[index].1;
        let mut start = 0;
        while start < hide.len() && result.is_ok() {
            let mut end = start;
            while end + 1 < hide.len() && hide[end + 1] == hide[start] && changes(end + 1) == changes(start) {
                end += 1;
            }
            if changes(start) {
                let (first, last) = (area.row + start as i32, area.row + end as i32);
                result = self.model.set_rows_hidden(sheet, first, last, hide[start]);
            }
            start = end + 1;
        }
        self.model.group_undo_since(depth);
        result.map(|()| hide.iter().filter(|hidden| **hidden).count() as u32)
    }

    /// O que desenhar numa célula (linha e coluna a partir de um), ou `None`
    /// se ela não tem conteúdo nem estilo.
    /// A célula como a grade a vê (posição a partir de zero).
    pub(crate) fn view_of_cell(&self, sheet: u32, col: u32, row: u32) -> Result<Option<CellView>, String> {
        let (row, col) = to_ironcalc(col, row)?;
        self.cell_view(sheet, row, col)
    }

    fn cell_view(&self, sheet: u32, row: i32, col: i32) -> Result<Option<CellView>, String> {
        let input = self.model.get_cell_content(sheet, row, col)?;
        let display = self.model.get_formatted_cell_value(sheet, row, col)?;
        // O estilo já traz o que a formatação condicional muda (cores, negrito).
        let extended = self.model.get_extended_cell_style(sheet, row, col)?;
        let style = self.cell_style(&extended.style);
        let bar = extended.data_bar.as_ref().map(|bar| DataBarView {
            value: bar.value,
            axis: bar.axis_position,
            color: self.model.resolve_color(if bar.value >= bar.axis_position {
                &bar.positive_color
            } else {
                &bar.negative_color
            }),
        });
        if input.is_empty() && display.is_empty() && style.is_none() && bar.is_none() {
            return Ok(None);
        }
        let kind = match self.model.get_cell_type(sheet, row, col)? {
            CellType::Number => CellKind::Number,
            CellType::ErrorValue => CellKind::Error,
            _ => CellKind::Text,
        };
        Ok(Some(CellView { col: (col - 1) as u32, row: (row - 1) as u32, input, display, kind, style, bar }))
    }

    /// Mescla o intervalo numa célula só, centralizada, como o "Mesclar e
    /// centralizar" do Excel. Falha se mais de uma célula tiver conteúdo.
    pub fn merge(&mut self, sheet: u32, range: Range) -> Result<(), String> {
        self.ensure_unlocked(sheet, range)?;
        self.model.merge_cells_center(&small_area(sheet, range)?)
    }

    /// Desfaz as áreas mescladas que tocam o intervalo.
    pub fn unmerge(&mut self, sheet: u32, range: Range) -> Result<(), String> {
        self.ensure_unlocked(sheet, range)?;
        self.model.unmerge_cells(&area(sheet, range)?)
    }

    /// Desenha (ou remove) bordas finas e pretas no intervalo.
    pub fn set_border(&mut self, sheet: u32, range: Range, kind: BorderKind) -> Result<(), String> {
        self.ensure_unlocked(sheet, range)?;
        let kind = match kind {
            BorderKind::All => "All",
            BorderKind::Outer => "Outer",
            BorderKind::Top => "Top",
            BorderKind::Bottom => "Bottom",
            BorderKind::Left => "Left",
            BorderKind::Right => "Right",
            BorderKind::None => "None",
        };
        // Os campos de `BorderArea` são privados; o IronCalc o constrói a
        // partir de JSON também nos próprios testes.
        let border: BorderArea = serde_json::from_value(serde_json::json!({
            "item": { "style": "thin", "color": "#000000" },
            "type": kind,
        }))
        .map_err(|e| format!("borda inválida: {e}"))?;
        self.model.set_area_with_border(&small_area(sheet, range)?, &border)
    }

    /// Insere ou exclui `count` linhas ou colunas a partir de `index` (a
    /// partir de zero). As fórmulas que apontam para depois acompanham.
    pub fn change_structure(&mut self, sheet: u32, change: Structure, index: u32, count: u32) -> Result<(), String> {
        self.ensure_sheet_open(sheet)?;
        let index = to_i32(index)?.saturating_add(1);
        let count = to_i32(count)?;
        if count < 1 {
            return Err("a quantidade precisa ser de pelo menos um".into());
        }
        // O que foi copiado guarda posições que acabam de mudar.
        self.copied = None;
        let depth = self.model.undo_depth();
        let result = match change {
            Structure::InsertRows => self.model.insert_rows(sheet, index, count),
            Structure::DeleteRows => self.model.delete_rows(sheet, index, count),
            Structure::InsertCols => self.model.insert_columns(sheet, index, count),
            Structure::DeleteCols => self.model.delete_columns(sheet, index, count),
        };
        if result.is_ok() {
            // Os gráficos acompanham (index e count já em base 1 e em i32).
            let rows = matches!(change, Structure::InsertRows | Structure::DeleteRows);
            let insert = matches!(change, Structure::InsertRows | Structure::InsertCols);
            let (index, count) = (index as u32 - 1, count as u32);
            self.charts.retain_mut(|chart| chart.sheet != sheet || chart.follow(rows, index, count, insert));
            self.follow_pivots(sheet, rows, index, count, insert);
            self.follow_notes(sheet, rows, index, count, insert);
            self.follow_sparks(sheet, rows, index, count, insert);
            self.follow_objects(sheet, rows, index, count, insert);
            self.follow_scenarios(sheet, rows, index, count, insert);
            self.follow_groups(sheet, rows, index, count, insert);
            // A mudança e o que as tabelas dinâmicas refizeram voltam juntas no desfazer.
            self.model.group_undo_since(depth);
            self.note_state();
        }
        result
    }

    /// Altera uma propriedade de estilo em todas as células do retângulo.
    pub fn format(&mut self, sheet: u32, range: Range, property: StyleProperty, value: &str) -> Result<(), String> {
        self.ensure_unlocked(sheet, range)?;
        self.model.update_range_style(&area(sheet, range)?, property.path(), value)
    }

    /// Apaga o conteúdo das células do retângulo, mantendo o estilo.
    pub fn clear(&mut self, sheet: u32, range: Range) -> Result<(), String> {
        self.ensure_unlocked(sheet, range)?;
        // Uma linha ou coluna inteira tem milhões de células, quase todas
        // vazias: só a parte com dados precisa ser percorrida.
        let mut area = area(sheet, range)?;
        let used = self.model.get_model().workbook.worksheet(sheet)?.dimension();
        let last_row = (area.row + area.height - 1).min(used.max_row);
        let last_col = (area.column + area.width - 1).min(used.max_column);
        area.row = area.row.max(used.min_row);
        area.column = area.column.max(used.min_column);
        if last_row < area.row || last_col < area.column {
            return Ok(());
        }
        area.height = last_row - area.row + 1;
        area.width = last_col - area.column + 1;
        self.model.range_clear_contents(&area)
    }

    /// Preenche a partir do intervalo até a linha ou coluna `to` (a partir de
    /// zero), como ao arrastar a alça da seleção: continua sequências e
    /// ajusta as referências das fórmulas.
    pub fn fill(&mut self, sheet: u32, range: Range, axis: FillAxis, to: u32) -> Result<(), String> {
        let reach = match axis {
            FillAxis::Rows => {
                let (first, last) = (range.row.min(to), (range.row + range.rows - 1).max(to));
                Range { row: first, rows: last - first + 1, ..range }
            }
            FillAxis::Cols => {
                let (first, last) = (range.col.min(to), (range.col + range.cols - 1).max(to));
                Range { col: first, cols: last - first + 1, ..range }
            }
        };
        self.ensure_unlocked(sheet, reach)?;
        if self.fill_list(sheet, range, axis, to)? {
            return Ok(());
        }
        let source = area(sheet, range)?;
        let to = to_i32(to)?.saturating_add(1);
        match axis {
            FillAxis::Rows => self.model.auto_fill_rows(&source, to),
            FillAxis::Cols => self.model.auto_fill_columns(&source, to),
        }
    }

    /// Copia (ou recorta) o intervalo e devolve o conteúdo como texto separado
    /// por tabulações, para a área de transferência do sistema. Recortar só
    /// apaga a origem na hora de colar.
    pub fn copy(&mut self, sheet: u32, range: Range, cut: bool) -> Result<String, String> {
        let area = area(sheet, range)?;
        self.select(sheet, area.row, area.column, area.row + area.height - 1, area.column + area.width - 1)?;
        // Os campos do resultado são privados no IronCalc, mas ele pode ser
        // serializado; é assim que as outras interfaces do projeto o leem.
        let invalid = |e: serde_json::Error| format!("cópia inválida: {e}");
        let mut clipboard = serde_json::to_value(self.model.copy_to_clipboard()?).map_err(invalid)?;
        let text = clipboard["csv"].as_str().unwrap_or_default().to_string();
        let copied = Copied {
            sheet,
            range: serde_json::from_value(clipboard["range"].take()).map_err(invalid)?,
            data: serde_json::from_value(clipboard["data"].take()).map_err(invalid)?,
            text: text.clone(),
            cut,
        };
        self.copied = Some(copied);
        Ok(text)
    }

    /// Cola a partir da célula dada e devolve o intervalo preenchido, ou
    /// `None` se não havia o que colar.
    ///
    /// `text` é o texto que está na área de transferência do sistema. Se for
    /// o mesmo que o Abacus copiou por último, a colagem leva fórmulas e
    /// estilos; se vier de outro programa, entra como texto separado por
    /// tabulações.
    pub fn paste(
        &mut self,
        sheet: u32,
        col: u32,
        row: u32,
        text: &str,
        html: Option<&str>,
    ) -> Result<Option<Range>, String> {
        {
            let lines: Vec<&str> = text.lines().collect();
            let width = lines.iter().map(|line| line.split('\t').count()).max().unwrap_or(1);
            self.ensure_unlocked(sheet, Range { col, row, cols: width as u32, rows: lines.len().max(1) as u32 })?;
        }
        let (row, col) = to_ironcalc(col, row)?;
        self.select(sheet, row, col, row, col)?;
        match &self.copied {
            Some(copied) if same_text(&copied.text, text) => {
                self.model.paste_from_clipboard(copied.sheet, copied.range, &copied.data, copied.cut)?;
                // O que foi recortado só pode ser colado uma vez.
                if copied.cut {
                    self.copied = None;
                }
            }
            _ if text.trim().is_empty() => return Ok(None),
            _ => {
                let target = Area { sheet, row, column: col, width: 1, height: 1 };
                let depth = self.model.undo_depth();
                self.model.paste_csv_string(&target, text)?;
                if let Some(table) = html.and_then(crate::html_paste::parse_table) {
                    self.style_pasted(sheet, &table)?;
                }
                // O texto e a formatação voltam juntos no desfazer.
                self.model.group_undo_since(depth);
            }
        }
        // O IronCalc deixa selecionado o intervalo que acabou de preencher.
        let [first_row, first_col, last_row, last_col] = self.model.get_selected_view().range;
        Ok(Some(Range {
            col: (first_col - 1) as u32,
            row: (first_row - 1) as u32,
            cols: (last_col - first_col + 1) as u32,
            rows: (last_row - first_row + 1) as u32,
        }))
    }

    /// Aplica a formatação de uma tabela HTML ao intervalo que acabou de ser
    /// colado. Só se as medidas batem com as do texto: do contrário não dá
    /// para saber que célula é qual (mesclagens complicadas, por exemplo).
    fn style_pasted(&mut self, sheet: u32, table: &[Vec<crate::html_paste::PastedCell>]) -> Result<(), String> {
        let [first_row, first_col, last_row, last_col] = self.model.get_selected_view().range;
        let rows = (last_row - first_row + 1) as usize;
        let cols = (last_col - first_col + 1) as usize;
        let table_cols = table.iter().map(Vec::len).max().unwrap_or(0);
        if table.len() != rows || table_cols != cols || rows * cols > MAX_PASTE_STYLED {
            return Ok(());
        }
        self.model.pause_evaluation();
        let result = (|| {
            for (r, line) in table.iter().enumerate() {
                for (c, cell) in line.iter().enumerate().filter(|(_, cell)| cell.is_styled()) {
                    let at =
                        Area { sheet, row: first_row + r as i32, column: first_col + c as i32, width: 1, height: 1 };
                    let mut set = |path: &str, value: &str| self.model.update_range_style(&at, path, value);
                    if cell.bold {
                        set("font.b", "true")?;
                    }
                    if cell.italic {
                        set("font.i", "true")?;
                    }
                    if cell.underline {
                        set("font.u", "true")?;
                    }
                    if cell.strike {
                        set("font.strike", "true")?;
                    }
                    if let Some(color) = &cell.color {
                        set("font.color", color)?;
                    }
                    if let Some(fill) = &cell.fill {
                        set("fill.color", fill)?;
                    }
                    if let Some(align) = cell.align {
                        set("alignment.horizontal", align)?;
                    }
                }
            }
            Ok(())
        })();
        self.model.resume_evaluation();
        result
    }

    /// Seleciona um intervalo no IronCalc, que copia e cola sempre a seleção.
    pub(crate) fn select(
        &mut self,
        sheet: u32,
        row: i32,
        col: i32,
        last_row: i32,
        last_col: i32,
    ) -> Result<(), String> {
        self.model.set_selected_sheet(sheet)?;
        self.model.set_selected_cell(row, col)?;
        self.model.set_selected_range(row, col, last_row, last_col)
    }

    /// Reduz o estilo do IronCalc ao que a grade desenha. `None` se for o padrão.
    fn cell_style(&self, style: &Style) -> Option<CellStyle> {
        let color = |color: &Color| Some(self.model.resolve_color(color)).filter(|hex| !hex.is_empty());
        let align = match style.alignment.as_ref().map(|a| &a.horizontal) {
            Some(HorizontalAlignment::Left) => Some(Align::Left),
            Some(HorizontalAlignment::Center | HorizontalAlignment::CenterContinuous) => Some(Align::Center),
            Some(HorizontalAlignment::Right) => Some(Align::Right),
            _ => None,
        };
        let border = |item: &Option<BorderItem>| {
            item.as_ref().map(|item| BorderLine {
                color: color(&item.color).unwrap_or_else(|| "#000000".to_string()),
                width: match item.style {
                    BorderStyle::Thin | BorderStyle::Dotted | BorderStyle::SlantDashDot => 1,
                    BorderStyle::Medium
                    | BorderStyle::MediumDashed
                    | BorderStyle::MediumDashDot
                    | BorderStyle::MediumDashDotDot => 2,
                    BorderStyle::Thick | BorderStyle::Double => 3,
                },
                dashed: !matches!(
                    item.style,
                    BorderStyle::Thin | BorderStyle::Medium | BorderStyle::Thick | BorderStyle::Double
                ),
            })
        };
        let valign = match style.alignment.as_ref().map(|a| &a.vertical) {
            Some(VerticalAlignment::Top) => Some(VAlign::Top),
            Some(VerticalAlignment::Center | VerticalAlignment::Distributed | VerticalAlignment::Justify) => {
                Some(VAlign::Center)
            }
            _ => None,
        };
        // O tamanho é relativo à fonte padrão da pasta, que é 11 num arquivo
        // do Excel e 12 numa pasta nova do IronCalc.
        let base = self.base_font_size();
        let size = Some((style.font.sz.max(1) * 100 / base).clamp(10, 2000) as u16).filter(|size| *size != 100);
        let cell_style = CellStyle {
            bold: style.font.b,
            italic: style.font.i,
            underline: style.font.u,
            strike: style.font.strike,
            color: color(&style.font.color),
            fill: color(&style.fill.color),
            align,
            valign,
            size,
            wrap: style.alignment.as_ref().is_some_and(|a| a.wrap_text),
            font: Some(style.font.name.clone()).filter(|name| {
                self.model.get_model().workbook.styles.fonts.first().is_none_or(|base| base.name != *name)
            }),
            num_fmt: Some(style.num_fmt.clone()).filter(|fmt| !fmt.eq_ignore_ascii_case("general")),
            borders: [
                border(&style.border.top),
                border(&style.border.right),
                border(&style.border.bottom),
                border(&style.border.left),
            ],
        };
        (cell_style != CellStyle::default()).then_some(cell_style)
    }

    /// Tamanho da fonte padrão da pasta: 11 num arquivo do Excel, 12 numa pasta nova do IronCalc.
    fn base_font_size(&self) -> i32 {
        self.model.get_model().workbook.styles.fonts.first().map_or(12, |font| font.sz).max(1)
    }

    /// Aplica de uma vez o estilo de uma célula ao intervalo (o pincel de formatação).
    pub fn paint(&mut self, sheet: u32, range: Range, style: &PaintStyle) -> Result<(), String> {
        self.ensure_unlocked(sheet, range)?;
        let area = area(sheet, range)?;
        let depth = self.model.undo_depth();
        let mut set = |path: &str, value: &str| self.model.update_range_style(&area, path, value);
        set("font.b", &style.bold.to_string())?;
        set("font.i", &style.italic.to_string())?;
        set("font.u", &style.underline.to_string())?;
        set("font.strike", &style.strike.to_string())?;
        set("font.color", &style.color)?;
        set("fill.color", &style.fill)?;
        set("alignment.horizontal", &style.align)?;
        set("alignment.vertical", &style.valign)?;
        set("alignment.wrap_text", &style.wrap.to_string())?;
        set("num_fmt", &style.num_fmt)?;
        if style.pt > 0 {
            set("font.size", &style.pt.to_string())?;
        }
        if !style.font.trim().is_empty() {
            set("font.name", &style.font)?;
        }
        self.model.group_undo_since(depth);
        Ok(())
    }

    /// Formata o intervalo como uma tabela: a primeira linha é o cabeçalho
    /// (negrito, cores) e as linhas de dados alternam fundo, num passo só do
    /// desfazer. Substitui o fundo e o negrito do que já havia ali.
    pub fn format_as_table(&mut self, sheet: u32, range: Range, style: &TableStyle) -> Result<(), String> {
        self.ensure_unlocked(sheet, range)?;
        if range.rows < 2 || range.cols < 1 {
            return Err("selecione pelo menos o cabeçalho e uma linha de dados".into());
        }
        if u64::from(range.rows) * u64::from(range.cols) > 200_000 {
            return Err("a tabela é grande demais para formatar de uma vez".into());
        }
        let depth = self.model.undo_depth();
        let result = (|| {
            let header = Range { rows: 1, ..range };
            let data = Range { row: range.row + 1, rows: range.rows - 1, ..range };
            self.format(sheet, data, StyleProperty::Fill, "")?;
            self.format(sheet, data, StyleProperty::Bold, "false")?;
            if style.header_fill.is_empty() {
                self.format(sheet, header, StyleProperty::Fill, "")?;
            } else {
                self.format(sheet, header, StyleProperty::Fill, &style.header_fill)?;
            }
            self.format(sheet, header, StyleProperty::Color, &style.header_text)?;
            self.format(sheet, header, StyleProperty::Bold, "true")?;
            if !style.band_fill.is_empty() {
                for offset in (0..data.rows).step_by(2) {
                    let band = Range { row: data.row + offset, rows: 1, ..data };
                    self.format(sheet, band, StyleProperty::Fill, &style.band_fill)?;
                }
            }
            if style.borders {
                self.set_border(sheet, range, BorderKind::Outer)?;
                self.set_border(sheet, header, BorderKind::Bottom)?;
            }
            Ok(())
        })();
        self.model.group_undo_since(depth);
        result
    }

    /// Desfaz a última edição, se houver.
    pub fn undo(&mut self) -> Result<(), String> {
        if self.model.can_undo() {
            self.model.undo()?;
            self.restore_state();
        }
        Ok(())
    }

    /// Refaz a última edição desfeita, se houver.
    pub fn redo(&mut self) -> Result<(), String> {
        if self.model.can_redo() {
            self.model.redo()?;
            self.restore_state();
        }
        Ok(())
    }
}

/// Colunas e linhas de uma planilha, iguais às do Excel.
pub(crate) const MAX_COLS: i32 = 16_384;
pub(crate) const MAX_ROWS: i32 = 1_048_576;
/// Acima disso a colagem leva só o texto, sem a formatação.
const MAX_PASTE_STYLED: usize = 20_000;

/// Tamanhos de colunas (ou linhas) a partir de `first`, até cobrir `extent`
/// pixels, chegar ao fim da planilha ou atingir `limit` itens.
fn sizes(
    first: i32,
    last: i32,
    limit: usize,
    extent: f64,
    size_of: impl Fn(i32) -> Result<f64, String>,
) -> Result<Vec<f64>, String> {
    let mut sizes = Vec::new();
    let mut covered = 0.0;
    for index in first..=last {
        let size = size_of(index)?;
        sizes.push(size);
        covered += size;
        if covered >= extent || sizes.len() >= limit {
            break;
        }
    }
    Ok(sizes)
}

/// Texto de um arquivo: UTF-8 (sem o BOM) ou, se não for, Windows-1252, como
/// os CSV que o Excel antigo grava.
fn decode_text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => bytes.iter().map(|&byte| windows_1252(byte)).collect(),
    }
}

/// O caractere de um byte do Windows-1252. Os bytes de 0x80 a 0x9F diferem do Latin-1.
fn windows_1252(byte: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}', '\u{90}', '‘',
        '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9F => HIGH[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

/// O separador que aparece mais na primeira linha, fora das aspas. Em empate
/// vale `;`, depois tabulação, depois vírgula; sem nenhum, vírgula.
fn detect_delimiter(text: &str) -> char {
    let mut counts = [0usize; 3];
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            '\n' if !quoted => break,
            ';' if !quoted => counts[0] += 1,
            '\t' if !quoted => counts[1] += 1,
            ',' if !quoted => counts[2] += 1,
            _ => {}
        }
    }
    let best = counts.iter().copied().max().unwrap_or(0);
    match counts.iter().position(|&count| count == best && best > 0) {
        Some(0) => ';',
        Some(1) => '\t',
        _ => ',',
    }
}

/// Lê CSV (RFC 4180): campos entre aspas podem ter o separador, quebras de
/// linha e aspas duplicadas. Uma linha em branco no fim do arquivo é ignorada.
fn parse_csv(text: &str, delimiter: char) -> Vec<Vec<String>> {
    let mut records = Vec::new();
    let mut record = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    let mut pending = false;
    while let Some(c) = chars.next() {
        pending = true;
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' && field.is_empty() {
            quoted = true;
        } else if c == delimiter {
            record.push(std::mem::take(&mut field));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            record.push(std::mem::take(&mut field));
            records.push(std::mem::take(&mut record));
            pending = false;
        } else {
            field.push(c);
        }
    }
    if pending {
        record.push(field);
        records.push(record);
    }
    records
}

/// Escreve CSV: campos com o separador, aspas ou quebra de linha vão entre
/// aspas; as linhas terminam em CRLF.
fn write_csv<'a>(records: impl Iterator<Item = &'a [String]>, delimiter: char) -> String {
    let mut out = String::new();
    for record in records {
        for (index, field) in record.iter().enumerate() {
            if index > 0 {
                out.push(delimiter);
            }
            if field.contains([delimiter, '"', '\n', '\r']) {
                out.push('"');
                out.push_str(&field.replace('"', "\"\""));
                out.push('"');
            } else {
                out.push_str(field);
            }
        }
        out.push_str("\r\n");
    }
    out
}

/// Posição (em bytes) e tamanho do primeiro trecho de `text` igual a `query`,
/// sem diferenciar maiúsculas de minúsculas.
fn find_ignoring_case(text: &str, query: &str) -> Option<(usize, usize)> {
    if query.is_empty() {
        return None;
    }
    let lower = |c: char| c.to_lowercase();
    text.char_indices().find_map(|(start, _)| {
        let mut rest = text[start..].chars();
        let mut length = 0;
        for expected in query.chars() {
            let found = rest.next()?;
            if !lower(found).eq(lower(expected)) {
                return None;
            }
            length += found.len_utf8();
        }
        Some((start, length))
    })
}

/// Troca todas as ocorrências de `query` em `text`, sem diferenciar
/// maiúsculas de minúsculas. `None` se não houver nenhuma.
fn replace_ignoring_case(text: &str, query: &str, replacement: &str) -> Option<String> {
    let mut result = String::new();
    let mut rest = text;
    let mut replaced = false;
    while let Some((start, length)) = find_ignoring_case(rest, query) {
        result.push_str(&rest[..start]);
        result.push_str(replacement);
        rest = &rest[start + length..];
        replaced = true;
    }
    result.push_str(rest);
    replaced.then_some(result)
}

/// Ordem de classificação entre dois valores: números, depois textos (sem
/// diferenciar maiúsculas), depois lógicos; vazios sempre por último, mesmo
/// na ordem decrescente.
fn compare_values(a: &CellValue, b: &CellValue, descending: bool) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let rank = |value: &CellValue| match value {
        CellValue::Number(_) => 0,
        CellValue::String(_) => 1,
        CellValue::Boolean(_) => 2,
        CellValue::None => 3,
    };
    if matches!(a, CellValue::None) || matches!(b, CellValue::None) {
        return rank(a).cmp(&rank(b));
    }
    let order = match (a, b) {
        (CellValue::Number(x), CellValue::Number(y)) => x.partial_cmp(y).unwrap_or(Ordering::Equal),
        (CellValue::String(x), CellValue::String(y)) => x.to_lowercase().cmp(&y.to_lowercase()),
        (CellValue::Boolean(x), CellValue::Boolean(y)) => x.cmp(y),
        _ => rank(a).cmp(&rank(b)),
    };
    if descending { order.reverse() } else { order }
}

/// Compara dois textos de área de transferência, ignorando o tipo de quebra
/// de linha e os espaços nas pontas, que mudam de um programa para outro.
fn same_text(a: &str, b: &str) -> bool {
    let normalize = |text: &str| text.replace("\r\n", "\n").trim().to_string();
    normalize(a) == normalize(b)
}

/// Como [`area`], mas recusa intervalos enormes (como uma coluna inteira)
/// para as operações que o IronCalc faz célula por célula.
fn small_area(sheet: u32, range: Range) -> Result<Area, String> {
    const LIMIT: u64 = 100_000;
    if u64::from(range.cols) * u64::from(range.rows) > LIMIT {
        return Err("o intervalo é grande demais para esta operação; selecione menos células".into());
    }
    area(sheet, range)
}

/// Aceita larguras e alturas entre 1 e 2000 pixels.
fn check_size(size: f64) -> Result<f64, String> {
    if (1.0..=2000.0).contains(&size) { Ok(size) } else { Err(format!("tamanho inválido: {size}")) }
}

/// Converte um retângulo da interface para a área do IronCalc.
pub(crate) fn area(sheet: u32, range: Range) -> Result<Area, String> {
    if range.cols == 0 || range.rows == 0 {
        return Err("o intervalo está vazio".into());
    }
    let (row, column) = to_ironcalc(range.col, range.row)?;
    let (width, height) = (to_i32(range.cols)?, to_i32(range.rows)?);
    if column.saturating_add(width - 1) > MAX_COLS || row.saturating_add(height - 1) > MAX_ROWS {
        return Err("o intervalo passa do fim da planilha".into());
    }
    Ok(Area { sheet, row, column, width, height })
}

fn to_i32(value: u32) -> Result<i32, String> {
    i32::try_from(value).map_err(|_| format!("valor fora da planilha: {value}"))
}

/// Converte coluna e linha a partir de zero para (linha, coluna) a partir de um.
pub(crate) fn to_ironcalc(col: u32, row: u32) -> Result<(i32, i32), String> {
    Ok((to_i32(row)?.saturating_add(1), to_i32(col)?.saturating_add(1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Preenche células da primeira planilha, dadas como (coluna, linha,
    /// texto) a partir de zero.
    fn engine(cells: &[(u32, u32, &str)]) -> Engine {
        let mut engine = Engine::new().unwrap();
        for (col, row, input) in cells {
            engine.set_cell(0, *col, *row, input).unwrap();
        }
        engine
    }

    fn cell_in(engine: &Engine, sheet: u32, col: u32, row: u32) -> Option<CellView> {
        // A tela pode trazer mais células (congeladas, ou vizinhas de uma
        // linha oculta): fica só a que foi pedida.
        let cells = engine.view(sheet, col, row, 1.0, 1.0).unwrap().cells;
        cells.into_iter().find(|cell| cell.col == col && cell.row == row)
    }

    fn cell(engine: &Engine, col: u32, row: u32) -> Option<CellView> {
        cell_in(engine, 0, col, row)
    }

    fn shown(engine: &Engine, col: u32, row: u32) -> String {
        cell(engine, col, row).map(|c| c.display).unwrap_or_default()
    }

    /// Aplica um estilo a uma célula da primeira planilha.
    fn set_style(engine: &mut Engine, col: u32, row: u32, property: StyleProperty, value: &str) {
        engine.format(0, Range { col, row, cols: 1, rows: 1 }, property, value).unwrap();
    }

    /// Caminho de arquivo temporário exclusivo deste teste.
    fn temp_xlsx(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("abaco-{}-{name}.xlsx", std::process::id()))
    }

    #[test]
    fn financial_report() {
        // Colunas B, C, D nas linhas 3 e 4, mais os totais na linha 8.
        let e = engine(&[
            (0, 2, "Janeiro"),
            (1, 2, "18.500,00"),
            (2, 2, "9.200,00"),
            (3, 2, "=B3-C3"),
            (1, 3, "22.400,00"),
            (2, 3, "11.800,00"),
            (3, 3, "=B4-C4"),
            (1, 7, "=SOMA(B3:B6)"),
            (3, 7, "=SOMA(D3:D6)"),
        ]);
        assert_eq!(shown(&e, 3, 2), "9.300,00");
        assert_eq!(shown(&e, 3, 3), "10.600,00");
        assert_eq!(shown(&e, 1, 7), "40.900,00");
        assert_eq!(shown(&e, 3, 7), "19.900,00");
    }

    #[test]
    fn speaks_brazilian_portuguese() {
        let mut e = engine(&[
            (0, 0, "R$ 10,50"),
            (1, 0, "=A1*2"),
            (2, 0, "=SE(A1>10; \"caro\"; \"barato\")"),
            (3, 0, "=MÉDIA(A1:B1)"),
            (4, 0, "=NÃOEXISTE(1)"),
            (5, 0, "=VERDADEIRO"),
            (6, 0, "=SUM(A1:B1)"),
            (7, 0, "15/03/2026"),
        ]);
        // Moeda digitada vira número, e a fórmula herda o formato.
        let typed = cell(&e, 0, 0).unwrap();
        assert_eq!((typed.display.as_str(), &typed.kind), ("R$10,50", &CellKind::Number));
        assert_eq!(shown(&e, 1, 0), "R$21,00");
        assert_eq!(shown(&e, 2, 0), "caro");
        assert_eq!(shown(&e, 3, 0), "R$15,75");
        assert_eq!(shown(&e, 4, 0), "#NOME?");
        assert_eq!(shown(&e, 5, 0), "VERDADEIRO");
        // O nome em inglês não vale: o idioma das fórmulas é o português.
        assert_eq!(shown(&e, 6, 0), "#NOME?");
        assert_eq!(cell(&e, 7, 0).unwrap().kind, CellKind::Number);
        assert_eq!(shown(&e, 7, 0), "15/03/2026");

        assert_eq!(e.sheets()[0].name, "Planilha1");
        e.add_sheet().unwrap();
        assert_eq!(e.sheets()[1].name, "Planilha2");
    }

    #[test]
    fn view_reports_input_display_and_kind() {
        let e = engine(&[(0, 0, "Janeiro"), (1, 0, "1,5"), (2, 0, "=B1*2"), (3, 0, "=B1/0")]);
        let text = cell(&e, 0, 0).unwrap();
        assert_eq!((text.input.as_str(), text.display.as_str(), &text.kind), ("Janeiro", "Janeiro", &CellKind::Text));
        assert_eq!(text.style, None);
        let formula = cell(&e, 2, 0).unwrap();
        assert_eq!(
            (formula.input.as_str(), formula.display.as_str(), &formula.kind),
            ("=B1*2", "3", &CellKind::Number)
        );
        let error = cell(&e, 3, 0).unwrap();
        assert_eq!((error.display.as_str(), &error.kind), ("#DIV/0!", &CellKind::Error));
    }

    #[test]
    fn view_returns_only_cells_inside_the_window() {
        let e = engine(&[(0, 0, "1"), (5, 5, "2"), (20, 40, "3")]);
        // Com os tamanhos padrão (90 x 25 pixels), 900 x 250 são 10 colunas e 10 linhas.
        let positions = |first_col, first_row, cols: f64, rows: f64| {
            let view = e.view(0, first_col, first_row, cols * 90.0, rows * 25.0).unwrap();
            assert_eq!((view.col_widths.len(), view.row_heights.len()), (cols as usize, rows as usize));
            view.cells.into_iter().map(|c| (c.col, c.row)).collect::<Vec<_>>()
        };
        assert_eq!(positions(0, 0, 10.0, 10.0), [(0, 0), (5, 5)]);
        assert_eq!(positions(5, 5, 30.0, 40.0), [(5, 5), (20, 40)]);
        assert_eq!(positions(6, 6, 5.0, 5.0), []);
        assert_eq!(positions(100, 100, 10.0, 10.0), []);
    }

    #[test]
    fn empty_input_clears_the_cell() {
        let mut e = engine(&[(0, 0, "10"), (1, 0, "=A1*2")]);
        assert_eq!(shown(&e, 1, 0), "20");
        e.set_cell(0, 0, 0, "   ").unwrap();
        assert!(cell(&e, 0, 0).is_none());
        assert_eq!(shown(&e, 1, 0), "0");
    }

    #[test]
    fn undo_and_redo() {
        let mut e = engine(&[(0, 0, "10")]);
        e.set_cell(0, 0, 0, "25").unwrap();
        e.undo().unwrap();
        assert_eq!(shown(&e, 0, 0), "10");
        e.redo().unwrap();
        assert_eq!(shown(&e, 0, 0), "25");
        // Sem nada para refazer, não é erro.
        e.redo().unwrap();
        assert_eq!(shown(&e, 0, 0), "25");
    }

    #[test]
    fn modern_excel_features() {
        let e = engine(&[(0, 0, "=LET(x;2;x*3)"), (1, 0, "=LAMBDA(x;x+1)(2)"), (2, 0, "=SEQUÊNCIA(3)")]);
        assert_eq!(shown(&e, 0, 0), "6");
        assert_eq!(shown(&e, 1, 0), "3");
        // Matriz dinâmica: o resultado transborda para as células de baixo.
        assert_eq!([shown(&e, 2, 0), shown(&e, 2, 1), shown(&e, 2, 2)], ["1", "2", "3"]);
    }

    #[test]
    fn rejects_positions_outside_the_sheet() {
        let mut e = Engine::new().unwrap();
        assert!(e.set_cell(0, 16_384, 0, "1").is_err());
        assert!(e.set_cell(0, 0, 1_048_576, "1").is_err());
        assert!(e.set_cell(0, 16_383, 1_048_575, "1").is_ok());
        assert!(e.set_cell(7, 0, 0, "1").is_err());
        assert!(e.view(7, 0, 0, 900.0, 250.0).is_err());
    }

    #[test]
    fn sheets_are_independent_and_can_reference_each_other() {
        let mut e = engine(&[(0, 0, "10")]);
        assert_eq!(e.sheets().len(), 1);

        let second = e.add_sheet().unwrap();
        assert_eq!(second, 1);
        let names: Vec<String> = e.sheets().into_iter().map(|s| s.name).collect();
        assert_eq!(names.len(), 2);

        assert!(cell_in(&e, second, 0, 0).is_none());
        e.set_cell(second, 0, 0, &format!("={}!A1*3", names[0])).unwrap();
        assert_eq!(cell_in(&e, second, 0, 0).unwrap().display, "30");
        // A primeira planilha não mudou.
        assert_eq!(shown(&e, 0, 0), "10");
    }

    #[test]
    fn view_reports_styles() {
        let mut e = engine(&[(0, 0, "Total"), (1, 0, "5")]);
        set_style(&mut e, 0, 0, StyleProperty::Bold, "true");
        set_style(&mut e, 0, 0, StyleProperty::Color, "#0F6B30");
        set_style(&mut e, 0, 0, StyleProperty::Fill, "#E3F4E6");
        set_style(&mut e, 0, 0, StyleProperty::Align, "center");
        // Célula vazia, só com cor de fundo.
        set_style(&mut e, 3, 3, StyleProperty::Fill, "#E7E5FB");

        let total = cell(&e, 0, 0).unwrap().style.unwrap();
        assert!(total.bold && !total.italic);
        assert_eq!(total.color.as_deref(), Some("#0F6B30"));
        assert_eq!(total.fill.as_deref(), Some("#E3F4E6"));
        assert_eq!(total.align, Some(Align::Center));

        assert_eq!(cell(&e, 1, 0).unwrap().style, None);

        let filled = cell(&e, 3, 3).unwrap();
        assert_eq!((filled.input.as_str(), filled.display.as_str()), ("", ""));
        assert_eq!(filled.style.unwrap().fill.as_deref(), Some("#E7E5FB"));
    }

    #[test]
    fn view_reports_column_and_row_sizes() {
        let mut e = Engine::new().unwrap();
        e.model.set_columns_width(0, 2, 2, 200.0).unwrap();
        e.model.set_rows_height(0, 1, 1, 60.0).unwrap();

        let view = e.view(0, 0, 0, 300.0, 100.0).unwrap();
        // 90 + 200 + 90 cobrem 300 pixels; 60 + 25 + 25 cobrem 100.
        assert_eq!(view.col_widths, [90.0, 200.0, 90.0]);
        assert_eq!(view.row_heights, [60.0, 25.0, 25.0]);

        // A última coluna e a última linha da planilha encerram a tela.
        let end = e.view(0, 16_383, 1_048_575, 300.0, 100.0).unwrap();
        assert_eq!((end.col_widths.len(), end.row_heights.len()), (1, 1));
    }

    #[test]
    fn resizes_columns_and_rows() {
        let mut e = Engine::new().unwrap();
        e.set_col_width(0, 1, 160.0).unwrap();
        e.set_row_height(0, 2, 40.0).unwrap();
        let view = e.view(0, 0, 0, 300.0, 80.0).unwrap();
        assert_eq!(view.col_widths, [90.0, 160.0, 90.0]);
        assert_eq!(view.row_heights, [25.0, 25.0, 40.0]);

        e.undo().unwrap();
        assert_eq!(e.view(0, 0, 0, 300.0, 80.0).unwrap().row_heights, [25.0, 25.0, 25.0, 25.0]);

        for bad in [0.0, -5.0, 5000.0, f64::NAN] {
            assert!(e.set_col_width(0, 0, bad).is_err(), "{bad}");
            assert!(e.set_row_height(0, 0, bad).is_err(), "{bad}");
        }
        assert!(e.set_col_width(0, 16_384, 100.0).is_err());
    }

    #[test]
    fn renames_and_deletes_sheets() {
        let mut e = engine(&[(0, 0, "10")]);
        let second = e.add_sheet().unwrap();
        e.rename_sheet(0, "  Receitas ").unwrap();
        e.set_cell(second, 0, 0, "=Receitas!A1*2").unwrap();
        assert_eq!(e.sheets()[0].name, "Receitas");
        assert_eq!(cell_in(&e, second, 0, 0).unwrap().display, "20");

        assert!(e.rename_sheet(0, "   ").is_err());
        let other = e.sheets()[1].name.clone();
        assert!(e.rename_sheet(0, &other).is_err(), "nome repetido");
        assert!(e.rename_sheet(9, "X").is_err());

        e.delete_sheet(second).unwrap();
        assert_eq!(e.sheets().len(), 1);
        assert!(e.delete_sheet(0).is_err(), "não exclui a última planilha");
        assert!(e.delete_sheet(9).is_err());

        e.undo().unwrap();
        assert_eq!(e.sheets().len(), 2);
    }

    #[test]
    fn formats_a_range() {
        let mut e = engine(&[(0, 0, "0,5"), (1, 0, "1234,5"), (0, 1, "texto")]);
        let range = Range { col: 0, row: 0, cols: 2, rows: 2 };
        e.format(0, range, StyleProperty::Bold, "true").unwrap();
        e.format(0, range, StyleProperty::Fill, "#E7E5FB").unwrap();
        for (col, row) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let style = cell(&e, col, row).unwrap().style.unwrap();
            assert!(style.bold, "{col},{row}");
            assert_eq!(style.fill.as_deref(), Some("#E7E5FB"));
        }
        // Fora do intervalo nada muda.
        assert!(cell(&e, 2, 0).is_none());

        e.format(0, Range { col: 0, row: 0, cols: 1, rows: 1 }, StyleProperty::Format, "0.00%").unwrap();
        assert_eq!(shown(&e, 0, 0), "50,00%");
        e.format(0, Range { col: 1, row: 0, cols: 1, rows: 1 }, StyleProperty::Format, "\"R$\" #,##0.00").unwrap();
        assert_eq!(shown(&e, 1, 0), "R$ 1.234,50");

        // Vazio remove a cor; "false" desliga o negrito.
        e.format(0, range, StyleProperty::Fill, "").unwrap();
        e.format(0, range, StyleProperty::Bold, "false").unwrap();
        assert_eq!(cell(&e, 0, 1).unwrap().style, None);

        assert!(e.format(0, range, StyleProperty::Align, "diagonal").is_err());
        assert!(e.format(0, Range { col: 0, row: 0, cols: 0, rows: 1 }, StyleProperty::Bold, "true").is_err());
        assert!(e.format(0, Range { col: 16_383, row: 0, cols: 2, rows: 1 }, StyleProperty::Bold, "true").is_err());
    }

    #[test]
    fn clears_a_range_but_keeps_styles() {
        let mut e = engine(&[(0, 0, "1"), (1, 0, "2"), (2, 0, "3"), (0, 1, "=A1+C1")]);
        set_style(&mut e, 0, 0, StyleProperty::Bold, "true");
        e.clear(0, Range { col: 0, row: 0, cols: 2, rows: 1 }).unwrap();
        let cleared = cell(&e, 0, 0).unwrap();
        assert_eq!(cleared.input, "");
        assert!(cleared.style.unwrap().bold);
        assert!(cell(&e, 1, 0).is_none());
        assert_eq!(shown(&e, 2, 0), "3");
        assert_eq!(shown(&e, 0, 1), "3");
        e.undo().unwrap();
        assert_eq!(shown(&e, 0, 1), "4");
    }

    fn range(col: u32, row: u32, cols: u32, rows: u32) -> Range {
        Range { col, row, cols, rows }
    }

    #[test]
    fn frozen_panes_stay_on_screen() {
        let mut e = engine(&[(0, 0, "canto"), (5, 0, "topo"), (0, 30, "lado"), (5, 30, "meio")]);
        e.set_frozen(0, 1, 2).unwrap();

        // Rolando para longe, a primeira coluna e as duas primeiras linhas continuam.
        let view = e.view(0, 5, 30, 300.0, 100.0).unwrap();
        assert_eq!((view.frozen_cols, view.frozen_rows), (1, 2));
        // 90 da coluna congelada + 210 de rolagem; 50 das linhas congeladas + 50.
        assert_eq!(view.col_widths, [90.0, 90.0, 90.0, 90.0]);
        assert_eq!(view.row_heights, [25.0, 25.0, 25.0, 25.0]);
        let mut shown: Vec<(u32, u32, String)> = view.cells.into_iter().map(|c| (c.col, c.row, c.display)).collect();
        shown.sort();
        assert_eq!(
            shown,
            [(0, 0, "canto".into()), (0, 30, "lado".into()), (5, 0, "topo".into()), (5, 30, "meio".into())]
        );

        // A parte que rola nunca começa dentro da congelada.
        let start = e.view(0, 0, 0, 300.0, 100.0).unwrap();
        assert_eq!(start.col_widths.len(), 4);
        assert_eq!(start.cells.iter().filter(|c| c.display == "canto").count(), 1);

        // Congelar é um passo só de desfazer.
        e.undo().unwrap();
        assert_eq!(e.view(0, 5, 30, 300.0, 100.0).unwrap().frozen_cols, 0);
        assert_eq!(e.view(0, 5, 30, 300.0, 100.0).unwrap().frozen_rows, 0);
    }

    #[test]
    fn hides_and_shows_rows_and_columns() {
        let mut e = engine(&[(0, 0, "a"), (1, 0, "b"), (2, 0, "c")]);
        e.set_hidden(0, Axis::Cols, 1, 1, true).unwrap();
        e.set_hidden(0, Axis::Rows, 2, 2, true).unwrap();
        let view = e.view(0, 0, 0, 270.0, 100.0).unwrap();
        // A coluna oculta tem largura zero e a tela busca mais uma para compensar.
        assert_eq!(view.col_widths, [90.0, 0.0, 90.0, 90.0]);
        assert_eq!(view.row_heights, [25.0, 25.0, 0.0, 0.0, 25.0, 25.0]);

        e.set_hidden(0, Axis::Cols, 0, 3, false).unwrap();
        assert_eq!(e.view(0, 0, 0, 270.0, 100.0).unwrap().col_widths, [90.0, 90.0, 90.0]);
        e.undo().unwrap();
        assert_eq!(e.view(0, 0, 0, 270.0, 100.0).unwrap().col_widths[1], 0.0);
        assert!(e.set_hidden(0, Axis::Rows, 0, 0, true).is_err());

        // Reexibir a planilha inteira mexe só no que está oculto, de uma vez.
        e.set_hidden(0, Axis::Rows, 7, 1, true).unwrap();
        e.set_hidden(0, Axis::Rows, 0, MAX_ROWS as u32, false).unwrap();
        e.set_hidden(0, Axis::Cols, 0, MAX_COLS as u32, false).unwrap();
        let all = e.view(0, 0, 0, 270.0, 250.0).unwrap();
        assert!(all.row_heights.iter().chain(&all.col_widths).all(|size| *size > 0.0));
        e.undo().unwrap();
        e.undo().unwrap();
        let back = e.view(0, 0, 0, 270.0, 250.0).unwrap();
        assert_eq!(back.row_heights[..8], [25.0, 25.0, 0.0, 0.0, 25.0, 25.0, 25.0, 0.0]);
        assert_eq!(back.col_widths[1], 0.0);
        assert!(e.set_hidden(0, Axis::Rows, 0, MAX_ROWS as u32, true).is_err());
    }

    #[test]
    fn finds_and_replaces() {
        let mut e = engine(&[
            (0, 0, "Ana Lima"),
            (1, 0, "ana@exemplo.com"),
            (0, 1, "Bruno"),
            (1, 1, "=A1&\" e Ana\""),
            (0, 2, "1500"),
            (1, 2, "=A3*2"),
        ]);
        let cells = |found: Vec<CellPos>| found.into_iter().map(|c| (c.col, c.row)).collect::<Vec<_>>();
        // Sem diferenciar maiúsculas, em ordem de leitura, olhando o que foi
        // digitado e o que é mostrado.
        assert_eq!(cells(e.find(0, "ANA").unwrap()), [(0, 0), (1, 0), (1, 1)]);
        assert_eq!(cells(e.find(0, "3000").unwrap()), [(1, 2)]);
        assert_eq!(cells(e.find(0, "não tem").unwrap()), []);
        assert_eq!(cells(e.find(0, "").unwrap()), []);

        assert!(e.replace(0, 0, 0, "ana", "Bia").unwrap());
        assert_eq!(shown(&e, 0, 0), "Bia Lima");
        // O 3000 só existe no resultado da fórmula: não há o que trocar.
        assert!(!e.replace(0, 1, 2, "3000", "1").unwrap());
        assert_eq!(cell(&e, 1, 2).unwrap().input, "=A3*2");

        let changed = e.replace_all(0, "ana", "Eva").unwrap();
        assert_eq!(changed, 2);
        assert_eq!(shown(&e, 1, 0), "Eva@exemplo.com");
        assert_eq!(shown(&e, 1, 1), "Bia Lima e Eva");
        // Trocar tudo se desfaz de uma vez.
        e.undo().unwrap();
        assert_eq!(shown(&e, 1, 0), "ana@exemplo.com");
        assert_eq!(cell(&e, 1, 1).unwrap().input, "=A1&\" e Ana\"");
        assert_eq!(shown(&e, 0, 0), "Bia Lima");
    }

    #[test]
    fn text_search_helpers() {
        assert_eq!(find_ignoring_case("São Paulo", "PAULO"), Some((5, 5)));
        assert_eq!(find_ignoring_case("MÉDIA", "édi"), Some((1, 4)));
        assert_eq!(find_ignoring_case("abc", "abcd"), None);
        assert_eq!(replace_ignoring_case("Ana e ana", "ANA", "Bia").as_deref(), Some("Bia e Bia"));
        assert_eq!(replace_ignoring_case("aaa", "aa", "b").as_deref(), Some("ba"));
        assert_eq!(replace_ignoring_case("abc", "x", "y"), None);
    }

    /// Tabela usada nos testes de classificar e filtrar, a partir de B2.
    fn people() -> Engine {
        engine(&[
            (1, 1, "Nome"),
            (2, 1, "Idade"),
            (3, 1, "Dobro"),
            (1, 2, "Carla"),
            (2, 2, "30"),
            (3, 2, "=C3*2"),
            (1, 3, "ana"),
            (2, 3, "25"),
            (3, 3, "=C4*2"),
            (1, 4, "Bruno"),
            (2, 4, "41"),
            (3, 4, "=C5*2"),
            (1, 5, "Davi"),
            (2, 5, "25"),
            (3, 5, "=C6*2"),
            (6, 1, "longe"),
        ])
    }

    fn column(e: &Engine, col: u32, rows: std::ops::Range<u32>) -> Vec<String> {
        rows.map(|row| shown(e, col, row)).collect()
    }

    #[test]
    fn finds_the_table_around_a_cell() {
        let e = people();
        // De qualquer célula da tabela, e sem juntar o que está separado por uma coluna vazia.
        assert_eq!(e.data_region(0, 2, 3).unwrap(), range(1, 1, 3, 5));
        assert_eq!(e.data_region(0, 1, 1).unwrap(), range(1, 1, 3, 5));
        assert_eq!(e.data_region(0, 6, 1).unwrap(), range(6, 1, 1, 1));
        assert_eq!(e.data_region(0, 9, 9).unwrap(), range(9, 9, 1, 1));
    }

    #[test]
    fn sorts_the_table_keeping_the_header() {
        let mut e = people();
        // Pela idade, a partir de uma célula só: o cabeçalho fica no lugar.
        let sorted = e.sort(0, range(2, 3, 1, 1), 2, false).unwrap();
        assert_eq!(sorted, range(1, 2, 3, 4));
        assert_eq!(column(&e, 1, 1..6), ["Nome", "ana", "Davi", "Carla", "Bruno"]);
        assert_eq!(column(&e, 2, 1..6), ["Idade", "25", "25", "30", "41"]);
        // As fórmulas acompanham a linha.
        assert_eq!(column(&e, 3, 2..6), ["50", "50", "60", "82"]);
        assert_eq!(cell(&e, 3, 5).unwrap().input, "=C6*2");

        e.sort(0, range(2, 3, 1, 1), 2, true).unwrap();
        assert_eq!(column(&e, 1, 2..6), ["Bruno", "Carla", "ana", "Davi"]);

        // Classificar é um passo só de desfazer.
        e.undo().unwrap();
        assert_eq!(column(&e, 1, 2..6), ["ana", "Davi", "Carla", "Bruno"]);
    }

    #[test]
    fn sorts_exactly_the_selection() {
        let mut e = people();
        // Só as linhas de dados, pelo nome, sem diferenciar maiúsculas.
        e.sort(0, range(1, 2, 3, 4), 1, false).unwrap();
        assert_eq!(column(&e, 1, 1..6), ["Nome", "ana", "Bruno", "Carla", "Davi"]);
        assert_eq!(column(&e, 2, 2..6), ["25", "41", "30", "25"]);

        // Com linhas ocultas no meio, classificar bagunçaria o filtro.
        e.set_hidden(0, Axis::Rows, 3, 1, true).unwrap();
        assert!(e.sort(0, range(1, 2, 3, 4), 1, true).is_err());
        assert_eq!(column(&e, 1, 2..6), ["ana", "Bruno", "Carla", "Davi"]);

        // Vazias sempre no fim, nas duas ordens.
        let mut gaps = engine(&[(0, 0, "2"), (0, 2, "texto"), (0, 3, "1")]);
        gaps.sort(0, range(0, 0, 1, 4), 0, false).unwrap();
        assert_eq!(column(&gaps, 0, 0..4), ["1", "2", "texto", ""]);
        gaps.sort(0, range(0, 0, 1, 4), 0, true).unwrap();
        assert_eq!(column(&gaps, 0, 0..4), ["texto", "2", "1", ""]);

        assert!(e.sort(0, range(1, 2, 2, 4), 9, false).is_err());
    }

    #[test]
    fn filters_rows_by_value() {
        let mut e = people();
        let options = e.filter_options(0, 2, 4).unwrap();
        assert_eq!((options.range, options.col), (range(1, 2, 3, 4), 2));
        let texts =
            |options: &FilterOptions| options.values.iter().map(|v| (v.text.clone(), v.shown)).collect::<Vec<_>>();
        assert_eq!(texts(&options), [("25".into(), true), ("30".into(), true), ("41".into(), true)]);

        let hidden = e.apply_filter(0, options.range, 2, &["25".to_string()]).unwrap();
        assert_eq!(hidden, 2);
        // Linhas 3 (Carla, 30) e 5 (Bruno, 41) ficam com altura zero.
        let heights = e.view(0, 0, 0, 90.0, 150.0).unwrap().row_heights;
        assert_eq!(heights[..6], [25.0, 25.0, 0.0, 25.0, 0.0, 25.0]);
        assert_eq!(
            texts(&e.filter_options(0, 2, 4).unwrap()),
            [("25".into(), true), ("30".into(), false), ("41".into(), false)]
        );

        // O filtro de outra coluna soma: só "ana", entre os de 25 anos.
        let names = e.filter_options(0, 1, 2).unwrap();
        assert_eq!(
            texts(&names),
            [("ana".into(), true), ("Bruno".into(), false), ("Carla".into(), false), ("Davi".into(), true)]
        );
        assert_eq!(e.apply_filter(0, names.range, 1, &["ana".to_string()]).unwrap(), 3);
        assert_eq!(e.view(0, 0, 0, 90.0, 150.0).unwrap().row_heights[..6], [25.0, 25.0, 0.0, 25.0, 0.0, 0.0]);
        // Marcar de volta o Davi reexibe só ele: o filtro de idade continua.
        let both = ["ana".to_string(), "Davi".to_string()];
        assert_eq!(e.apply_filter(0, names.range, 1, &both).unwrap(), 2);
        assert_eq!(e.view(0, 0, 0, 90.0, 150.0).unwrap().row_heights[..6], [25.0, 25.0, 0.0, 25.0, 0.0, 25.0]);
        // Marcar um valor que estava todo oculto reexibe as linhas dele.
        let ages = ["25".to_string(), "41".to_string()];
        assert_eq!(e.apply_filter(0, options.range, 2, &ages).unwrap(), 1);
        assert_eq!(e.view(0, 0, 0, 90.0, 150.0).unwrap().row_heights[..6], [25.0, 25.0, 0.0, 25.0, 25.0, 25.0]);

        // Cada filtro é um passo só de desfazer.
        for _ in 0..4 {
            e.undo().unwrap();
        }
        assert_eq!(e.view(0, 0, 0, 90.0, 150.0).unwrap().row_heights[..6], [25.0; 6]);

        assert!(e.filter_options(0, 9, 9).is_err());
    }

    #[test]
    fn selection_stats() {
        let e = engine(&[(0, 0, "10"), (0, 1, "20,5"), (0, 2, "texto"), (1, 0, "=A1*2"), (3, 3, "99")]);
        // Só o que a seleção alcança, e texto conta mas não soma.
        assert_eq!(e.stats(0, range(0, 0, 2, 3)).unwrap(), Stats { count: 4, numbers: 3, sum: 50.5 });
        assert_eq!(e.stats(0, range(0, 0, 1, 1)).unwrap(), Stats { count: 1, numbers: 1, sum: 10.0 });
        assert_eq!(e.stats(0, range(2, 0, 1, 3)).unwrap(), Stats::default());
        // Uma coluna inteira custa o mesmo.
        assert_eq!(e.stats(0, range(0, 0, 1, MAX_ROWS as u32)).unwrap().count, 3);
    }

    #[test]
    fn ctrl_arrow_jumps_and_last_cell() {
        let e = engine(&[(0, 0, "a"), (0, 1, "b"), (0, 2, "c"), (0, 5, "d"), (3, 5, "e")]);
        let at = |col, row, direction| {
            let cell = e.jump(0, col, row, direction).unwrap();
            (cell.col, cell.row)
        };
        // Dentro de um bloco, vai ao fim dele; no fim, ao próximo; sem próximo, à borda.
        assert_eq!(at(0, 0, Direction::Down), (0, 2));
        assert_eq!(at(0, 2, Direction::Down), (0, 5));
        assert_eq!(at(0, 5, Direction::Down), (0, MAX_ROWS as u32 - 1));
        assert_eq!(at(0, 5, Direction::Up), (0, 2));
        assert_eq!(at(0, 0, Direction::Up), (0, 0));
        assert_eq!(at(0, 5, Direction::Right), (3, 5));
        assert_eq!(at(3, 5, Direction::Left), (0, 5));
        assert_eq!(at(0, 5, Direction::Left), (0, 5));
        assert_eq!(e.last_cell(0).unwrap(), CellPos { col: 3, row: 5 });
        assert_eq!(Engine::new().unwrap().last_cell(0).unwrap(), CellPos { col: 0, row: 0 });
    }

    #[test]
    fn csv_parsing_and_writing() {
        let text = "nome;valor\r\n\"Silva; Ana\";\"1.234,50\"\n\"linha\nquebrada\";\"disse \"\"oi\"\"\"\n";
        assert_eq!(detect_delimiter(text), ';');
        let records = parse_csv(text, ';');
        assert_eq!(
            records,
            [vec!["nome", "valor"], vec!["Silva; Ana", "1.234,50"], vec!["linha\nquebrada", "disse \"oi\""],]
        );
        // Sem quebra de linha no fim, e com campos vazios.
        assert_eq!(parse_csv("a,,c", ','), [vec!["a", "", "c"]]);
        assert_eq!(parse_csv("", ','), Vec::<Vec<String>>::new());
        assert_eq!(parse_csv("a\n\nb\n", ','), [vec!["a"], vec![""], vec!["b"]]);
        assert_eq!(detect_delimiter("a,b,c\n1;2"), ',');
        assert_eq!(detect_delimiter("a\tb\n"), '\t');
        assert_eq!(detect_delimiter("\"a;b;c\",d"), ',');
        assert_eq!(detect_delimiter("sem separador"), ',');
        // Escrever e ler de volta dá o mesmo.
        let written = write_csv(records.iter().map(Vec::as_slice), ';');
        assert_eq!(parse_csv(&written, ';'), records);
    }

    #[test]
    fn decodes_utf8_and_windows_1252() {
        assert_eq!(decode_text(b"\xEF\xBB\xBFcaf\xC3\xA9"), "café");
        assert_eq!(decode_text(b"caf\xE9 \x80 \x93"), "café € “");
    }

    #[test]
    fn csv_round_trip_through_files() {
        let dir = std::env::temp_dir().join(format!("abacus-csv-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let input = dir.join("entrada.csv");
        fs::write(&input, "Produto;Preço;Qtd\r\nCafé;12,50;3\r\n\"Pão; doce\";8;10\r\n").unwrap();

        let mut e = Engine::from_csv(&input).unwrap();
        assert_eq!(shown(&e, 0, 0), "Produto");
        assert_eq!(shown(&e, 0, 1), "Café");
        assert_eq!(shown(&e, 0, 2), "Pão; doce");
        // Os números entram como números: dá para calcular com eles.
        e.set_cell(0, 3, 1, "=B2*C2").unwrap();
        assert_eq!(shown(&e, 3, 1), "37,5");

        let output = dir.join("saida.csv");
        e.save_csv(0, &output).unwrap();
        let bytes = fs::read(&output).unwrap();
        assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
        let text = decode_text(&bytes);
        // Números saem como a grade os mostra: 12,50 virou o número 12,5.
        assert_eq!(text, "Produto;Preço;Qtd;\r\nCafé;12,5;3;37,5\r\n\"Pão; doce\";8;10;\r\n");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn whole_rows_and_columns() {
        let mut e = engine(&[(1, 0, "10"), (1, 4, "20"), (2, 2, "fica")]);
        let column_b = range(1, 0, 1, 1_048_576);
        let row_3 = range(0, 2, 16_384, 1);

        // Formatar a coluna inteira alcança as células que já existem.
        e.format(0, column_b, StyleProperty::Bold, "true").unwrap();
        assert!(cell(&e, 1, 0).unwrap().style.unwrap().bold);
        assert!(cell(&e, 1, 4).unwrap().style.unwrap().bold);
        assert_eq!(cell(&e, 2, 2).unwrap().style, None);
        e.format(0, row_3, StyleProperty::Italic, "true").unwrap();
        assert!(cell(&e, 2, 2).unwrap().style.unwrap().italic);

        // Apagar a coluna inteira só mexe no que tem conteúdo.
        e.clear(0, column_b).unwrap();
        assert_eq!(cell(&e, 1, 0).unwrap().input, "");
        assert_eq!(cell(&e, 1, 4).unwrap().input, "");
        assert_eq!(shown(&e, 2, 2), "fica");
        e.undo().unwrap();
        assert_eq!(shown(&e, 1, 4), "20");
        // Uma coluna sem nada não é erro.
        e.clear(0, range(9, 0, 1, 1_048_576)).unwrap();

        // Bordas e mesclagem numa coluna inteira são recusadas.
        assert!(e.set_border(0, column_b, BorderKind::All).is_err());
        assert!(e.merge(0, column_b).is_err());

        // Copiar só leva a parte com dados. O formato de texto com tabulações
        // escreve as linhas vazias como um par de aspas.
        let copied = e.copy(0, column_b, false).unwrap();
        assert_eq!(copied, "10\n\"\"\n\"\"\n\"\"\n20");
    }

    #[test]
    fn font_size_and_vertical_alignment() {
        let mut e = engine(&[(0, 0, "grande")]);
        let a1 = range(0, 0, 1, 1);
        assert_eq!(cell(&e, 0, 0).unwrap().style, None);
        // Cada passo é um ponto sobre a fonte padrão de uma pasta nova, de 12.
        for _ in 0..12 {
            e.format(0, a1, StyleProperty::Size, "1").unwrap();
        }
        assert_eq!(cell(&e, 0, 0).unwrap().style.unwrap().size, Some(200));
        for _ in 0..12 {
            e.format(0, a1, StyleProperty::Size, "-1").unwrap();
        }
        assert_eq!(cell(&e, 0, 0).unwrap().style, None);

        e.format(0, a1, StyleProperty::Valign, "top").unwrap();
        assert_eq!(cell(&e, 0, 0).unwrap().style.unwrap().valign, Some(VAlign::Top));
        e.format(0, a1, StyleProperty::Valign, "center").unwrap();
        assert_eq!(cell(&e, 0, 0).unwrap().style.unwrap().valign, Some(VAlign::Center));
        e.format(0, a1, StyleProperty::Valign, "bottom").unwrap();
        assert_eq!(cell(&e, 0, 0).unwrap().style, None);
    }

    /// A lista de funções que a interface sugere ao digitar é uma cópia dos
    /// nomes do IronCalc; este teste acusa se as duas se desencontrarem.
    #[test]
    fn suggested_functions_exist_in_the_engine() {
        let names: Vec<String> = serde_json::from_str(include_str!("../../src/functions.json")).unwrap();
        assert!(names.len() > 400);
        let mut e = Engine::new().unwrap();
        for name in &names {
            e.set_cell(0, 0, 0, &format!("={name}()")).unwrap();
            assert_ne!(shown(&e, 0, 0), "#NOME?", "{name}");
        }
        e.set_cell(0, 0, 0, "=FUNÇÃOQUENÃOEXISTE()").unwrap();
        assert_eq!(shown(&e, 0, 0), "#NOME?");
    }

    #[test]
    fn aggregate_works_in_portuguese_and_skips_errors() {
        let mut e = engine(&[(0, 0, "10"), (0, 1, "=1/0"), (0, 2, "20")]);
        e.set_cell(0, 1, 0, "=AGREGAR(9;6;A1:A3)").unwrap();
        assert_eq!(shown(&e, 1, 0), "30");
        e.set_cell(0, 1, 1, "=AGREGAR(9;4;A1:A3)").unwrap();
        assert_eq!(shown(&e, 1, 1), "#DIV/0!");
    }

    fn special(what: crate::special::PasteWhat, op: crate::special::PasteOp) -> crate::special::PasteSpecial {
        crate::special::PasteSpecial { what, op, skip_blanks: false, transpose: false }
    }

    #[test]
    fn paste_special_values_formats_operations_and_transpose() {
        use crate::special::{PasteOp, PasteWhat};
        let mut e = engine(&[(0, 0, "10"), (0, 1, "=A1*2"), (1, 0, "5"), (1, 1, "7")]);
        e.format(0, range(0, 1, 1, 1), StyleProperty::Bold, "true").unwrap();
        e.copy(0, range(0, 0, 2, 2), false).unwrap();
        // Valores: a fórmula vira número e a formatação não vai.
        e.paste_special(0, 4, 0, special(PasteWhat::Values, PasteOp::None)).unwrap();
        assert_eq!(cell(&e, 4, 1).unwrap().input, "20");
        assert!(!cell(&e, 4, 1).unwrap().style.is_some_and(|s| s.bold));
        // Valores e formatos.
        e.paste_special(0, 4, 3, special(PasteWhat::ValuesAndFormats, PasteOp::None)).unwrap();
        assert_eq!(cell(&e, 4, 4).unwrap().input, "20");
        assert!(cell(&e, 4, 4).unwrap().style.is_some_and(|s| s.bold));
        // Só formatos: o conteúdo do destino fica.
        e.set_cell(0, 4, 6, "x").unwrap();
        e.paste_special(0, 4, 6, special(PasteWhat::Formats, PasteOp::None)).unwrap();
        assert_eq!(cell(&e, 4, 6).unwrap().input, "x");
        assert_eq!(cell(&e, 4, 7).unwrap().input, "");
        assert!(cell(&e, 4, 7).unwrap().style.is_some_and(|s| s.bold));
        // Operações: soma ao destino (número) e embrulha fórmulas.
        e.set_cell(0, 6, 0, "100").unwrap();
        e.set_cell(0, 6, 1, "=A1").unwrap();
        e.paste_special(0, 6, 0, special(PasteWhat::All, PasteOp::Add)).unwrap();
        assert_eq!(shown(&e, 6, 0), "110");
        assert_eq!(shown(&e, 6, 1), "30");
        e.paste_special(0, 6, 0, special(PasteWhat::All, PasteOp::Divide)).unwrap();
        assert_eq!(shown(&e, 6, 0), "11");
        // Transpor: 2 colunas × 2 linhas.
        let mut t = special(PasteWhat::All, PasteOp::None);
        t.transpose = true;
        let at = e.paste_special(0, 10, 0, t).unwrap();
        assert_eq!((at.cols, at.rows), (2, 2));
        assert_eq!(shown(&e, 10, 0), "10");
        assert_eq!(shown(&e, 11, 0), "20");
        assert_eq!(shown(&e, 10, 1), "5");
        // Ignorar vazias: o destino não é apagado.
        let mut e2 = engine(&[(0, 0, "1"), (2, 0, "9"), (3, 0, "keep")]);
        e2.copy(0, range(0, 0, 2, 1), false).unwrap();
        let mut skip = special(PasteWhat::Values, PasteOp::None);
        skip.skip_blanks = true;
        e2.paste_special(0, 3, 0, skip).unwrap();
        assert_eq!(shown(&e2, 3, 0), "1");
        assert_eq!(shown(&e2, 4, 0), "");
        // Tudo num passo do desfazer.
        e.undo().unwrap();
        assert_eq!(shown(&e, 10, 0), "");
        assert!(e2.paste_special(0, 0, 0, special(PasteWhat::All, PasteOp::None)).is_ok());
        assert!(Engine::new().unwrap().paste_special(0, 0, 0, special(PasteWhat::All, PasteOp::None)).is_err());
    }

    #[test]
    fn text_to_columns_splits_by_delimiter_or_position() {
        use crate::special::Split;
        let mut e = engine(&[(0, 0, "Ana;30;SP"), (0, 1, "\"Silva; J\";41;RJ"), (0, 2, "Bia;;MG")]);
        let done =
            e.text_to_columns(0, range(0, 0, 1, 3), &Split::Delimited { chars: ";".into(), merge: false }).unwrap();
        assert_eq!(done.cols, 3);
        assert_eq!(shown(&e, 0, 0), "Ana");
        assert_eq!(shown(&e, 1, 0), "30");
        assert_eq!(shown(&e, 0, 1), "Silva; J");
        assert_eq!(shown(&e, 2, 1), "RJ");
        assert_eq!(shown(&e, 1, 2), "");
        // Por posição.
        let mut e = engine(&[(0, 0, "AB12CD"), (0, 1, "XY34ZW")]);
        e.text_to_columns(0, range(0, 0, 1, 2), &Split::Fixed { at: vec![2, 4] }).unwrap();
        assert_eq!(shown(&e, 0, 1), "XY");
        assert_eq!(shown(&e, 1, 1), "34");
        assert_eq!(shown(&e, 2, 1), "ZW");
        // Separadores seguidos contam como um.
        let mut e = engine(&[(0, 0, "a  b   c")]);
        e.text_to_columns(0, range(0, 0, 1, 1), &Split::Delimited { chars: " ".into(), merge: true }).unwrap();
        assert_eq!(shown(&e, 2, 0), "c");
        assert!(e.text_to_columns(0, range(0, 0, 2, 1), &Split::Fixed { at: vec![1] }).is_err());
        e.undo().unwrap();
        assert_eq!(shown(&e, 0, 0), "a  b   c");
    }

    #[test]
    fn goal_seek_solves_linear_and_nonlinear_and_restores_on_failure() {
        // B1 = 3 * A1 + 2; queremos 20 => A1 = 6.
        let mut e = engine(&[(0, 0, "1"), (1, 0, "=3*A1+2"), (0, 1, "2"), (1, 1, "=A2^2")]);
        let r = e.goal_seek(0, (1, 0), 20.0, (0, 0)).unwrap();
        assert!(r.found);
        assert!((r.value - 6.0).abs() < 1e-6, "{}", r.value);
        assert_eq!(shown(&e, 1, 0), "20");
        e.undo().unwrap();
        assert_eq!(shown(&e, 0, 0), "1");
        // A2^2 = 49 => 7 (parte de 2).
        let r = e.goal_seek(0, (1, 1), 49.0, (0, 1)).unwrap();
        assert!(r.found && (r.value - 7.0).abs() < 1e-5, "{}", r.value);
        // A2^2 = -1 não tem solução: tudo volta ao que era.
        let mut e2 = engine(&[(0, 0, "2"), (1, 0, "=A1^2")]);
        let r = e2.goal_seek(0, (1, 0), -1.0, (0, 0)).unwrap();
        assert!(!r.found);
        assert_eq!(shown(&e2, 0, 0), "2");
        // Variável com fórmula é recusada.
        assert!(e.goal_seek(0, (0, 0), 1.0, (1, 0)).is_err());
    }

    #[test]
    fn data_table_fills_one_and_two_variable_tables() {
        // Entradas: A1 (taxa) e A2 (prazo); B1 = A1 * A2.
        let mut e = engine(&[
            (0, 0, "2"),
            (0, 1, "3"),
            (1, 0, "=A1*A2"),
            // Duas entradas: canto D4 = fórmula, linha 4 = valores de A1, coluna D = valores de A2.
            (3, 3, "=A1*A2"),
            (4, 3, "10"),
            (5, 3, "20"),
            (3, 4, "1"),
            (3, 5, "5"),
        ]);
        let done = e.data_table(0, range(3, 3, 3, 3), Some((0, 0)), Some((0, 1))).unwrap();
        assert_eq!((done.col, done.row, done.cols, done.rows), (4, 4, 2, 2));
        assert_eq!([shown(&e, 4, 4), shown(&e, 5, 4), shown(&e, 4, 5), shown(&e, 5, 5)], ["10", "20", "50", "100"]);
        // As entradas voltam ao que eram.
        assert_eq!((shown(&e, 0, 0), shown(&e, 0, 1)), ("2".to_string(), "3".to_string()));
        // Uma entrada, em coluna: valores de A1 em G1:G3, fórmula em H0.
        let mut f = engine(&[(0, 0, "2"), (0, 1, "=A1*10"), (6, 5, "1"), (6, 6, "2"), (7, 4, "=A1*10")]);
        let _ = &mut f;
        f.data_table(0, range(6, 4, 2, 3), None, Some((0, 0))).unwrap();
        assert_eq!([shown(&f, 7, 5), shown(&f, 7, 6)], ["10", "20"]);
        e.undo().unwrap();
        assert_eq!(shown(&e, 4, 4), "");
        assert!(e.data_table(0, range(3, 3, 3, 3), None, None).is_err());
        assert!(e.data_table(0, range(0, 0, 3, 3), Some((1, 1)), None).is_err());
    }

    #[test]
    fn traces_precedents_and_dependents() {
        let mut e = engine(&[(0, 0, "1"), (0, 1, "2"), (1, 0, "=SUM(A1:A2)*LOG10(A1)+\"B9\"")]);
        let second = e.add_sheet().unwrap();
        e.set_cell(second, 0, 0, "=Planilha1!A1+$A$2").unwrap();
        let rows = |list: Vec<crate::analysis::RefRange>| {
            list.into_iter()
                .map(|r| (r.sheet, r.range.col, r.range.row, r.range.cols, r.range.rows))
                .collect::<Vec<_>>()
        };
        // Texto entre aspas e nome de função não contam.
        assert_eq!(rows(e.precedents(0, 1, 0).unwrap()), [(0, 0, 0, 1, 2), (0, 0, 0, 1, 1)]);
        assert_eq!(rows(e.precedents(second, 0, 0).unwrap()), [(0, 0, 0, 1, 1), (1, 0, 1, 1, 1)]);
        assert!(e.precedents(0, 0, 0).unwrap().is_empty());
        // Quem usa A1 (linha 0 coluna 0): B1 e a fórmula da outra planilha.
        assert_eq!(rows(e.dependents(0, 0, 0).unwrap()), [(0, 1, 0, 1, 1), (1, 0, 0, 1, 1)]);
        assert_eq!(rows(e.dependents(0, 0, 1).unwrap()), [(0, 1, 0, 1, 1)]);
    }

    #[test]
    fn scenarios_apply_undo_and_survive_saving() {
        let mut e = engine(&[(0, 0, "100"), (0, 1, "texto"), (1, 0, "=A1*2")]);
        e.save_scenario(0, "Base", &[(0, 0), (0, 1)], "ponto de partida").unwrap();
        e.set_cell(0, 0, 0, "500").unwrap();
        e.set_cell(0, 0, 1, "outro").unwrap();
        e.save_scenario(0, "Alto", &[(0, 0), (0, 1)], "").unwrap();
        assert_eq!(e.scenarios(0).len(), 2);
        assert_eq!(e.apply_scenario(0, "Base").unwrap(), 2);
        assert_eq!((shown(&e, 0, 0), shown(&e, 1, 0)), ("100".to_string(), "200".to_string()));
        e.undo().unwrap();
        assert_eq!(shown(&e, 0, 0), "500");
        assert!(e.save_scenario(0, " ", &[(0, 0)], "").is_err());
        assert!(e.save_scenario(0, "X", &[], "").is_err());

        let path = temp_xlsx("scenarios");
        e.save(&path).unwrap();
        let mut back = Engine::open(&path).unwrap();
        assert_eq!(back.scenarios(0).len(), 2);
        assert_eq!(back.scenarios(0)[0].comment, "ponto de partida");
        back.apply_scenario(0, "Base").unwrap();
        assert_eq!((shown(&back, 0, 0), shown(&back, 0, 1)), ("100".to_string(), "texto".to_string()));
        e.delete_scenario(0, "Alto").unwrap();
        assert_eq!(e.scenarios(0).len(), 1);
        e.undo().unwrap();
        assert_eq!(e.scenarios(0).len(), 2);
    }

    #[test]
    fn row_and_column_groups_collapse_follow_structure_undo_and_survive_saving() {
        let mut e = engine(&[(0, 0, "a"), (0, 5, "b"), (3, 0, "c")]);
        e.group(0, Axis::Rows, 1, 3).unwrap();
        e.group(0, Axis::Rows, 2, 1).unwrap();
        e.group(0, Axis::Cols, 1, 2).unwrap();
        assert!(e.group(0, Axis::Rows, 3, 3).is_err());
        assert_eq!(e.groups(0).len(), 3);
        e.set_group_collapsed(0, Axis::Rows, 1, 3, true).unwrap();
        assert!(e.model.get_model().is_row_hidden(0, 3).unwrap());
        e.undo().unwrap();
        assert!(!e.model.get_model().is_row_hidden(0, 3).unwrap());
        assert!(!e.groups(0)[0].collapsed);
        e.set_group_collapsed(0, Axis::Rows, 1, 3, true).unwrap();

        let path = temp_xlsx("groups");
        e.save(&path).unwrap();
        let mut back = Engine::open(&path).unwrap();
        let rows: Vec<_> = back.groups(0).into_iter().filter(|g| g.rows).collect();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().any(|g| (g.first, g.last, g.collapsed) == (1, 3, true)));
        assert!(rows.iter().any(|g| (g.first, g.last) == (2, 2)));
        let cols: Vec<_> = back.groups(0).into_iter().filter(|g| !g.rows).collect();
        assert_eq!(cols.len(), 1);
        assert_eq!((cols[0].first, cols[0].last), (1, 2));

        back.set_all_groups_collapsed(0, false).unwrap();
        assert!(!back.model.get_model().is_row_hidden(0, 3).unwrap());
        back.change_structure(0, Structure::InsertRows, 0, 1).unwrap();
        assert_eq!((back.groups(0)[0].first, back.groups(0)[0].last), (2, 4));
        back.ungroup(0, Axis::Rows, 2, 1).unwrap();
        assert_eq!(back.groups(0).len(), 2);
    }

    #[test]
    fn sheet_color_and_visibility_work_undo_and_survive_saving() {
        let mut e = engine(&[(0, 0, "1")]);
        e.add_sheet().unwrap();
        e.set_sheet_color(0, "#2980B9").unwrap();
        assert_eq!(e.sheets()[0].color, "#2980B9");
        e.hide_sheet(1).unwrap();
        assert_eq!(e.sheets().len(), 1);
        assert_eq!(e.hidden_sheets().len(), 1);
        assert!(e.hide_sheet(0).is_err());
        let path = temp_xlsx("sheetstate");
        e.save(&path).unwrap();
        let mut back = Engine::open(&path).unwrap();
        assert_eq!(back.sheets()[0].color, "#2980B9");
        assert_eq!(back.hidden_sheets().len(), 1);
        back.unhide_sheet(1).unwrap();
        assert_eq!(back.sheets().len(), 2);
        e.undo().unwrap();
        assert_eq!(e.sheets().len(), 2);
        e.set_sheet_color(0, "").unwrap();
        assert_eq!(e.sheets()[0].color, "");
    }

    #[test]
    fn pictures_and_shapes_follow_structure_undo_and_survive_saving() {
        use crate::objects::ShapeKind;
        // PNG de 1 pixel.
        let png: Vec<u8> = vec![
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0,
            1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8,
            0xFF, 0xFF, 0x3F, 0, 0x05, 0xFE, 0x02, 0xFE, 0xA7, 0x35, 0x81, 0x84, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44,
            0xAE, 0x42, 0x60, 0x82,
        ];
        let mut e = engine(&[(0, 0, "1"), (1, 0, "2"), (0, 1, "3"), (1, 1, "4")]);
        e.add_chart(0, ChartKind::Column, range(0, 0, 2, 2)).unwrap();
        let picture = e.add_picture(0, 2, 2, png.clone(), 130.0, 45.0).unwrap();
        assert_eq!((picture.from_col, picture.from_row), (2, 2));
        assert!(picture.to_col >= 3 && picture.to_row >= 2);
        assert!(e.add_picture(0, 0, 0, vec![1, 2, 3], 10.0, 10.0).is_err());
        let shape = e.add_shape(0, 6, 6, ShapeKind::Ellipse).unwrap();
        e.update_object(crate::objects::ObjectEdit {
            id: shape.id,
            from_col: 6,
            from_row: 6,
            to_col: 9,
            to_row: 9,
            fill: "#ff0000".into(),
            line: "#00ff00".into(),
            text: "oi & tchau".into(),
        })
        .unwrap();
        assert!(e.object_image(picture.id).unwrap().starts_with("data:image/png;base64,"));
        e.change_structure(0, Structure::InsertRows, 0, 1).unwrap();
        assert_eq!(e.objects(0)[0].from_row, 3);
        e.undo().unwrap();
        assert_eq!(e.objects(0)[0].from_row, 2);
        e.delete_object(picture.id).unwrap();
        assert_eq!(e.objects(0).len(), 1);
        e.undo().unwrap();

        let path = temp_xlsx("objects");
        e.save(&path).unwrap();
        let back = Engine::open(&path).unwrap();
        assert_eq!(back.charts(0).len(), 1);
        let all = back.objects(0);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].kind, "picture");
        assert_eq!(
            (all[1].kind.as_str(), all[1].fill.as_str(), all[1].text.as_str()),
            ("ellipse", "#ff0000", "oi & tchau")
        );
        assert_eq!((all[1].from_col, all[1].to_row), (6, 9));
        assert_eq!(back.object_image(all[0].id).unwrap(), e.object_image(picture.id).unwrap());
    }

    #[test]
    fn sparklines_are_created_follow_structure_and_survive_saving() {
        use crate::sparkline::SparkKind;
        let mut e = engine(&[(0, 0, "1"), (1, 0, "5"), (2, 0, "3"), (0, 1, "4"), (1, 1, "x"), (2, 1, "9")]);
        // Uma linha de dados, uma célula.
        assert_eq!(e.add_sparklines(0, range(0, 0, 3, 1), range(5, 0, 1, 1), SparkKind::Line, "#ff0000").unwrap(), 1);
        // Duas linhas de dados, duas células na vertical.
        assert_eq!(e.add_sparklines(0, range(0, 0, 3, 2), range(6, 0, 1, 2), SparkKind::Column, "#00ff00").unwrap(), 2);
        assert!(e.add_sparklines(0, range(0, 0, 3, 2), range(5, 5, 1, 1), SparkKind::Line, "").is_err());
        assert!(e.add_sparklines(0, range(0, 0, 3, 2), range(6, 5, 1, 3), SparkKind::Line, "").is_err());
        let views = e.sparklines(0);
        assert_eq!(views.len(), 3);
        let second = views.iter().find(|v| (v.col, v.row) == (6, 1)).unwrap();
        assert_eq!(second.values, [Some(4.0), None, Some(9.0)]);

        e.change_structure(0, Structure::InsertCols, 1, 1).unwrap();
        assert!(e.sparklines(0).iter().any(|v| (v.col, v.row) == (7, 1)));
        e.undo().unwrap();
        e.change_structure(0, Structure::DeleteRows, 0, 1).unwrap();
        assert_eq!(e.sparklines(0).len(), 1);
        e.undo().unwrap();
        assert_eq!(e.remove_sparklines(0, range(6, 0, 1, 2)).unwrap(), 2);
        e.undo().unwrap();

        let path = temp_xlsx("sparks");
        e.save(&path).unwrap();
        let back = Engine::open(&path).unwrap();
        let again = back.sparklines(0);
        assert_eq!(again.len(), 3);
        let first = again.iter().find(|v| (v.col, v.row) == (5, 0)).unwrap();
        assert_eq!((first.kind, first.color.as_str()), (SparkKind::Line, "#ff0000"));
        assert_eq!(first.values, [Some(1.0), Some(5.0), Some(3.0)]);
    }

    #[test]
    fn notes_follow_structure_undo_and_survive_saving() {
        let mut e = engine(&[(0, 0, "a"), (0, 3, "b")]);
        e.set_note(0, 0, 3, "olá & <tchau>").unwrap();
        e.set_note(0, 1, 1, "outra").unwrap();
        e.change_structure(0, Structure::InsertRows, 2, 2).unwrap();
        let rows: Vec<u32> = e.notes(0).iter().map(|n| n.row).collect();
        assert_eq!(rows, [1, 5]);
        e.undo().unwrap();
        assert_eq!(e.notes(0).iter().map(|n| n.row).collect::<Vec<_>>(), [1, 3]);
        e.change_structure(0, Structure::DeleteRows, 3, 1).unwrap();
        assert_eq!(e.notes(0).len(), 1);
        e.undo().unwrap();
        e.set_note(0, 1, 1, "").unwrap();
        assert_eq!(e.notes(0).len(), 1);
        e.undo().unwrap();
        assert_eq!(e.notes(0).len(), 2);

        let path = temp_xlsx("notes");
        e.save(&path).unwrap();
        let back = Engine::open(&path).unwrap();
        let notes = back.notes(0);
        assert_eq!(notes.len(), 2);
        assert_eq!((notes[1].row, notes[1].col, notes[1].text.as_str()), (3, 0, "olá & <tchau>"));
    }

    #[test]
    fn links_are_set_listed_removed_and_undone() {
        let mut e = engine(&[(0, 0, "site")]);
        let link = |kind: &str, target: &str| crate::links::CellLink {
            col: 0,
            row: 0,
            kind: kind.into(),
            target: target.into(),
            tooltip: String::new(),
            dynamic: false,
        };
        e.set_link(0, 0, 0, &link("external", "https://example.com"), None).unwrap();
        let all = e.links(0).unwrap();
        assert_eq!((all[0].kind.as_str(), all[0].target.as_str()), ("external", "https://example.com"));
        assert_eq!(shown(&e, 0, 0), "site");
        // Célula vazia mostra o endereço; o texto pedido vence.
        e.set_link(0, 1, 1, &link("internal", "Planilha1!A1"), None).unwrap();
        assert_eq!(shown(&e, 1, 1), "Planilha1!A1");
        e.set_link(0, 1, 1, &link("internal", "Planilha1!A1"), Some("início")).unwrap();
        assert_eq!(shown(&e, 1, 1), "início");
        assert!(e.set_link(0, 2, 2, &link("external", "  "), None).is_err());
        e.remove_link(0, 0, 0).unwrap();
        assert_eq!(e.links(0).unwrap().len(), 1);
        e.undo().unwrap();
        assert_eq!(e.links(0).unwrap().len(), 2);
        assert!(crate::links::open_target("javascript:alert(1)").is_err());
    }

    #[test]
    fn go_to_special_finds_cells_by_kind() {
        let e = engine(&[(0, 0, "1"), (0, 1, "=A1+1"), (0, 2, "abc"), (1, 0, "=1/0"), (1, 2, "2")]);
        let find = |range: Range, kind| {
            e.find_special(0, range, kind).unwrap().iter().map(|c| (c.col, c.row)).collect::<Vec<_>>()
        };
        assert_eq!(find(range(0, 0, 1, 1), crate::special::Special::Formulas), [(1, 0), (0, 1)]);
        assert_eq!(find(range(0, 0, 1, 1), crate::special::Special::Numbers), [(0, 0), (0, 1), (1, 2)]);
        assert_eq!(find(range(0, 0, 1, 1), crate::special::Special::Text), [(0, 2)]);
        assert_eq!(find(range(0, 0, 1, 1), crate::special::Special::Errors), [(1, 0)]);
        assert_eq!(find(range(0, 0, 2, 3), crate::special::Special::Blanks), [(1, 1)]);
    }

    #[test]
    fn remove_duplicates_keeps_the_first_of_each() {
        let mut e = engine(&[
            (0, 0, "Nome"),
            (1, 0, "Cidade"),
            (0, 1, "Ana"),
            (1, 1, "SP"),
            (0, 2, "ana"),
            (1, 2, "SP"),
            (0, 3, "Bia"),
            (1, 3, "SP"),
            (0, 4, "Ana"),
            (1, 4, "RJ"),
            (0, 5, "Bia"),
            (1, 5, "SP"),
        ]);
        let (removed, left) = e.remove_duplicates(0, range(0, 0, 2, 6), &[], true).unwrap();
        assert_eq!((removed, left), (2, 3));
        assert_eq!(shown(&e, 0, 0), "Nome");
        assert_eq!(shown(&e, 0, 3), "Ana");
        assert_eq!(shown(&e, 1, 3), "RJ");
        assert_eq!(shown(&e, 0, 4), "");
        // Só pela primeira coluna.
        let (removed, left) = e.remove_duplicates(0, range(0, 0, 2, 4), &[0], true).unwrap();
        assert_eq!((removed, left), (1, 2));
        assert_eq!(shown(&e, 0, 3), "");
        e.undo().unwrap();
        assert_eq!(shown(&e, 0, 3), "Ana");
        assert_eq!(shown(&e, 1, 3), "RJ");
        assert!(e.remove_duplicates(0, range(0, 0, 2, 1), &[], true).is_err());
    }

    #[test]
    fn merges_and_unmerges_cells() {
        let mut e = engine(&[(1, 1, "Título")]);
        e.merge(0, range(1, 1, 3, 2)).unwrap();

        let view = e.view(0, 0, 0, 900.0, 250.0).unwrap();
        assert_eq!(view.merges, [range(1, 1, 3, 2)]);
        let anchor = cell(&e, 1, 1).unwrap();
        assert_eq!(anchor.display, "Título");
        assert_eq!(anchor.style.unwrap().align, Some(Align::Center));

        // Com a tela começando no meio da área, a célula principal vem junto.
        let scrolled = e.view(0, 2, 2, 900.0, 250.0).unwrap();
        assert_eq!(scrolled.merges, [range(1, 1, 3, 2)]);
        assert!(scrolled.cells.iter().any(|c| (c.col, c.row) == (1, 1) && c.display == "Título"));
        // Fora da área, nada.
        assert!(e.view(0, 10, 10, 900.0, 250.0).unwrap().merges.is_empty());

        // Duas células com conteúdo não podem ser mescladas.
        e.set_cell(0, 6, 0, "a").unwrap();
        e.set_cell(0, 7, 0, "b").unwrap();
        assert!(e.merge(0, range(6, 0, 2, 1)).is_err());

        e.unmerge(0, range(2, 2, 1, 1)).unwrap();
        assert!(e.view(0, 0, 0, 900.0, 250.0).unwrap().merges.is_empty());
        assert_eq!(shown(&e, 1, 1), "Título");
        e.undo().unwrap();
        assert_eq!(e.view(0, 0, 0, 900.0, 250.0).unwrap().merges.len(), 1);
    }

    #[test]
    fn borders_and_wrap() {
        let mut e = engine(&[(0, 0, "texto bem comprido")]);
        e.set_border(0, range(0, 0, 2, 2), BorderKind::Outer).unwrap();
        let thin =
            |style: &CellStyle, side: usize| style.borders[side].as_ref().map(|b| (b.color.clone(), b.width, b.dashed));
        let black = Some(("#000000".to_string(), 1, false));
        // Ordem: cima, direita, baixo, esquerda.
        let top_left = cell(&e, 0, 0).unwrap().style.unwrap();
        assert_eq!([thin(&top_left, 0), thin(&top_left, 3)], [black.clone(), black.clone()]);
        assert_eq!([thin(&top_left, 1), thin(&top_left, 2)], [None, None]);
        let bottom_right = cell(&e, 1, 1).unwrap().style.unwrap();
        assert_eq!([thin(&bottom_right, 1), thin(&bottom_right, 2)], [black.clone(), black]);

        e.set_border(0, range(0, 0, 2, 2), BorderKind::None).unwrap();
        assert_eq!(cell(&e, 0, 0).unwrap().style, None);
        assert!(cell(&e, 1, 1).is_none());

        e.format(0, range(0, 0, 1, 1), StyleProperty::Wrap, "true").unwrap();
        assert!(cell(&e, 0, 0).unwrap().style.unwrap().wrap);
        e.format(0, range(0, 0, 1, 1), StyleProperty::Wrap, "false").unwrap();
        assert_eq!(cell(&e, 0, 0).unwrap().style, None);
    }

    #[test]
    fn inserts_and_deletes_rows_and_columns() {
        let mut e = engine(&[(0, 0, "1"), (0, 1, "2"), (0, 2, "=A1+A2"), (2, 0, "=A3*10")]);
        // Duas linhas novas antes da segunda: tudo desce e as fórmulas acompanham.
        e.change_structure(0, Structure::InsertRows, 1, 2).unwrap();
        assert!(cell(&e, 0, 1).is_none());
        assert_eq!(shown(&e, 0, 3), "2");
        let sum = cell(&e, 0, 4).unwrap();
        assert_eq!((sum.input.as_str(), sum.display.as_str()), ("=A1+A4", "3"));
        assert_eq!(cell(&e, 2, 0).unwrap().input, "=A5*10");

        e.change_structure(0, Structure::DeleteRows, 1, 2).unwrap();
        assert_eq!(cell(&e, 0, 2).unwrap().input, "=A1+A2");

        e.change_structure(0, Structure::InsertCols, 0, 1).unwrap();
        assert!(cell(&e, 0, 0).is_none());
        assert_eq!(cell(&e, 1, 2).unwrap().input, "=B1+B2");
        e.change_structure(0, Structure::DeleteCols, 0, 1).unwrap();
        assert_eq!(cell(&e, 0, 2).unwrap().input, "=A1+A2");

        e.undo().unwrap();
        assert_eq!(cell(&e, 1, 2).unwrap().input, "=B1+B2");
        assert!(e.change_structure(0, Structure::InsertRows, 0, 0).is_err());
    }

    #[test]
    fn fills_series_and_formulas() {
        let mut e = engine(&[(0, 0, "1"), (0, 1, "2"), (1, 0, "=A1*10"), (3, 0, "Jan")]);
        // 1, 2 arrastados até a linha 5 continuam a sequência.
        e.fill(0, range(0, 0, 1, 2), FillAxis::Rows, 4).unwrap();
        assert_eq!([shown(&e, 0, 2), shown(&e, 0, 3), shown(&e, 0, 4)], ["3", "4", "5"]);
        // A fórmula desce com a referência ajustada.
        e.fill(0, range(1, 0, 1, 1), FillAxis::Rows, 4).unwrap();
        let last = cell(&e, 1, 4).unwrap();
        assert_eq!((last.input.as_str(), last.display.as_str()), ("=A5*10", "50"));
        // Para a direita.
        e.fill(0, range(1, 0, 1, 1), FillAxis::Cols, 2).unwrap();
        assert_eq!(cell(&e, 2, 0).unwrap().input, "=B1*10");

        e.undo().unwrap();
        assert!(cell(&e, 2, 0).is_none());
        // Meses e dias continuam em ciclo, com a caixa digitada.
        e.fill(0, range(3, 0, 1, 1), FillAxis::Rows, 3).unwrap();
        assert_eq!([shown(&e, 3, 1), shown(&e, 3, 3)], ["Fev", "Abr"]);
        e.fill(0, range(3, 0, 1, 1), FillAxis::Rows, 12).unwrap();
        assert_eq!(shown(&e, 3, 12), "Jan");
        // Destino dentro do próprio intervalo não é um preenchimento.
        assert!(e.fill(0, range(0, 0, 1, 2), FillAxis::Rows, 1).is_err());
    }

    #[test]
    fn copy_and_paste_keeps_formulas_and_styles() {
        let mut e = engine(&[(0, 0, "10"), (1, 0, "20"), (2, 0, "=A1+B1"), (0, 1, "5"), (1, 1, "6")]);
        set_style(&mut e, 2, 0, StyleProperty::Bold, "true");

        let text = e.copy(0, range(2, 0, 1, 1), false).unwrap();
        assert_eq!(text, "30");
        // Colar uma linha abaixo ajusta as referências, como no Excel.
        let pasted = e.paste(0, 2, 1, &text, None).unwrap();
        assert_eq!(pasted, Some(range(2, 1, 1, 1)));
        let copy = cell(&e, 2, 1).unwrap();
        assert_eq!((copy.input.as_str(), copy.display.as_str()), ("=A2+B2", "11"));
        assert!(copy.style.unwrap().bold);
        // A origem continua lá e dá para colar de novo.
        assert_eq!(shown(&e, 2, 0), "30");
        assert_eq!(e.paste(0, 4, 4, &text, None).unwrap(), Some(range(4, 4, 1, 1)));

        // Um intervalo sai como texto separado por tabulações e quebras de linha.
        let block = e.copy(0, range(0, 0, 2, 2), false).unwrap();
        assert_eq!(block, "10\t20\n5\t6");
        assert_eq!(e.paste(0, 0, 5, &block, None).unwrap(), Some(range(0, 5, 2, 2)));
        assert_eq!([shown(&e, 0, 5), shown(&e, 1, 5), shown(&e, 0, 6), shown(&e, 1, 6)], ["10", "20", "5", "6"]);

        e.undo().unwrap();
        assert!(cell(&e, 0, 5).is_none());
    }

    #[test]
    fn cut_moves_the_cells_once() {
        let mut e = engine(&[(0, 0, "10"), (1, 0, "=A1*2")]);
        let text = e.copy(0, range(0, 0, 2, 1), true).unwrap();
        // Recortar não mexe em nada até colar.
        assert_eq!(shown(&e, 0, 0), "10");

        assert_eq!(e.paste(0, 0, 3, &text, None).unwrap(), Some(range(0, 3, 2, 1)));
        assert!(cell(&e, 0, 0).is_none());
        assert!(cell(&e, 1, 0).is_none());
        assert_eq!(shown(&e, 0, 3), "10");
        assert_eq!(shown(&e, 1, 3), "20");

        // Colar de novo o mesmo texto já não move: entra como texto de fora.
        e.paste(0, 0, 6, &text, None).unwrap();
        assert_eq!(shown(&e, 0, 3), "10");
        assert_eq!(shown(&e, 0, 6), "10");
    }

    #[test]
    fn pastes_text_from_other_programs() {
        let mut e = engine(&[(0, 0, "antigo")]);
        // Texto que não saiu do Abacus, com quebras de linha do Windows.
        let pasted = e.paste(0, 1, 1, "Nome\tValor\r\nAna\t1.234,56\r\nBia\t=2+3\r\n", None).unwrap();
        assert_eq!(pasted, Some(range(1, 1, 2, 3)));
        assert_eq!(shown(&e, 1, 1), "Nome");
        let number = cell(&e, 2, 2).unwrap();
        assert_eq!((number.display.as_str(), &number.kind), ("1.234,56", &CellKind::Number));
        assert_eq!(shown(&e, 2, 3), "5");

        // Área de transferência vazia: nada a colar e nada muda.
        assert_eq!(e.paste(0, 0, 0, "  ", None).unwrap(), None);
        assert_eq!(shown(&e, 0, 0), "antigo");

        // O Abacus copiou algo, mas depois o usuário copiou outra coisa em
        // outro programa: vale o texto de fora.
        e.copy(0, range(0, 0, 1, 1), false).unwrap();
        e.paste(0, 5, 5, "de fora", None).unwrap();
        assert_eq!(shown(&e, 5, 5), "de fora");
    }

    #[test]
    fn copies_between_sheets() {
        let mut e = engine(&[(0, 0, "7"), (1, 0, "=A1*3")]);
        let second = e.add_sheet().unwrap();
        let text = e.copy(0, range(0, 0, 2, 1), false).unwrap();
        assert_eq!(e.paste(second, 0, 0, &text, None).unwrap(), Some(range(0, 0, 2, 1)));
        let formula = cell_in(&e, second, 1, 0).unwrap();
        assert_eq!((formula.input.as_str(), formula.display.as_str()), ("=A1*3", "21"));
    }

    #[test]
    fn saves_and_reopens_xlsx() {
        let mut e = engine(&[(0, 0, "Janeiro"), (1, 0, "18.500,00"), (2, 0, "9200"), (3, 0, "=B1-C1")]);
        set_style(&mut e, 0, 0, StyleProperty::Bold, "true");
        // Célula vazia, só com cor de fundo.
        set_style(&mut e, 4, 0, StyleProperty::Fill, "#E7E5FB");
        let second = e.add_sheet().unwrap();
        e.set_cell(second, 0, 0, "outra planilha").unwrap();

        let path = temp_xlsx("roundtrip");
        e.save(&path).unwrap();
        // Salvar por cima de um arquivo existente também funciona.
        e.save(&path).unwrap();

        let reopened = Engine::open(&path).unwrap();
        fs::remove_file(&path).unwrap();

        assert_eq!(reopened.sheets(), e.sheets());
        let formula = cell(&reopened, 3, 0).unwrap();
        assert_eq!((formula.input.as_str(), formula.display.as_str()), ("=B1-C1", "9.300,00"));
        assert_eq!(shown(&reopened, 1, 0), "18.500,00");
        assert!(cell(&reopened, 0, 0).unwrap().style.unwrap().bold);
        let filled = cell(&reopened, 4, 0).unwrap();
        assert_eq!((filled.input.as_str(), filled.display.as_str()), ("", ""));
        assert_eq!(filled.style.unwrap().fill.as_deref(), Some("#E7E5FB"));
        assert_eq!(cell_in(&reopened, second, 0, 0).unwrap().display, "outra planilha");
    }

    #[test]
    fn chart_data_splits_categories_series_and_header() {
        let e = engine(&[
            (0, 0, "Mês"),
            (1, 0, "Vendas"),
            (2, 0, "Custos"),
            (0, 1, "Jan"),
            (1, 1, "10"),
            (2, 1, "4"),
            (0, 2, "Fev"),
            (1, 2, "20,5"),
            (2, 2, "6"),
        ]);
        let all = Range { col: 0, row: 0, cols: 3, rows: 3 };
        let data = e.data_of(&Chart {
            id: 1,
            sheet: 0,
            kind: ChartKind::Column,
            title: String::new(),
            range: all,
            from_col: 4,
            from_row: 0,
            to_col: 8,
            to_row: 9,
            opts: Default::default(),
        });
        assert_eq!(data.categories, ["Jan", "Fev"]);
        assert_eq!(data.series.len(), 2);
        assert_eq!(data.series[0].name, "Vendas");
        assert_eq!(data.series[0].values, [Some(10.0), Some(20.5)]);
        assert_eq!(data.series[1].values, [Some(4.0), Some(6.0)]);

        // Só números: sem categorias nem títulos, as séries têm nome próprio.
        let e = engine(&[(0, 0, "1"), (1, 0, "2"), (0, 1, "3"), (1, 1, "4")]);
        let data = e.data_of(&Chart {
            id: 1,
            sheet: 0,
            kind: ChartKind::Line,
            title: String::new(),
            range: Range { col: 0, row: 0, cols: 2, rows: 2 },
            from_col: 4,
            from_row: 0,
            to_col: 8,
            to_row: 9,
            opts: Default::default(),
        });
        assert_eq!(data.categories, ["1", "2"]);
        assert_eq!(data.series.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Série 1", "Série 2"]);

        // Dispersão: a primeira coluna é o X (números), ou 1, 2, 3… se for de texto.
        let scatter = |e: &Engine| {
            e.data_of(&Chart {
                id: 1,
                sheet: 0,
                kind: ChartKind::Scatter,
                title: String::new(),
                range: Range { col: 0, row: 0, cols: 2, rows: 3 },
                from_col: 4,
                from_row: 0,
                to_col: 8,
                to_row: 9,
                opts: Default::default(),
            })
        };
        let numeric = engine(&[(0, 0, "X"), (1, 0, "Y"), (0, 1, "1,5"), (1, 1, "10"), (0, 2, "4"), (1, 2, "20")]);
        let data = scatter(&numeric);
        assert_eq!(data.x, [Some(1.5), Some(4.0)]);
        assert_eq!(data.series.len(), 1);
        let text = engine(&[(0, 0, "Mês"), (1, 0, "Y"), (0, 1, "Jan"), (1, 1, "10"), (0, 2, "Fev"), (1, 2, "20")]);
        assert_eq!(scatter(&text).x, [Some(1.0), Some(2.0)]);
    }

    #[test]
    fn charts_are_created_validated_updated_and_deleted() {
        let mut e =
            engine(&[(0, 0, "Mês"), (1, 0, "Vendas"), (0, 1, "Jan"), (1, 1, "10"), (0, 2, "Fev"), (1, 2, "20")]);
        let range = Range { col: 0, row: 0, cols: 2, rows: 3 };
        let view = e.add_chart(0, ChartKind::Bar, range).unwrap();
        // Uma série com título vira o título do gráfico; o gráfico fica ao lado dos dados.
        assert_eq!((view.chart.title.as_str(), view.chart.from_col, view.chart.from_row), ("Vendas", 3, 0));
        assert_eq!(e.charts(0).len(), 1);
        assert!(e.charts(1).is_empty());

        assert!(e.add_chart(0, ChartKind::Column, Range { col: 0, row: 0, cols: 0, rows: 3 }).is_err());
        assert!(e.add_chart(0, ChartKind::Column, Range { col: 0, row: 0, cols: 51, rows: 3 }).is_err());
        assert!(e.add_chart(9, ChartKind::Column, range).is_err());

        let mut moved = view.chart.clone();
        moved.kind = ChartKind::Pie;
        moved.title = "Novo".into();
        moved.to_col += 2;
        assert_eq!(e.update_chart(moved.clone()).unwrap().chart, moved);
        moved.to_col = 0;
        assert!(e.update_chart(moved).is_err());

        e.delete_chart(view.chart.id).unwrap();
        assert!(e.charts(0).is_empty());
        assert!(e.delete_chart(view.chart.id).is_err());
    }

    #[test]
    fn charts_survive_saving_and_reopening() {
        let mut e = engine(&[
            (0, 0, "Mês"),
            (1, 0, "Vendas"),
            (2, 0, "Custos"),
            (0, 1, "Jan"),
            (1, 1, "10"),
            (2, 1, "4"),
            (0, 2, "Fev"),
            (1, 2, "20"),
            (2, 2, "6"),
        ]);
        let range = Range { col: 0, row: 0, cols: 3, rows: 3 };
        for kind in [ChartKind::Column, ChartKind::Bar, ChartKind::Line, ChartKind::Pie] {
            let mut chart = e.add_chart(0, kind, range).unwrap().chart;
            chart.title = format!("Gráfico & <{kind:?}>");
            e.update_chart(chart).unwrap();
        }
        // Planilha com nome que pede aspas, com um gráfico também.
        let second = e.add_sheet().unwrap();
        e.rename_sheet(second, "Dados d'água").unwrap();
        e.set_cell(second, 0, 0, "x").unwrap();
        e.set_cell(second, 0, 1, "5").unwrap();
        e.add_chart(second, ChartKind::Column, Range { col: 0, row: 0, cols: 1, rows: 2 }).unwrap();

        let path = temp_xlsx("charts");
        e.save(&path).unwrap();
        let reopened = Engine::open(&path).unwrap();
        // Salvar de novo o que veio do arquivo não perde nem duplica nada.
        let again = temp_xlsx("charts-again");
        reopened.save(&again).unwrap();
        let twice = Engine::open(&again).unwrap();
        fs::remove_file(&path).unwrap();
        fs::remove_file(&again).unwrap();

        for engine in [&reopened, &twice] {
            let first: Vec<_> = engine
                .charts(0)
                .into_iter()
                .map(|v| (v.chart.kind, v.chart.title, v.chart.range, v.chart.from_col, v.chart.to_col, v.chart.to_row))
                .collect();
            let expected: Vec<_> = e
                .charts(0)
                .into_iter()
                .map(|v| (v.chart.kind, v.chart.title, v.chart.range, v.chart.from_col, v.chart.to_col, v.chart.to_row))
                .collect();
            assert_eq!(first, expected);
            assert_eq!(engine.charts(second).len(), 1);
            assert_eq!(engine.charts(second)[0].chart.range, Range { col: 0, row: 0, cols: 1, rows: 2 });
            assert_eq!(engine.charts(0)[0].data.series.len(), 2);
        }
    }

    #[test]
    fn charts_and_validations_follow_undo_redo() {
        let mut e = engine(&[(0, 0, "A"), (0, 1, "1"), (0, 2, "2")]);
        let range = Range { col: 0, row: 0, cols: 1, rows: 3 };
        let view = e.add_chart(0, ChartKind::Column, range).unwrap();
        assert_eq!(e.charts(0).len(), 1);
        e.undo().unwrap();
        assert_eq!(e.charts(0).len(), 0);
        e.redo().unwrap();
        assert_eq!(e.charts(0).len(), 1);

        let mut changed = view.chart.clone();
        changed.title = "Novo".into();
        e.update_chart(changed).unwrap();
        assert_eq!(e.charts(0)[0].chart.title, "Novo");
        e.undo().unwrap();
        assert_ne!(e.charts(0)[0].chart.title, "Novo");

        e.delete_chart(view.chart.id).unwrap();
        assert_eq!(e.charts(0).len(), 0);
        e.undo().unwrap();
        assert_eq!(e.charts(0).len(), 1);
        e.redo().unwrap();
        assert_eq!(e.charts(0).len(), 0);
    }

    #[test]
    fn chart_options_survive_xlsx() {
        use crate::chart_trend::{Trend, TrendKind};
        use crate::charts::{ChartOptions, LegendPos, SeriesStyle, Stacking};
        let mut e = engine(&[
            (0, 0, "Mês"),
            (1, 0, "Vendas"),
            (2, 0, "Margem"),
            (3, 0, "Custos"),
            (0, 1, "Jan"),
            (1, 1, "10"),
            (2, 1, "0,2"),
            (3, 1, "4"),
            (0, 2, "Fev"),
            (1, 2, "20"),
            (2, 2, "0,3"),
            (3, 2, "6"),
            (0, 3, "Mar"),
            (1, 3, "15"),
            (2, 3, "0,25"),
            (3, 3, "9"),
        ]);
        let range = Range { col: 0, row: 0, cols: 4, rows: 4 };
        let trend = |kind| Some(Trend { kind, order: 3, period: 2, equation: true, r2: true });
        let combo = ChartOptions {
            labels: true,
            x_title: "Meses".into(),
            y_title: "Reais".into(),
            y_min: Some(0.0),
            y_max: Some(40.0),
            grid: false,
            smooth: true,
            legend: LegendPos::Right,
            styles: vec![
                SeriesStyle { color: Some("#112233".into()), trend: trend(TrendKind::Poly), ..Default::default() },
                SeriesStyle { line: true, secondary: true, ..Default::default() },
                SeriesStyle { trend: trend(TrendKind::Moving), ..Default::default() },
            ],
            ..Default::default()
        };
        let variants = [
            (ChartKind::Column, combo),
            (ChartKind::Area, ChartOptions { stacking: Stacking::Percent, ..Default::default() }),
            (
                ChartKind::Bar,
                ChartOptions { stacking: Stacking::Stacked, legend: LegendPos::Top, ..Default::default() },
            ),
            (
                ChartKind::Line,
                ChartOptions {
                    styles: vec![SeriesStyle {
                        secondary: true,
                        trend: trend(TrendKind::Linear),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ),
            (ChartKind::Scatter, ChartOptions { x_title: "X".into(), ..Default::default() }),
            (ChartKind::Donut, ChartOptions { labels: true, legend: LegendPos::Left, ..Default::default() }),
        ];
        for (slot, (kind, opts)) in variants.into_iter().enumerate() {
            let mut chart = e.add_chart(0, kind, range).unwrap().chart;
            chart.opts = opts;
            // Um embaixo do outro, para poder ver cada um.
            chart.from_row = slot as u32 * 16;
            chart.to_row = chart.from_row + 14;
            e.update_chart(chart).unwrap();
        }
        let path = temp_xlsx("chart-options");
        e.save(&path).unwrap();
        if let Ok(copy) = std::env::var("ABACUS_KEEP_XLSX") {
            fs::copy(&path, copy).unwrap();
        }
        let back = Engine::open(&path).unwrap();
        fs::remove_file(&path).unwrap();
        let strip = |engine: &Engine| -> Vec<_> {
            engine.charts(0).into_iter().map(|v| (v.chart.kind, v.chart.range, v.chart.opts)).collect()
        };
        assert_eq!(strip(&back), strip(&e));
        // Os dados da dispersão usam a coluna de meses como X só se for número; aqui são textos.
        assert_eq!(back.charts(0).len(), 6);
    }

    #[test]
    fn deleting_a_sheet_drops_and_renumbers_its_charts() {
        let mut e = engine(&[(0, 0, "a"), (0, 1, "1")]);
        let second = e.add_sheet().unwrap();
        e.set_cell(second, 0, 0, "b").unwrap();
        e.set_cell(second, 0, 1, "2").unwrap();
        let range = Range { col: 0, row: 0, cols: 1, rows: 2 };
        e.add_chart(0, ChartKind::Column, range).unwrap();
        e.add_chart(second, ChartKind::Line, range).unwrap();
        e.delete_sheet(0).unwrap();
        assert_eq!(e.charts(0).len(), 1);
        assert_eq!(e.charts(0)[0].chart.kind, ChartKind::Line);
    }

    fn rule(range: &str, kind: crate::conditional::CondKind, value: &str) -> crate::conditional::CondRule {
        crate::conditional::CondRule {
            index: None,
            range: range.into(),
            kind,
            value: value.into(),
            value2: String::new(),
            fill: Some("#FFC7CE".into()),
            color: Some("#9C0006".into()),
            mid: None,
            bold: true,
        }
    }

    #[test]
    fn conditional_rules_paint_cells_and_roundtrip() {
        use crate::conditional::CondKind;
        let mut e = engine(&[(0, 0, "10"), (0, 1, "20,5"), (0, 2, "30"), (0, 3, "texto")]);
        e.add_cond_rule(0, rule("A1:A4", CondKind::Greater, "15")).unwrap();
        // Só o que passa de 15 ganha cor de fundo, cor de texto e negrito.
        assert!(cell(&e, 0, 0).unwrap().style.is_none());
        let painted = cell(&e, 0, 1).unwrap().style.unwrap();
        assert_eq!(
            (painted.fill.as_deref(), painted.color.as_deref(), painted.bold),
            (Some("#FFC7CE"), Some("#9C0006"), true)
        );
        assert!(cell(&e, 0, 2).unwrap().style.unwrap().bold);

        let rules = e.cond_rules(0).unwrap();
        assert_eq!(rules.len(), 1);
        assert_eq!(
            (rules[0].kind, rules[0].value.as_str(), rules[0].range.as_str()),
            (CondKind::Greater, "15", "A1:A4")
        );
        assert_eq!(rules[0].fill.as_deref(), Some("#FFC7CE"));

        // Trocar a regra repinta; o resultado sobrevive a salvar e abrir.
        let mut changed = rules[0].clone();
        changed.kind = CondKind::Less;
        changed.value = "15".into();
        e.update_cond_rule(0, changed).unwrap();
        assert!(cell(&e, 0, 0).unwrap().style.unwrap().bold);
        assert!(cell(&e, 0, 1).unwrap().style.is_none());

        let path = temp_xlsx("cond");
        e.save(&path).unwrap();
        let reopened = Engine::open(&path).unwrap();
        fs::remove_file(&path).unwrap();
        let again = reopened.cond_rules(0).unwrap();
        assert_eq!((again[0].kind, again[0].value.as_str()), (CondKind::Less, "15"));
        assert_eq!(cell(&reopened, 0, 0).unwrap().style.unwrap().fill.as_deref(), Some("#FFC7CE"));

        e.delete_cond_rule(0, 0).unwrap();
        assert!(e.cond_rules(0).unwrap().is_empty());
        assert!(cell(&e, 0, 0).unwrap().style.is_none());
    }

    #[test]
    fn conditional_rules_cover_text_between_scales_and_bars() {
        use crate::conditional::CondKind;
        let mut e = engine(&[(0, 0, "10"), (0, 1, "20"), (0, 2, "30"), (1, 0, "Recife"), (1, 1, "Olinda")]);
        let mut between = rule("A1:A3", CondKind::Between, "15");
        between.value2 = "25".into();
        e.add_cond_rule(0, between).unwrap();
        assert!(cell(&e, 0, 0).unwrap().style.is_none());
        assert!(cell(&e, 0, 1).unwrap().style.unwrap().bold);
        assert_eq!(e.cond_rules(0).unwrap()[0].value2, "25");

        e.add_cond_rule(0, rule("B1:B2", CondKind::Contains, "rec")).unwrap();
        assert!(cell(&e, 1, 0).unwrap().style.unwrap().bold);
        assert!(cell(&e, 1, 1).unwrap().style.is_none());

        let mut scale = rule("A1:A3", CondKind::ColorScale, "");
        scale.color = Some("#FFFFFF".into());
        scale.fill = Some("#FF0000".into());
        e.add_cond_rule(0, scale.clone()).unwrap();
        assert_eq!(cell(&e, 0, 0).unwrap().style.and_then(|s| s.fill).as_deref(), Some("#FFFFFF"));
        assert_eq!(cell(&e, 0, 2).unwrap().style.and_then(|s| s.fill).as_deref(), Some("#FF0000"));

        let mut bars = rule("A1:A3", CondKind::DataBar, "");
        bars.fill = Some("#638EC6".into());
        e.add_cond_rule(0, bars).unwrap();
        let bar = cell(&e, 0, 2).unwrap().bar.unwrap();
        assert_eq!((bar.value, bar.axis, bar.color.as_str()), (1.0, 0.0, "#638EC6"));
        let first = cell(&e, 0, 0).unwrap().bar.unwrap();
        assert!((first.value - 1.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn conditional_rules_reject_bad_input() {
        use crate::conditional::CondKind;
        let mut e = engine(&[(0, 0, "1")]);
        assert!(e.add_cond_rule(0, rule("A1", CondKind::Greater, "")).is_err());
        assert!(e.add_cond_rule(0, rule("A1", CondKind::Between, "1")).is_err());
        assert!(e.add_cond_rule(0, rule("not a range", CondKind::Greater, "1")).is_err());
        assert!(e.add_cond_rule(0, rule("A1", CondKind::Top, "0")).is_err());
        assert!(e.add_cond_rule(0, rule("A1", CondKind::Other, "")).is_err());
        let mut no_look = rule("A1", CondKind::Greater, "1");
        (no_look.fill, no_look.color, no_look.bold) = (None, None, false);
        assert!(e.add_cond_rule(0, no_look).is_err());
        let mut bad = rule("A1", CondKind::Greater, "1");
        bad.fill = Some("vermelho".into());
        assert!(e.add_cond_rule(0, bad).is_err());
        assert!(e.update_cond_rule(0, rule("A1", CondKind::Greater, "1")).is_err());
        assert!(e.delete_cond_rule(0, 7).is_err());
        assert!(e.cond_rules(0).unwrap().is_empty());
    }

    fn dv(
        range: &str,
        kind: crate::validation::ValidationKind,
        value: &str,
        value2: &str,
    ) -> crate::validation::Validation {
        use crate::validation::ValidationOp;
        crate::validation::Validation {
            id: 0,
            sheet: 0,
            range: range.into(),
            kind,
            operator: if value2.is_empty() { ValidationOp::GreaterEqual } else { ValidationOp::Between },
            value: value.into(),
            value2: value2.into(),
            message: String::new(),
            error_title: String::new(),
            error_style: Default::default(),
            input_title: String::new(),
            input_message: String::new(),
        }
    }

    #[test]
    fn validation_blocks_bad_input_and_offers_lists() {
        use crate::validation::ValidationKind::*;
        let mut e = engine(&[(5, 0, "Sim"), (5, 1, "Não")]);
        e.add_validation(0, dv("A1:A3", Whole, "1", "10")).unwrap();
        e.add_validation(0, dv("B1", List, "Sim; Não", "")).unwrap();
        e.add_validation(0, dv("C1", List, "=F1:F2", "")).unwrap();
        e.add_validation(0, dv("D1", Decimal, "0,5", "")).unwrap();
        e.add_validation(0, dv("E1", TextLength, "3", "")).unwrap();

        assert!(e.set_cell(0, 0, 0, "5").is_ok());
        let err = e.set_cell(0, 0, 1, "11").unwrap_err();
        assert!(err.starts_with("Validação: Digite um número inteiro entre 1 e 10"), "{err}");
        assert!(e.set_cell(0, 0, 1, "2,5").is_err());
        assert!(e.set_cell(0, 0, 1, "abc").is_err());
        assert!(e.set_cell(0, 0, 1, "").is_ok());
        assert!(e.set_cell(0, 0, 2, "=1+1").is_ok());
        assert!(e.set_cell(0, 1, 0, "sim").is_ok());
        assert!(e.set_cell(0, 1, 0, "Talvez").is_err());
        assert!(e.set_cell(0, 2, 0, "Não").is_ok());
        assert!(e.set_cell(0, 2, 0, "Sim?").is_err());
        assert!(e.set_cell(0, 3, 0, "0,5").is_ok());
        assert!(e.set_cell(0, 3, 0, "0,4").is_err());
        assert!(e.set_cell(0, 4, 0, "abc").is_ok());
        assert!(e.set_cell(0, 4, 0, "ab").is_err());
        assert_eq!(e.list_options(0, 1, 0).unwrap().unwrap(), vec!["Sim", "Não"]);
        assert_eq!(e.list_options(0, 2, 0).unwrap().unwrap(), vec!["Sim", "Não"]);
        assert!(e.list_options(0, 0, 0).unwrap().is_none());
    }

    #[test]
    fn validation_rejects_bad_rules_and_follows_sheets() {
        use crate::validation::ValidationKind::*;
        let mut e = engine(&[]);
        assert!(e.add_validation(0, dv("xx", Whole, "1", "")).is_err());
        assert!(e.add_validation(0, dv("A1", Whole, "um", "")).is_err());
        assert!(e.add_validation(0, dv("A1", Whole, "1", "x")).is_err());
        assert!(e.add_validation(0, dv("A1", List, "", "")).is_err());
        assert!(e.add_validation(0, dv("A1", List, "a, b", "")).is_err());
        assert!(e.add_validation(9, dv("A1", Whole, "1", "")).is_err());
        e.add_validation(0, dv("A1", Whole, "1", "")).unwrap();
        let id = e.validations(0)[0].id;
        assert!(e.delete_validation(id).is_ok());
        assert!(e.delete_validation(id).is_err());
    }

    #[test]
    fn validation_roundtrips_through_xlsx() {
        use crate::validation::ValidationKind::*;
        let mut e = engine(&[(5, 0, "x")]);
        e.add_validation(0, dv("A1:A3", Whole, "1", "10")).unwrap();
        e.add_validation(0, dv("B1", List, "Sim; Não", "")).unwrap();
        e.add_validation(0, dv("C1", List, "=F1:F2", "")).unwrap();
        e.add_validation(0, dv("D1", Decimal, "0,5", "")).unwrap();
        e.add_validation(0, dv("E1", TextLength, "3", "")).unwrap();
        let path = temp_xlsx("validacao");
        e.save(&path).unwrap();
        if let Ok(copy) = std::env::var("ABACUS_KEEP_XLSX") {
            fs::copy(&path, copy).unwrap();
        }
        let back = Engine::open(&path).unwrap();
        fs::remove_file(&path).unwrap();
        let strip = |list: Vec<crate::validation::Validation>| {
            list.into_iter()
                .map(|mut r| {
                    r.id = 0;
                    r
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(strip(back.validations(0)), strip(e.validations(0)));
    }

    /// Região, produto e vendas em A1:C6.
    fn sales() -> Engine {
        engine(&[
            (0, 0, "Região"),
            (1, 0, "Produto"),
            (2, 0, "Vendas"),
            (0, 1, "Sul"),
            (1, 1, "A"),
            (2, 1, "10"),
            (0, 2, "Sul"),
            (1, 2, "B"),
            (2, 2, "20,5"),
            (0, 3, "Norte"),
            (1, 3, "A"),
            (2, 3, "30"),
            (0, 4, "Norte"),
            (1, 4, "A"),
            (2, 4, "40"),
            (0, 5, "Norte"),
            (1, 5, "B"),
            (2, 5, "50"),
        ])
    }

    fn pv(rows: &[&str], cols: &[&str]) -> crate::pivot::Pivot {
        use crate::pivot::*;
        let field = |n: &&str| Field {
            name: n.to_string(),
            group: Group::None,
            step: 10.0,
            sort: SortKind::LabelAsc,
            sort_value: 0,
            top: None,
        };
        Pivot {
            id: 0,
            source_sheet: 0,
            source: "A1:C6".into(),
            sheet: 0,
            col: 5,
            row: 1,
            rows: rows.iter().map(field).collect(),
            cols: cols.iter().map(field).collect(),
            values: vec![ValueField {
                field: "Vendas".into(),
                agg: Agg::Sum,
                show_as: ShowAs::Normal,
                title: String::new(),
                format: String::new(),
                formula: String::new(),
            }],
            filters: vec![],
            grand_rows: true,
            grand_cols: true,
            subtotals: true,
            repeat_labels: false,
            slicers: Vec::new(),
            collapsed_rows: Vec::new(),
            collapsed_cols: Vec::new(),
            width: 0,
            height: 0,
            chart_area: None,
            chart_names: Vec::new(),
        }
    }

    #[test]
    fn pivots_follow_inserted_and_deleted_rows_and_columns() {
        let mut e = sales();
        e.add_pivot(pv(&["Região"], &["Produto"])).unwrap();
        // Linha acima da origem e da tabela: tudo desce um.
        e.change_structure(0, Structure::InsertRows, 0, 1).unwrap();
        let p = &e.pivots(0)[0];
        assert_eq!((p.source.as_str(), p.row), ("A2:C7", 2));
        assert_eq!(shown(&e, 5, 2), "Soma de Vendas");
        assert_eq!(shown(&e, 8, 6), "150,5");
        assert_eq!(shown(&e, 5, 1), "", "a grade antiga não deixa rastro");
        // Linha no meio dos dados: a origem cresce e a tabela continua certa.
        e.change_structure(0, Structure::InsertRows, 4, 1).unwrap();
        assert_eq!(e.pivots(0)[0].source, "A2:C8");
        assert_eq!(shown(&e, 8, 6), "150,5");
        // Excluir essa linha volta ao tamanho de antes.
        e.change_structure(0, Structure::DeleteRows, 4, 1).unwrap();
        assert_eq!(e.pivots(0)[0].source, "A2:C7");
        // Coluna à esquerda de tudo.
        e.change_structure(0, Structure::InsertCols, 0, 1).unwrap();
        let p = &e.pivots(0)[0];
        assert_eq!((p.source.as_str(), p.col), ("B2:D7", 6));
        assert_eq!(shown(&e, 9, 6), "150,5");
        // Tudo num só desfazer.
        e.undo().unwrap();
        let p = &e.pivots(0)[0];
        assert_eq!((p.source.as_str(), p.col), ("A2:C7", 5));
        assert_eq!(shown(&e, 8, 6), "150,5");
    }

    #[test]
    fn pivot_detail_opens_the_source_records_of_a_cell() {
        let mut e = sales();
        e.add_pivot(pv(&["Região"], &["Produto"])).unwrap();
        // Norte × A: duas linhas de origem (30 e 40).
        let sheet = e.pivot_detail(1, 3, 6).unwrap();
        assert_eq!(e.sheet_names()[sheet as usize], "Detalhes 1");
        assert_eq!(e.view_of_cell(sheet, 0, 0).unwrap().unwrap().display, "Região");
        assert_eq!(e.view_of_cell(sheet, 2, 1).unwrap().unwrap().display, "30");
        assert_eq!(e.view_of_cell(sheet, 2, 2).unwrap().unwrap().display, "40");
        assert!(e.view_of_cell(sheet, 2, 3).unwrap().is_none());
        // O total geral traz todos os registros.
        let all = e.pivot_detail(1, 5, 8).unwrap();
        assert_eq!(e.sheet_names()[all as usize], "Detalhes 2");
        assert_eq!(e.view_of_cell(all, 2, 5).unwrap().unwrap().display, "50");
        // Cabeçalhos e células vazias não têm detalhes.
        assert!(e.pivot_detail(1, 1, 5).is_err());
        assert!(e.pivot_detail(1, 4, 0).is_err());
        // Tudo voltou num passo do desfazer.
        e.undo().unwrap();
        assert_eq!(e.sheet_names().len(), 2);
    }

    #[test]
    fn pivot_groups_fold_and_unfold_in_one_undo_step() {
        let mut e = sales();
        e.add_pivot(pv(&["Região", "Produto"], &[])).unwrap();
        let before = e.pivots(0)[0].height;
        let marks = e.pivot_marks(0);
        assert!(marks.iter().all(|m| m.pivot == 1 && m.axis == "rows" && !m.collapsed));
        let first = marks[0].clone();
        let folded = e.pivot_toggle(1, "rows", first.key.clone(), true).unwrap();
        assert!(folded.height < before);
        assert!(e.pivot_marks(0).iter().any(|m| m.collapsed && m.key == first.key));
        e.undo().unwrap();
        assert_eq!(e.pivots(0)[0].height, before);
        assert!(e.pivots(0)[0].collapsed_rows.is_empty());
        // Recolher e expandir tudo.
        let all = e.pivot_fold_all(1, "rows", true).unwrap();
        assert!(all.height < before);
        assert!(e.pivot_marks(0).iter().all(|m| m.collapsed));
        let open = e.pivot_fold_all(1, "rows", false).unwrap();
        assert_eq!(open.height, before);
        assert!(e.pivot_toggle(1, "diagonal", vec![], true).is_err());
    }

    #[test]
    fn pivot_whose_source_is_deleted_keeps_its_values() {
        let mut e = sales();
        e.add_pivot(pv(&["Região"], &[])).unwrap();
        e.change_structure(0, Structure::DeleteRows, 0, 6).unwrap();
        assert!(e.pivots(0).is_empty());
    }

    #[test]
    fn pivot_writes_the_grid_and_follows_updates() {
        let mut e = sales();
        let made = e.add_pivot(pv(&["Região"], &["Produto"])).unwrap();
        assert_eq!((made.id, made.width, made.height), (1, 4, 5));
        assert_eq!(shown(&e, 5, 1), "Soma de Vendas");
        assert_eq!(shown(&e, 5, 3), "Norte");
        assert_eq!(shown(&e, 6, 3), "70");
        assert_eq!(shown(&e, 7, 4), "20,5");
        assert_eq!(shown(&e, 8, 5), "150,5");
        assert!(cell(&e, 5, 5).unwrap().style.is_some_and(|s| s.bold));

        // Muda os dados e atualiza; a definição muda para uma tabela menor e o resto some.
        e.set_cell(0, 2, 1, "100").unwrap();
        // Mexer nos dados de origem já refaz a tabela.
        assert_eq!(shown(&e, 6, 4), "100");
        let again = e.refresh_pivot(1).unwrap();
        assert_eq!(again.height, 5);
        assert_eq!(shown(&e, 6, 4), "100");
        let mut small = pv(&["Região"], &[]);
        small.id = 1;
        let small = e.update_pivot(small).unwrap();
        assert_eq!((small.width, small.height), (2, 4));
        assert_eq!(shown(&e, 8, 5), "");
        assert_eq!(shown(&e, 5, 4), "Total Geral");
        e.delete_pivot(1, true).unwrap();
        assert_eq!(shown(&e, 5, 4), "");
        assert!(e.pivots(0).is_empty());
    }

    #[test]
    fn pivot_refuses_overlaps_and_bad_definitions() {
        let mut e = sales();
        let mut on_data = pv(&["Região"], &[]);
        on_data.col = 1;
        on_data.row = 2;
        assert!(e.add_pivot(on_data).unwrap_err().contains("origem"));
        e.set_cell(0, 6, 2, "ocupada").unwrap();
        let busy = e.add_pivot(pv(&["Região"], &[])).unwrap_err();
        assert!(busy.contains("G3") && busy.contains("dados"), "{busy}");
        let mut no_field = pv(&["Nada"], &[]);
        no_field.col = 10;
        assert!(e.add_pivot(no_field).is_err());
        let mut no_values = pv(&["Região"], &[]);
        no_values.col = 20;
        no_values.values.clear();
        no_values.rows.clear();
        no_values.cols.clear();
        assert_eq!(e.add_pivot(no_values).unwrap().width, 1);
        let ok = e.add_pivot(pv(&["Produto"], &[]).clone());
        assert!(ok.is_err());
        let mut second = pv(&["Produto"], &[]);
        second.col = 10;
        e.add_pivot(second).unwrap();
        let mut over = pv(&["Região"], &[]);
        over.col = 10;
        over.row = 2;
        assert!(e.add_pivot(over).unwrap_err().contains("outra tabela"));
        assert_eq!(e.pivot_fields(0, "A1:C6").unwrap(), ["Região", "Produto", "Vendas"]);
        let items = e.pivot_items(0, "A1:C6", pv(&["Produto"], &[]).rows[0].clone()).unwrap();
        assert_eq!(items, ["A", "B"]);
    }

    #[test]
    fn pivot_exports_native_excel_parts() {
        use crate::pivot::*;
        let mut e = sales();
        let mut p = pv(&["Região"], &["Produto"]);
        p.values.push(ValueField {
            field: String::new(),
            agg: Agg::Calc,
            show_as: ShowAs::Normal,
            title: "Dobro".into(),
            format: String::new(),
            formula: "[Vendas] * 2".into(),
        });
        e.add_pivot(p).unwrap();
        let mut filtered = pv(&["Produto"], &[]);
        filtered.col = 12;
        filtered.filters = vec![Filter { field: "Região".into(), hidden: vec!["Sul".into()] }];
        e.add_pivot(filtered).unwrap();
        let mut grouped = pv(&["Região"], &[]);
        grouped.col = 20;
        grouped.rows[0].top = Some(1);
        e.add_pivot(grouped).unwrap();
        let path = temp_xlsx("nativa");
        e.save(&path).unwrap();
        if let Ok(copy) = std::env::var("ABACUS_KEEP_XLSX") {
            fs::copy(&path, copy).unwrap();
        }
        let parts = crate::package::read_parts(&fs::read(&path).unwrap()).unwrap();
        let names: Vec<&str> = parts.iter().map(|(n, _)| n.as_str()).collect();
        // Duas tabelas nativas; a de "primeiros N" fica só como valores.
        assert!(names.contains(&"xl/pivotTables/pivotTable2.xml"), "{names:?}");
        assert!(!names.contains(&"xl/pivotTables/pivotTable3.xml"));
        let back = Engine::open(&path).unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!(back.pivots(0), e.pivots(0));
    }

    #[test]
    fn pivot_definitions_survive_xlsx_and_sheet_deletion() {
        let mut e = sales();
        let mut p = pv(&["Região"], &["Produto"]);
        p.values[0].format = "0.00".into();
        p.filters = vec![crate::pivot::Filter { field: "Produto".into(), hidden: vec!["B".into()] }];
        p.slicers = vec![crate::pivot::Filter { field: "Região".into(), hidden: vec!["Sul".into()] }];
        p.collapsed_rows = vec![vec!["Norte".into()]];
        e.add_pivot(p).unwrap();
        let path = temp_xlsx("dinamica");
        e.save(&path).unwrap();
        if let Ok(copy) = std::env::var("ABACUS_KEEP_XLSX") {
            fs::copy(&path, copy).unwrap();
        }
        let back = Engine::open(&path).unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!(back.pivots(0), e.pivots(0));
        assert_eq!(shown(&back, 5, 5), "Norte");

        let mut e = sales();
        let sheet = e.add_sheet().unwrap();
        let mut other = pv(&["Região"], &[]);
        other.sheet = sheet;
        other.col = 0;
        other.row = 0;
        e.add_pivot(other).unwrap();
        assert_eq!(e.pivots(sheet).len(), 1);
        e.delete_sheet(sheet).unwrap();
        assert!(e.pivots(0).is_empty() && e.pivots(sheet).is_empty());
    }

    #[test]
    fn open_undo_step_adds_exactly_one_step() {
        let mut e = engine(&[(0, 0, "a")]);
        let before = e.model.undo_depth();
        e.open_undo_step().unwrap();
        assert_eq!(e.model.undo_depth(), before + 1);
        let width = e.model.get_column_width(0, 1).unwrap();
        e.undo().unwrap();
        assert_eq!(e.model.undo_depth(), before);
        assert_eq!(e.model.get_column_width(0, 1).unwrap(), width);
    }

    #[test]
    fn charts_follow_inserted_and_deleted_rows_and_columns() {
        let mut e = engine(&[(0, 0, "A"), (0, 1, "1"), (0, 2, "2")]);
        let range = Range { col: 0, row: 0, cols: 1, rows: 3 };
        e.add_chart(0, ChartKind::Column, range).unwrap();
        let start = e.charts(0)[0].chart.clone();
        e.change_structure(0, Structure::InsertRows, 0, 2).unwrap();
        let moved = &e.charts(0)[0].chart;
        assert_eq!((moved.range.row, moved.from_row), (start.range.row + 2, start.from_row + 2));
        e.change_structure(0, Structure::InsertCols, 0, 1).unwrap();
        assert_eq!(e.charts(0)[0].chart.range.col, 1);
        e.undo().unwrap();
        assert_eq!(e.charts(0)[0].chart.range.col, 0);
        e.change_structure(0, Structure::DeleteRows, 2, 1).unwrap();
        assert_eq!(e.charts(0)[0].chart.range.rows, 2);
        e.change_structure(0, Structure::DeleteCols, 0, 1).unwrap();
        assert!(e.charts(0).is_empty());
    }

    #[test]
    fn chart_follows_its_pivot_table() {
        let mut e = sales();
        let pivot = e.add_pivot(pv(&["Região"], &[])).unwrap();
        let view = e.add_pivot_chart(pivot.id, ChartKind::Column).unwrap();
        assert_eq!(view.chart.opts.pivot, Some(pivot.id));
        let first = view.chart.range;
        // O gráfico não inclui a linha de total.
        assert_eq!(first.rows, pivot.chart_area.unwrap().rows);
        assert!(first.rows < pivot.height);
        assert_eq!(view.data.series.len(), 1);
        assert_eq!(view.data.series[0].name, "Soma de Vendas");

        let mut wider = pivot.clone();
        wider.cols = pv(&[], &["Produto"]).cols;
        e.update_pivot(wider).unwrap();
        let after = &e.charts(0)[0];
        assert!(after.chart.range.cols > first.cols);
        assert_eq!(after.chart.opts.pivot, Some(pivot.id));

        // Com um campo em colunas, as séries levam o nome dos itens, não "Série n".
        let names: Vec<String> = e.charts(0)[0].data.series.iter().map(|s| s.name.clone()).collect();
        assert_eq!(names, ["A", "B"]);
        e.undo().unwrap();
        assert_eq!(e.charts(0)[0].chart.range, first);

        // Mudar os dados à mão solta o gráfico da tabela.
        let mut manual = e.charts(0)[0].chart.clone();
        manual.range.rows -= 1;
        e.update_chart(manual).unwrap();
        assert_eq!(e.charts(0)[0].chart.opts.pivot, None);
    }

    #[test]
    fn pivot_changes_undo_in_one_step() {
        let mut e = sales();
        let before = e.model.undo_depth();
        e.add_pivot(pv(&["Região"], &["Produto"])).unwrap();
        assert_eq!(e.model.undo_depth(), before + 1);
        // Mexer nos dados refaz a tabela e volta junto com a edição.
        let made = e.model.undo_depth();
        e.set_cell(0, 2, 1, "100").unwrap();
        assert_eq!(e.model.undo_depth(), made + 1);
        assert_eq!(shown(&e, 6, 4), "100");
        e.undo().unwrap();
        assert_eq!(shown(&e, 6, 4), "10");
        assert_eq!(shown(&e, 2, 1), "10");
        // Desfazer a criação apaga a grade e a definição.
        e.undo().unwrap();
        assert_eq!(shown(&e, 5, 1), "");
        assert!(e.pivots(0).is_empty());
        // Refazer traz a definição de volta.
        e.redo().unwrap();
        assert_eq!(e.pivots(0).len(), 1);
        assert_eq!(shown(&e, 5, 1), "Soma de Vendas");

        // Desfazer uma alteração também devolve a definição anterior.
        let mut changed = e.pivots(0)[0].clone();
        changed.cols.clear();
        e.update_pivot(changed).unwrap();
        assert!(e.pivots(0)[0].cols.is_empty());
        e.undo().unwrap();
        assert_eq!(e.pivots(0)[0].cols.len(), 1);
        e.redo().unwrap();
        assert!(e.pivots(0)[0].cols.is_empty());
    }

    #[test]
    fn open_reports_missing_or_invalid_files() {
        assert!(Engine::open(&temp_xlsx("nao-existe")).is_err());

        let path = temp_xlsx("invalido");
        fs::write(&path, "isto não é um xlsx").unwrap();
        let result = Engine::open(&path);
        fs::remove_file(&path).unwrap();
        assert!(result.is_err());
    }

    #[test]
    fn pastes_html_formatting_in_one_undo_step() {
        let mut e = Engine::new().unwrap();
        let html = "<table><tr><td style=\"font-weight:bold;background:#ffff00\">Nome</td><td>Valor</td></tr>\
                    <tr><td>Ana</td><td align=right><i>5</i></td></tr></table>";
        let depth = e.model.undo_depth();
        e.paste(0, 0, 0, "Nome\tValor\nAna\t5", Some(html)).unwrap();
        let view = |e: &Engine, col, row| e.view_of_cell(0, col, row).unwrap().unwrap();
        let header = view(&e, 0, 0).style.unwrap();
        assert!(header.bold);
        assert_eq!(header.fill.as_deref(), Some("#ffff00"));
        assert_eq!(view(&e, 0, 1).style, None);
        let value = view(&e, 1, 1).style.unwrap();
        assert!(value.italic);
        assert_eq!(value.align, Some(Align::Right));
        // Um desfazer só leva texto e formatação.
        e.undo().unwrap();
        assert_eq!(e.model.undo_depth(), depth);
        assert!(e.view_of_cell(0, 0, 0).unwrap().is_none());
    }

    #[test]
    fn html_with_other_shape_than_text_only_pastes_text() {
        let mut e = Engine::new().unwrap();
        e.paste(0, 0, 0, "a\tb", Some("<table><tr><td><b>a</b></td></tr></table>")).unwrap();
        let cell = e.view_of_cell(0, 0, 0).unwrap().unwrap();
        assert_eq!(cell.input, "a");
        assert_eq!(cell.style, None);
    }

    #[test]
    fn font_and_size_are_set_and_painted_in_one_undo_step() {
        let mut e = Engine::new().unwrap();
        e.set_cell(0, 0, 0, "a").unwrap();
        e.set_cell(0, 1, 0, "b").unwrap();
        let one = Range { col: 0, row: 0, cols: 1, rows: 1 };
        e.format(0, one, StyleProperty::Font, "Georgia").unwrap();
        e.format(0, one, StyleProperty::Fontsize, "20").unwrap();
        e.format(0, one, StyleProperty::Bold, "true").unwrap();
        let source = e.view_of_cell(0, 0, 0).unwrap().unwrap().style.unwrap();
        assert_eq!(source.font.as_deref(), Some("Georgia"));
        assert!(source.size.is_some_and(|size| size > 100));

        let paint = PaintStyle {
            bold: true,
            italic: false,
            underline: false,
            strike: false,
            color: "#ff0000".into(),
            fill: String::new(),
            align: "center".into(),
            valign: "bottom".into(),
            wrap: false,
            num_fmt: "0.00".into(),
            pt: 20,
            font: "Georgia".into(),
        };
        let depth = e.model.undo_depth();
        e.paint(0, Range { col: 1, row: 0, cols: 1, rows: 1 }, &paint).unwrap();
        let target = e.view_of_cell(0, 1, 0).unwrap().unwrap().style.unwrap();
        assert!(target.bold);
        assert_eq!(target.font.as_deref(), Some("Georgia"));
        assert_eq!(target.color.as_deref(), Some("#ff0000"));
        assert_eq!(target.align, Some(Align::Center));
        assert_eq!(target.num_fmt.as_deref(), Some("0.00"));
        e.undo().unwrap();
        assert_eq!(e.model.undo_depth(), depth);
        assert_eq!(e.view_of_cell(0, 1, 0).unwrap().unwrap().style, None);
    }

    #[test]
    fn formats_a_range_as_a_table_in_one_undo_step() {
        let mut e = Engine::new().unwrap();
        for (row, text) in ["Nome", "Ana", "Bia", "Caio"].iter().enumerate() {
            e.set_cell(0, 0, row as u32, text).unwrap();
        }
        let style = TableStyle {
            header_fill: "#4f46e5".into(),
            header_text: "#ffffff".into(),
            band_fill: "#e0e7ff".into(),
            borders: false,
        };
        let depth = e.model.undo_depth();
        e.format_as_table(0, Range { col: 0, row: 0, cols: 1, rows: 4 }, &style).unwrap();
        let at = |e: &Engine, row| e.view_of_cell(0, 0, row).unwrap().unwrap().style;
        let header = at(&e, 0).unwrap();
        assert!(header.bold);
        assert_eq!(header.fill.as_deref(), Some("#4f46e5"));
        assert_eq!(header.color.as_deref(), Some("#ffffff"));
        // Linhas de dados: a primeira e a terceira com fundo, a do meio sem.
        assert_eq!(at(&e, 1).unwrap().fill.as_deref(), Some("#e0e7ff"));
        assert_eq!(at(&e, 2), None);
        assert_eq!(at(&e, 3).unwrap().fill.as_deref(), Some("#e0e7ff"));
        assert!(e.format_as_table(0, Range { col: 0, row: 0, cols: 1, rows: 1 }, &style).is_err());
        e.undo().unwrap();
        assert_eq!(e.model.undo_depth(), depth);
        assert_eq!(at(&e, 0), None);
    }
}
