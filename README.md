# Abacus

Suíte de escritório de código aberto, começando pela planilha. O aplicativo
desktop usa [Tauri](https://tauri.app) e o motor de cálculo é o
[IronCalc](https://www.ironcalc.com), ambos em Rust.

O Abacus usa um [fork do IronCalc](https://github.com/tamadeu/IronCalc/tree/abacus)
que acrescenta o português do Brasil: nomes de função (`SOMA`, `SE`,
`PROCV`), erros (`#NOME?`), números e datas no formato brasileiro e `R$`
como moeda.

![Abacus com um orçamento aberto de um arquivo .xlsx: título mesclado, tabela com bordas, texto quebrado em linhas e valores em reais](docs/screenshot.png)

## Estado atual

Projeto no início. O que já funciona:

- Abrir e salvar arquivos `.xlsx` (Ctrl+O, Ctrl+S, Ctrl+Shift+S), com aviso
  antes de descartar alterações não salvas, inclusive ao fechar a janela.
- Importar e exportar CSV: ao abrir, o separador (`;`, tabulação ou `,`) e a
  codificação (UTF-8 ou Windows-1252) são detectados; ao salvar como `.csv`,
  sai só a planilha ativa, com os valores como aparecem, separados por `;`.
- Gráficos (aba Inserir): colunas, barras, linhas, área, pizza, rosca e
  dispersão. Vêm da seleção ou da tabela em volta da célula ativa e
  acompanham os valores. Arraste para mover, use a alça do canto para
  redimensionar, Delete para apagar; dois cliques (ou botão direito) abrem as
  opções: título, tipo, intervalo, empilhado ou 100%, legenda (posição),
  rótulos de dados, linhas de grade e suaves, títulos dos eixos, mínimo e
  máximo do eixo e, por série, cor, "mostrar como linha" (combinado), eixo
  secundário e linha de tendência (linear, polinomial, exponencial,
  logarítmica ou média móvel, com equação e R²). Vão para o `.xlsx` como
  gráficos nativos do Excel, com tudo isso, e voltam ao abrir o arquivo.
- Formatação condicional (aba Dados): regras de valor (maior, menor, igual,
  entre…), de texto (contém, começa com…), duplicados, únicos, vazias, acima ou
  abaixo da média, maiores e menores, escalas de duas ou três cores e barras
  de dados. Dá para criar, editar e excluir; a regra entra no desfazer e é
  gravada no `.xlsx` como a do Excel.
- Validação de dados (aba Dados): lista suspensa (itens escritos ou um
  intervalo), número inteiro, decimal e tamanho do texto, com condição
  (entre, maior que…) e aviso próprio. Ao digitar, o valor recusado abre um
  aviso e a célula continua em edição; a célula com lista mostra uma seta. As
  regras vão para o `.xlsx` e voltam ao abrir. Cada regra pode ter uma mensagem de entrada (balão ao selecionar a célula) e um alerta de erro com título e estilo: Parar (recusa), Aviso ou Informação (perguntam se a pessoa quer continuar).
- Tabelas dinâmicas (aba Inserir): numa planilha nova, a partir da seleção ou
  do bloco de dados em volta da célula ativa. Painel de campos à direita, com
  áreas de Filtros, Colunas, Linhas e Valores (arraste os campos ou clique
  neles). Vários campos aninhados em linhas e colunas, com subtotais e totais
  gerais; vários valores (soma, contagem, média, mínimo, máximo, produto,
  desvio padrão, variância, valores distintos); "mostrar valor como" (% do
  total geral, da linha ou da coluna); campos calculados (`[Preço] *
  [Quantidade]`); agrupamento de datas (ano, trimestre, mês, ano e mês) e de
  números em faixas; ordem por nome ou por valor, "só os primeiros N"; filtros
  por item; formato e título de cada valor. A tabela se refaz sozinha quando
  os dados de origem mudam (ou em "Atualizar tabelas", na aba Dados).
  Acompanha linhas e colunas inseridas ou excluídas na origem e na planilha.
  Clique duplo num valor abre os registros de origem dele numa planilha nova
  ("Detalhes N"). Os grupos de linhas e colunas têm um sinal de mais ou menos
  para recolher e expandir, e a aba Dados tem "Expandir grupos" e "Recolher
  grupos". Segmentação de dados: "Criar segmentação" no menu de um campo abre
  um painel flutuante e arrastável com um botão por item (clique mostra só
  esse item, Ctrl ou Shift soma ou tira itens, e o ⨯ limpa), que filtra a
  tabela por qualquer campo da origem.
- Alça de preenchimento continua listas de meses e dias da semana (inteiros ou
  abreviados) em ciclo, mantendo a caixa digitada.
- Ir para especial (Ctrl+G, aba Página Inicial): marca fórmulas, constantes,
  números, texto, erros ou células vazias na seleção (ou na planilha toda) e
  F3 / Shift+F3 percorre as marcadas.
- Hiperlinks (Ctrl+K, aba Inserir): página, e-mail, arquivo ou local do próprio
  documento, com texto e dica. Ctrl+clique abre; gravam e leem do `.xlsx`.
- Notas nas células (Shift+F2, aba Revisão): triângulo vermelho, texto ao passar
  o mouse; acompanham linhas e colunas inseridas ou excluídas, entram no
  desfazer e são gravadas e lidas no `.xlsx`.
- Minigráficos (aba Inserir): linha, coluna ou ganhos e perdas dentro da
  célula, um por linha ou coluna dos dados. Acompanham linhas e colunas, entram
  no desfazer e são gravados e lidos no `.xlsx` (x14).
- Imagens e formas (aba Inserir): PNG, JPEG, GIF, BMP e WebP; retângulo,
  elipse, linha e seta (clique duplo muda cores e texto). Arrastar move, o
  canto redimensiona, Delete apaga. Acompanham linhas e colunas, entram no
  desfazer e são gravados e lidos no `.xlsx`, junto dos gráficos.
- Atingir meta (aba Dados): acha o valor de uma célula que leva uma fórmula
  a um resultado (secante, com busca por intervalo se precisar); sem solução,
  nada muda.
- Tabela de dados (aba Dados): refaz uma fórmula para vários valores de uma ou
  duas células de entrada; os resultados entram como valores, num só passo do
  desfazer.
- Auditoria de fórmulas (aba Fórmulas): Rastrear precedentes e dependentes
  desenham setas sobre a grade (um nível por clique, e tracejado em intervalos);
  Remover setas limpa.
- Cenários (aba Dados): guarda os valores de células variáveis com um nome e
  os reaplica depois num só passo do desfazer; gravados no `.xlsx`.
- Mostrar fórmulas (aba Fórmulas, Ctrl+`): exibe as fórmulas na grade.
- Abas de planilha (botão direito): cor da aba, ocultar e reexibir planilhas;
  tudo vai e volta no `.xlsx` e entra no desfazer.
- Estrutura de tópicos (aba Dados): Agrupar e Desagrupar linhas ou colunas,
  com níveis; o marcador ± no cabeçalho recolhe e expande, e há Recolher tudo e
  Expandir tudo. Seguem inserções e exclusões, entram no desfazer e vão e
  voltam no `.xlsx` (`outlineLevel`).
- Colar especial (Ctrl+Alt+V): tudo, só valores, valores e formatos ou só
  formatos; operação (somar, subtrair, multiplicar, dividir) sobre o destino;
  ignorar vazias e transpor.
- Texto para colunas (aba Dados): divide por delimitador (tabulação, ponto e
  vírgula, vírgula, espaço ou outro, com aspas) ou por largura fixa.
- Remover duplicatas (aba Dados): escolhe as colunas que definem a repetição,
  com ou sem cabeçalho; desfazer restaura tudo de uma vez.
- Barra de status com média, contagem e soma da seleção.
- A coluna alarga sozinha quando o número digitado não cabe.
- Atalhos de navegação: Ctrl+setas, Ctrl+Home, Ctrl+End, Home, PageUp e
  PageDown (com Shift estendem a seleção).
- Várias planilhas por arquivo: criar, renomear (dois cliques na aba) e
  excluir, com fórmulas entre planilhas. Ao escrever uma fórmula, clicar em
  outra aba e numa célula insere a referência (`Planilha2!C3`).
- Grade desenhada em canvas, com rolagem e seleção de uma célula ou de um
  intervalo, por mouse ou teclado (Shift+setas). Clicar num cabeçalho
  seleciona a coluna ou a linha inteira, e arrastar além da borda rola a
  planilha.
- Formatação pela barra de ferramentas: negrito, itálico, sublinhado,
  tachado, fonte e tamanho da fonte (escolhidos numa lista ou digitados), cor do texto, cor de fundo, alinhamento
  horizontal e vertical e formato numérico
  (geral, duas casas, moeda, porcentagem, mais e menos casas decimais), com Ctrl+B, Ctrl+I e Ctrl+U.
  "Formatar como tabela" aplica um de seis estilos (cabeçalho em destaque e linhas alternadas) à seleção ou à tabela em volta da célula ativa; é só formatação, não cria uma tabela do Excel.
- A aba **Layout da Página** define margens (normal, estreita, larga), orientação, tamanho do papel (A4, Carta, Ofício, A3), área de impressão (tracejada na grade), ajuste à largura e linhas de grade; "Exportar PDF" grava a planilha paginada como sairia na impressora. A configuração vai e volta no .xlsx (`pageSetup`, `pageMargins`, `printOptions` e o nome `_xlnm.Print_Area`).
- **Nomes definidos**: a caixa de nome é editável — digite `B2:D9` ou um nome para ir até lá, ou um nome novo para dar a ele a seleção. Na aba Fórmulas, "Gerenciador de nomes" lista, abre e exclui os nomes; eles valem em fórmulas (`=SOMA(Receita)`) e são gravados no .xlsx.
- **Proteção de planilha** (aba Revisão): "Proteger planilha" bloqueia a edição (digitar, colar, apagar, formatar, inserir/excluir linhas e colunas, classificar, tamanhos…) em todas as células, menos as que foram desbloqueadas com "Desbloquear seleção". A proteção e as células desbloqueadas vão no `.xlsx` (o Excel reconhece a proteção; o desbloqueio por célula só o Abacus entende). Não há senha: a do Excel é só um embaralhamento fácil de desfazer, e um arquivo que traga senha abre protegido e se desprotege sem ela.
  O pincel de formatação copia o estilo da célula ativa para a próxima seleção, num passo só do desfazer.
- Larguras de coluna e alturas de linha: vêm do arquivo, mudam arrastando a
  borda do cabeçalho, e dois cliques na borda ajustam a coluna ao conteúdo.
- Células mescladas, bordas e quebra de texto: aparecem como no arquivo e
  podem ser aplicadas pela barra de ferramentas. A linha cresce sozinha
  quando o texto quebrado não cabe.
- Inserir e excluir linhas e colunas pelo menu do botão direito, que também
  tem recortar, copiar e colar.
- Edição direto na célula (digitando, com F2 ou com dois cliques) e pela
  barra de fórmulas; Enter, Tab e as setas gravam, Esc cancela e Delete apaga
  a seleção.
- Ao escrever uma fórmula, os intervalos citados ficam coloridos na grade,
  clicar ou arrastar nas células insere a referência, e uma lista sugere as
  funções que começam com o que foi digitado (Tab aceita).
- Alça de preenchimento no canto da seleção: arrastar continua sequências
  (1, 2, 3…) e copia fórmulas ajustando as referências.
- Copiar, recortar e colar (Ctrl+C, Ctrl+X, Ctrl+V). Dentro do Abacus a
  colagem leva fórmulas, com as referências ajustadas, e estilos; a área de
  transferência do sistema recebe e aceita texto separado por tabulações,
  para trocar dados com outros programas.
- Desfazer e refazer (Ctrl+Z, Ctrl+Y).
- Faixa de opções em abas, como no Excel: Página Inicial (área de
  transferência, fonte, alinhamento e número), Inserir (linhas e colunas),
  Dados (classificar, filtrar, localizar e substituir) e Exibir (congelar
  painéis, ocultar e reexibir). O menu do botão direito ficou só com o que
  se usa direto na célula.
- Localizar e substituir (Ctrl+F e Ctrl+H): sem diferenciar maiúsculas, nas
  células com o texto digitado ou mostrado, com as encontradas destacadas, e
  "Substituir tudo" desfeito num passo só. Fórmulas só são alteradas no que
  foi digitado, nunca no resultado.
- Congelar painéis, ocultar e reexibir linhas e colunas (menu de contexto):
  a parte congelada fica fixa na rolagem e tudo isso é gravado no `.xlsx`.
- Classificar de A a Z ou de Z a A pela coluna da célula ativa (a seleção, ou
  a tabela em volta, mantendo o cabeçalho; as fórmulas acompanham a linha) e
  filtrar uma coluna por valores. Filtros de colunas diferentes se somam.
- As fórmulas e funções do IronCalc, com os nomes do Excel em português,
  incluindo `LET`, `LAMBDA` e matrizes dinâmicas. Arquivos `.xlsx` continuam
  compatíveis: no arquivo as funções ficam gravadas em inglês, como no Excel.
  São 501 funções, incluindo `AGREGAR` (as 19 funções e as 8 opções de
  ignorar linhas ocultas, erros e subtotais). Não existem `BAHTTEXT`,
  `GETPIVOTDATA`, `GROUPBY`, `PIVOTBY`, `IMAGE`, `WEBSERVICE`, `RTD` nem as
  funções de cubo; `DBCS`, `JIS` e `PHONETIC` devolvem o próprio texto.
- Números, datas e moeda no formato brasileiro (`18.500,00`, `14/11/2026`,
  `R$ 10,50`).

Limitações conhecidas:

- Os nomes em português de algumas funções muito recentes do Excel
  (`MAPA`, `REGEX.TESTAR`, `PORCENTAGEMDE`, `APARARINTERVALO`) vieram da
  documentação da Microsoft e não foram conferidos num Excel em português.
- Zoom de 50% a 300% (Ctrl + roda, Ctrl +/−/0 ou o controle no rodapé); não é guardado no arquivo.
- CSV não guarda formatação nem várias planilhas.
- As referências coloridas aparecem na grade, mas não no texto da fórmula.
- A ajuda das funções (descrição na lista e assinatura com o argumento atual em
  destaque) existe para as 497 funções, inclusive engenharia, banco de dados e títulos.
- Copiar leva também uma tabela HTML (negrito, cores, alinhamento, bordas), então Word, e-mail e navegadores colam com a formatação; acima de 40 mil células vai só o texto. Colar tabelas de outros programas (Excel, Word, Google Planilhas, navegadores) traz negrito, itálico, sublinhado, tachado, cores e alinhamento; fora de tabelas, e acima de 20 mil células, entra só o texto.
- Formatação condicional: regras por fórmula, por período e conjuntos de ícones
  continuam no arquivo, mas o Abacus não as desenha nem edita (só exclui as
  que ele não edita); "10 maiores" é só por posição, não por porcentagem.
- Validação de dados: só vale ao digitar (colar e preencher não conferem),
  não acompanha linhas e colunas inseridas; regras de
  data, hora e fórmula somem ao salvar. Itens de lista não podem ter vírgula.
- Tabelas dinâmicas: no `.xlsx` vão como tabela dinâmica nativa (cache, registros
  e definição; o Excel e o LibreOffice a refazem ao abrir), mais os valores já
  calculados e a definição do Abacus. Ficam só como valores (e voltam inteiras
  no Abacus) as que usam agrupamento, valores distintos, "só os primeiros N"
  ou ordem por valor, ou cuja origem tenha título de coluna em branco. O
  LibreOffice ignora campos calculados. Não testado no Excel de verdade. Cada
  criação ou alteração é um passo só no desfazer, e desfazer ou refazer
  devolve também a definição da tabela. Não
  podem ficar sobre os dados de origem nem sobre outra tabela. Segmentações com
  itens escondidos e grupos recolhidos só existem no Abacus: a tabela vai ao
  `.xlsx` apenas como valores (e volta inteira no Abacus). O detalhe de uma
  célula tem no máximo 50 mil registros e escreve as datas como números.
- Gráficos: acompanham linhas e colunas inseridas ou excluídas (um gráfico
  cujos dados foram todos excluídos some); criar, alterar e apagar um gráfico entram no
  desfazer. Com a célula ativa numa tabela dinâmica, inserir um gráfico cria um
  gráfico ligado a ela (sem os totais), que se atualiza com a tabela; mudar os
  dados à mão o solta, e o vínculo não é guardado no `.xlsx`. O painel do gráfico tem "Exportar imagem" (PNG em dobro de resolução, ou PDF de uma página). Os tipos que o Abacus não conhece (bolhas, radar, 3D…) somem ao
  salvar. O eixo secundário e o combinado valem para colunas, linhas e área;
  na pizza só a primeira série aparece, e a rosca mostra um anel por série.
  Passe o caminho de um `.xlsx` ou `.csv` na linha de comando para abri-lo
  já na partida.
- As bordas aplicadas pela barra são sempre finas e pretas; as do arquivo
  aparecem com cor e espessura, mas a dupla é desenhada como grossa.
- Bordas e mesclagem não funcionam numa linha ou coluna inteira.
- O filtro é feito ocultando linhas, como "Ocultar linhas": não há setas no
  cabeçalho nem filtro por condição (maior que, contém…), e o arquivo não
  guarda a configuração de filtro, só as linhas ocultas.
- Classificar não aceita várias colunas de critério nem linhas ocultas no
  intervalo.
- Arquivos gerados pela biblioteca openpyxl mostram `0` em células vazias que
  só têm estilo. É um defeito do importador do IronCalc com células gravadas
  como `t="n"` sem valor; arquivos no formato que o Excel grava não têm o
  problema.

## Estrutura

| Pasta | Conteúdo |
| --- | --- |
| `apps/desktop/src` | Interface em TypeScript (Vite). |
| `apps/desktop/src-tauri` | Casca Tauri. `engine.rs` é a ponte com o IronCalc. |

A interface fala com o motor apenas pela interface `Engine`
(`apps/desktop/src/engine.ts`). Hoje ela chama comandos do Tauri; a versão web
vai implementar a mesma interface com o IronCalc compilado para WebAssembly.

## Como rodar

Pré-requisitos: [Rust](https://rustup.rs), Node.js 20 ou mais novo e as
[dependências de sistema do Tauri](https://tauri.app/start/prerequisites/).

```sh
cd apps/desktop
npm install
npm run tauri dev
```

`npm run dev` abre só a interface no navegador, sem o motor de cálculo, o que
serve para trabalhar no visual.

Testes, a partir da raiz:

```sh
cargo test
```

## Integração contínua e instaladores

- `.github/workflows/ci.yml`: a cada push e pull request roda formatação,
  clippy, testes e o build do front-end (Linux), e compila o app em Linux,
  Windows e macOS.
- `.github/workflows/release.yml`: ao criar uma tag `v*` (por exemplo
  `git tag v0.1.0 && git push --tags`), gera os instaladores (`.msi`/`.exe`,
  `.dmg`, `.deb`/`.rpm`/`.AppImage`) e os anexa a um rascunho de release no
  GitHub. Ainda não são assinados, então o Windows e o macOS mostram aviso.

## Próximos passos

1. Propor o português do Brasil ao IronCalc original.
2. Versão web com o motor em WebAssembly.
3. Assinar os instaladores (Windows e macOS) e publicar em lojas.

## Licença

[MIT](LICENSE). O IronCalc e o Tauri, de que o Abacus depende, são
distribuídos sob MIT ou Apache-2.0.
