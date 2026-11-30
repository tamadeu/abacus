import { EXTRA_HELP } from "./function-help-extra";

/**
 * Ajuda das funções: os argumentos (opcionais entre colchetes; `…`
 * marca que pode se repetir) e uma frase sobre o que a função faz.
 */
export interface FunctionHelp {
  args: string[];
  doc: string;
}

const h = (doc: string, ...args: string[]): FunctionHelp => ({ doc, args });

const BASE_HELP: Record<string, FunctionHelp> = {
  // Matemática
  SOMA: h("Soma os números dos argumentos.", "núm1", "[núm2]", "…"),
  SOMASE: h("Soma as células que atendem a um critério.", "intervalo", "critério", "[intervalo_soma]"),
  SOMASES: h("Soma as células que atendem a vários critérios.", "intervalo_soma", "intervalo_critérios1", "critérios1", "…"),
  SOMARPRODUTO: h("Multiplica as matrizes e soma os produtos.", "matriz1", "[matriz2]", "…"),
  MULT: h("Multiplica os números dos argumentos.", "núm1", "[núm2]", "…"),
  ABS: h("Valor absoluto (sem o sinal) de um número.", "núm"),
  ARRED: h("Arredonda um número para o número de casas indicado.", "núm", "núm_dígitos"),
  "ARREDONDAR.PARA.CIMA": h("Arredonda um número para cima, afastando-o de zero.", "núm", "núm_dígitos"),
  "ARREDONDAR.PARA.BAIXO": h("Arredonda um número para baixo, em direção a zero.", "núm", "núm_dígitos"),
  INT: h("Arredonda um número para baixo, até o inteiro mais próximo.", "núm"),
  TRUNCAR: h("Corta um número, deixando só as casas indicadas.", "núm", "[núm_dígitos]"),
  MOD: h("Resto da divisão de um número por outro.", "núm", "divisor"),
  POTÊNCIA: h("Eleva um número a uma potência.", "núm", "potência"),
  RAIZ: h("Raiz quadrada de um número.", "núm"),
  PI: h("O valor de pi, 3,14159…"),
  ALEATÓRIO: h("Número aleatório entre 0 e 1."),
  ALEATÓRIOENTRE: h("Inteiro aleatório entre dois valores.", "inferior", "superior"),
  MÁXIMO: h("O maior valor dos argumentos.", "núm1", "[núm2]", "…"),
  MÍNIMO: h("O menor valor dos argumentos.", "núm1", "[núm2]", "…"),
  MÁXIMOSES: h("O maior valor entre as células que atendem aos critérios.", "intervalo_máx", "intervalo_critérios1", "critérios1", "…"),
  MÍNIMOSES: h("O menor valor entre as células que atendem aos critérios.", "intervalo_mín", "intervalo_critérios1", "critérios1", "…"),
  // Estatística
  MÉDIA: h("Média aritmética dos argumentos.", "núm1", "[núm2]", "…"),
  MÉDIASE: h("Média das células que atendem a um critério.", "intervalo", "critério", "[intervalo_média]"),
  MÉDIASES: h("Média das células que atendem a vários critérios.", "intervalo_média", "intervalo_critérios1", "critérios1", "…"),
  MED: h("A mediana (valor do meio) dos números.", "núm1", "[núm2]", "…"),
  MODO: h("O valor que mais se repete.", "núm1", "[núm2]", "…"),
  "CONT.NÚM": h("Conta quantas células têm números.", "valor1", "[valor2]", "…"),
  "CONT.VALORES": h("Conta quantas células não estão vazias.", "valor1", "[valor2]", "…"),
  "CONT.SE": h("Conta as células que atendem a um critério.", "intervalo", "critério"),
  "CONT.SES": h("Conta as células que atendem a vários critérios.", "intervalo_critérios1", "critérios1", "…"),
  "CONTAR.VAZIO": h("Conta as células vazias do intervalo.", "intervalo"),
  MAIOR: h("O k-ésimo maior valor de um conjunto.", "matriz", "k"),
  MENOR: h("O k-ésimo menor valor de um conjunto.", "matriz", "k"),
  "ORDEM.EQ": h("Posição de um número numa lista ordenada.", "núm", "ref", "[ordem]"),
  // Lógica
  SE: h("Devolve um valor se a condição for verdadeira e outro se for falsa.", "teste_lógico", "valor_se_verdadeiro", "[valor_se_falso]"),
  SES: h("Testa várias condições e devolve o valor da primeira verdadeira.", "teste1", "valor_se_verdadeiro1", "…"),
  SEERRO: h("Devolve um valor alternativo se a fórmula der erro.", "valor", "valor_se_erro"),
  E: h("Verdadeiro se todos os argumentos forem verdadeiros.", "lógico1", "[lógico2]", "…"),
  OU: h("Verdadeiro se algum argumento for verdadeiro.", "lógico1", "[lógico2]", "…"),
  NÃO: h("Inverte verdadeiro e falso.", "lógico"),
  ESCOLHER: h("Escolhe um valor da lista pelo número do índice.", "núm_índice", "valor1", "[valor2]", "…"),
  PARÂMETRO: h("Compara um valor com uma lista e devolve o resultado do primeiro igual.", "expressão", "valor1", "resultado1", "…"),
  ÉERRO: h("Verdadeiro se o valor for um erro.", "valor"),
  "ÉNÚM": h("Verdadeiro se o valor for um número.", "valor"),
  "ÉTEXTO": h("Verdadeiro se o valor for texto.", "valor"),
  "ÉCÉL.VAZIA": h("Verdadeiro se a célula estiver vazia.", "valor"),
  // Procura
  PROCV: h("Procura um valor na primeira coluna e devolve outra coluna da mesma linha.", "valor_procurado", "matriz_tabela", "núm_índice_coluna", "[procurar_intervalo]"),
  PROCH: h("Procura um valor na primeira linha e devolve outra linha da mesma coluna.", "valor_procurado", "matriz_tabela", "núm_índice_linha", "[procurar_intervalo]"),
  PROCX: h("Procura num intervalo e devolve o item correspondente de outro.", "valor_procurado", "matriz_procurada", "matriz_retorno", "[se_não_encontrado]", "[modo_correspondência]", "[modo_pesquisa]"),
  CORRESP: h("Posição de um valor num intervalo.", "valor_procurado", "matriz_procurada", "[tipo_correspondência]"),
  ÍNDICE: h("Valor da célula na linha e coluna indicadas.", "matriz", "núm_linha", "[núm_coluna]"),
  DESLOC: h("Referência deslocada a partir de uma célula.", "ref", "linhas", "colunas", "[altura]", "[largura]"),
  INDIRETO: h("Referência dada por um texto.", "texto_ref"),
  LIN: h("Número da linha de uma referência.", "[ref]"),
  COL: h("Número da coluna de uma referência.", "[ref]"),
  LINS: h("Quantidade de linhas de uma referência.", "matriz"),
  COLS: h("Quantidade de colunas de uma referência.", "matriz"),
  FILTRO: h("Filtra um intervalo pelas linhas que atendem à condição.", "matriz", "incluir", "[se_vazio]"),
  CLASSIFICAR: h("Ordena as linhas de um intervalo.", "matriz", "[índice_classificação]", "[ordem]", "[por_col]"),
  ÚNICO: h("Valores únicos de um intervalo.", "matriz", "[por_col]", "[exatamente_uma_vez]"),
  SEQUÊNCIA: h("Gera uma sequência de números.", "linhas", "[colunas]", "[início]", "[passo]"),
  // Texto
  CONCATENAR: h("Junta vários textos em um.", "texto1", "[texto2]", "…"),
  CONCAT: h("Junta os textos de vários intervalos.", "texto1", "[texto2]", "…"),
  UNIRTEXTO: h("Junta textos com um separador.", "delimitador", "ignorar_vazio", "texto1", "[texto2]", "…"),
  ESQUERDA: h("Os primeiros caracteres de um texto.", "texto", "[núm_caract]"),
  DIREITA: h("Os últimos caracteres de um texto.", "texto", "[núm_caract]"),
  "EXT.TEXTO": h("Caracteres do meio de um texto.", "texto", "núm_inicial", "núm_caract"),
  "NÚM.CARACT": h("Número de caracteres de um texto.", "texto"),
  MAIÚSCULA: h("Converte o texto para maiúsculas.", "texto"),
  MINÚSCULA: h("Converte o texto para minúsculas.", "texto"),
  "PRI.MAIÚSCULA": h("Põe a primeira letra de cada palavra em maiúscula.", "texto"),
  ARRUMAR: h("Tira os espaços extras de um texto.", "texto"),
  TEXTO: h("Converte um valor em texto com o formato indicado.", "valor", "formato_texto"),
  VALOR: h("Converte um texto em número.", "texto"),
  SUBSTITUIR: h("Troca um trecho do texto por outro.", "texto", "texto_antigo", "novo_texto", "[núm_ocorrência]"),
  PROCURAR: h("Posição de um texto dentro de outro (diferencia maiúsculas).", "texto_procurado", "no_texto", "[núm_inicial]"),
  LOCALIZAR: h("Posição de um texto dentro de outro (não diferencia maiúsculas).", "texto_procurado", "no_texto", "[núm_inicial]"),
  REPT: h("Repete um texto o número de vezes indicado.", "texto", "núm_vezes"),
  // Data e hora
  HOJE: h("A data de hoje."),
  AGORA: h("A data e a hora de agora."),
  DATA: h("Monta uma data a partir de ano, mês e dia.", "ano", "mês", "dia"),
  ANO: h("O ano de uma data.", "núm_série"),
  MÊS: h("O mês de uma data.", "núm_série"),
  DIA: h("O dia do mês de uma data.", "núm_série"),
  "DIA.DA.SEMANA": h("O dia da semana de uma data (1 a 7).", "núm_série", "[retornar_tipo]"),
  DATAM: h("A data que fica alguns meses antes ou depois.", "data_inicial", "meses"),
  FIMMÊS: h("O último dia do mês, alguns meses antes ou depois.", "data_inicial", "meses"),
  DATADIF: h("Diferença entre duas datas em dias, meses ou anos.", "data_inicial", "data_final", "unidade"),
  DIATRABALHO: h("A data após alguns dias úteis.", "data_inicial", "dias", "[feriados]"),
  "DIATRABALHOTOTAL": h("Dias úteis entre duas datas.", "data_inicial", "data_final", "[feriados]"),
  // Financeiras
  PGTO: h("Valor da parcela de um empréstimo.", "taxa", "nper", "vp", "[vf]", "[tipo]"),
  VP: h("Valor presente de um investimento.", "taxa", "nper", "pgto", "[vf]", "[tipo]"),
  VF: h("Valor futuro de um investimento.", "taxa", "nper", "pgto", "[vp]", "[tipo]"),
  NPER: h("Número de períodos de um investimento.", "taxa", "pgto", "vp", "[vf]", "[tipo]"),
  TAXA: h("Taxa de juros por período.", "nper", "pgto", "vp", "[vf]", "[tipo]"),
  VPL: h("Valor presente líquido de uma série de fluxos.", "taxa", "valor1", "[valor2]", "…"),
  TIR: h("Taxa interna de retorno de uma série de fluxos.", "valores", "[estimativa]"),
  // Mais matemática e trigonometria
  ACOS: h("Arco cosseno de um número, em radianos.", "núm"),
  ASEN: h("Arco seno de um número, em radianos.", "núm"),
  ATAN: h("Arco tangente de um número, em radianos.", "núm"),
  ATAN2: h("Arco tangente a partir das coordenadas x e y.", "núm_x", "núm_y"),
  COS: h("Cosseno de um ângulo em radianos.", "núm"),
  SEN: h("Seno de um ângulo em radianos.", "núm"),
  TAN: h("Tangente de um ângulo em radianos.", "núm"),
  COSH: h("Cosseno hiperbólico de um número.", "núm"),
  SENH: h("Seno hiperbólico de um número.", "núm"),
  TANH: h("Tangente hiperbólica de um número.", "núm"),
  GRAUS: h("Converte radianos em graus.", "ângulo"),
  RADIANOS: h("Converte graus em radianos.", "ângulo"),
  EXP: h("O número e elevado a uma potência.", "núm"),
  LN: h("Logaritmo natural de um número.", "núm"),
  LOG: h("Logaritmo de um número numa base.", "núm", "[base]"),
  LOG10: h("Logaritmo de um número na base 10.", "núm"),
  FATORIAL: h("Fatorial de um número.", "núm"),
  FATDUPLO: h("Fatorial duplo de um número.", "núm"),
  COMBIN: h("Número de combinações de itens.", "núm", "núm_escolhido"),
  PERMUT: h("Número de permutações de itens.", "núm", "núm_escolhido"),
  MDC: h("Máximo divisor comum.", "núm1", "[núm2]", "…"),
  MMC: h("Mínimo múltiplo comum.", "núm1", "[núm2]", "…"),
  PAR: h("Arredonda para cima até o inteiro par mais próximo.", "núm"),
  ÍMPAR: h("Arredonda para cima até o inteiro ímpar mais próximo.", "núm"),
  ÉPAR: h("Verdadeiro se o número for par.", "núm"),
  ÉIMPAR: h("Verdadeiro se o número for ímpar.", "núm"),
  SINAL: h("O sinal de um número: 1, 0 ou -1.", "núm"),
  QUOCIENTE: h("A parte inteira de uma divisão.", "numerador", "denominador"),
  MARRED: h("Arredonda para o múltiplo mais próximo.", "núm", "múltiplo"),
  TETO: h("Arredonda para cima, para o múltiplo mais próximo.", "núm", "significância"),
  ARREDMULTB: h("Arredonda para baixo, para o múltiplo mais próximo.", "núm", "significância"),
  SOMAQUAD: h("Soma dos quadrados dos argumentos.", "núm1", "[núm2]", "…"),
  SOMASEQÜÊNCIA: h("Soma de uma série de potências.", "x", "n", "m", "coeficientes"),
  SUBTOTAL: h("Subtotal de uma lista (soma, média, contagem…).", "núm_função", "ref1", "[ref2]", "…"),
  AGREGAR: h("Agrega com 19 funções, podendo ignorar linhas ocultas, erros e subtotais.", "núm_função", "opções", "ref1", "[ref2]", "…"),
  ROMANO: h("Converte um número arábico em romano.", "núm", "[forma]"),
  ARÁBICO: h("Converte um número romano em arábico.", "texto"),
  "MATRIZ.MULT": h("Produto de duas matrizes.", "matriz1", "matriz2"),
  "MATRIZ.DETERM": h("Determinante de uma matriz.", "matriz"),
  "MATRIZ.INVERSO": h("Matriz inversa.", "matriz"),
  TRANSPOR: h("Troca linhas por colunas.", "matriz"),
  MUNIT: h("Matriz identidade de uma dimensão.", "dimensão"),
  // Mais estatística
  DESVPAD: h("Desvio padrão de uma amostra.", "núm1", "[núm2]", "…"),
  "DESVPAD.P": h("Desvio padrão de uma população inteira.", "núm1", "[núm2]", "…"),
  "DESVPAD.A": h("Desvio padrão de uma amostra.", "núm1", "[núm2]", "…"),
  VAR: h("Variância de uma amostra.", "núm1", "[núm2]", "…"),
  "VAR.P": h("Variância de uma população inteira.", "núm1", "[núm2]", "…"),
  "VAR.A": h("Variância de uma amostra.", "núm1", "[núm2]", "…"),
  CORREL: h("Coeficiente de correlação entre dois conjuntos.", "matriz1", "matriz2"),
  PEARSON: h("Coeficiente de correlação de Pearson.", "matriz1", "matriz2"),
  INCLINAÇÃO: h("Inclinação da reta de regressão linear.", "val_y", "val_x"),
  INTERCEPÇÃO: h("Onde a reta de regressão cruza o eixo y.", "val_y", "val_x"),
  "PREVISÃO.LINEAR": h("Prevê um valor por regressão linear.", "x", "val_y", "val_x"),
  TENDÊNCIA: h("Valores ao longo de uma tendência linear.", "val_y", "[val_x]", "[novos_x]", "[constante]"),
  PERCENTIL: h("O k-ésimo percentil de um conjunto.", "matriz", "k"),
  "PERCENTIL.INC": h("O k-ésimo percentil (0 a 1, inclusive).", "matriz", "k"),
  QUARTIL: h("O quartil de um conjunto.", "matriz", "quarto"),
  "QUARTIL.INC": h("O quartil de um conjunto (inclusive).", "matriz", "quarto"),
  ORDEM: h("Posição de um número numa lista.", "núm", "ref", "[ordem]"),
  "ORDEM.MÉD": h("Posição de um número, com a média nos empates.", "núm", "ref", "[ordem]"),
  "MÉDIA.GEOMÉTRICA": h("Média geométrica dos números.", "núm1", "[núm2]", "…"),
  "MÉDIA.HARMÔNICA": h("Média harmônica dos números.", "núm1", "[núm2]", "…"),
  "MÉDIA.INTERNA": h("Média sem uma porcentagem dos extremos.", "matriz", "porcentagem"),
  "DESV.MÉDIO": h("Média dos desvios absolutos em relação à média.", "núm1", "[núm2]", "…"),
  CURT: h("Curtose de um conjunto.", "núm1", "[núm2]", "…"),
  "DISTORÇÃO": h("Assimetria de uma distribuição.", "núm1", "[núm2]", "…"),
  FREQÜÊNCIA: h("Quantas vezes os valores caem em cada faixa.", "matriz_dados", "matriz_bin"),
  PADRONIZAR: h("Valor normalizado de uma distribuição.", "x", "média", "desv_padrão"),
  "DIST.NORM.N": h("Distribuição normal.", "x", "média", "desv_padrão", "cumulativo"),
  "INV.NORM": h("Inverso da distribuição normal.", "probabilidade", "média", "desv_padrão"),
  "DIST.NORMP.N": h("Distribuição normal padrão.", "z", "cumulativo"),
  "INV.NORMP": h("Inverso da distribuição normal padrão.", "probabilidade"),
  "DIST.POISSON": h("Distribuição de Poisson.", "x", "média", "cumulativo"),
  "DISTR.BINOM": h("Distribuição binomial.", "núm_s", "tentativas", "probabilidade_s", "cumulativo"),
  "INT.CONFIANÇA": h("Intervalo de confiança para a média.", "alfa", "desv_padrão", "tamanho"),
  PROB: h("Probabilidade de valores caírem entre dois limites.", "intervalo_x", "intervalo_prob", "limite_inferior", "[limite_superior]"),
  // Mais lógica e informação
  VERDADEIRO: h("O valor lógico verdadeiro."),
  FALSO: h("O valor lógico falso."),
  XOR: h("Verdadeiro se um número ímpar de argumentos for verdadeiro.", "lógico1", "[lógico2]", "…"),
  SENÃODISP: h("Devolve um valor alternativo se o resultado for #N/D.", "valor", "valor_se_nd"),
  "NÃO.DISP": h("O erro #N/D."),
  "É.NÃO.DISP": h("Verdadeiro se o valor for #N/D.", "valor"),
  "ÉERROS": h("Verdadeiro se o valor for um erro, exceto #N/D.", "valor"),
  "ÉLÓGICO": h("Verdadeiro se o valor for lógico.", "valor"),
  "É.NÃO.TEXTO": h("Verdadeiro se o valor não for texto.", "valor"),
  "ÉREF": h("Verdadeiro se o valor for uma referência.", "valor"),
  "ÉFÓRMULA": h("Verdadeiro se a célula tiver uma fórmula.", "ref"),
  N: h("Converte um valor em número.", "valor"),
  T: h("Devolve o texto, ou vazio se o valor não for texto.", "valor"),
  TIPO: h("O tipo do valor (1 número, 2 texto, 4 lógico…).", "valor"),
  PLAN: h("Número da planilha referenciada.", "[valor]"),
  PLANS: h("Quantidade de planilhas de uma referência.", "[ref]"),
  FÓRMULATEXTO: h("A fórmula de uma célula como texto.", "ref"),
  LET: h("Dá nomes a valores dentro de uma fórmula.", "nome1", "valor1", "…", "cálculo"),
  LAMBDA: h("Cria uma função própria.", "[parâmetro1]", "…", "cálculo"),
  MAPA: h("Aplica uma função a cada valor da matriz.", "matriz1", "lambda"),
  REDUCE: h("Reduz uma matriz a um valor acumulando.", "[inicial]", "matriz", "lambda"),
  SCAN: h("Acumula por uma matriz, devolvendo cada passo.", "[inicial]", "matriz", "lambda"),
  BYROW: h("Aplica uma função a cada linha.", "matriz", "lambda"),
  BYCOL: h("Aplica uma função a cada coluna.", "matriz", "lambda"),
  MAKEARRAY: h("Gera uma matriz aplicando uma função.", "linhas", "colunas", "lambda"),
  // Mais procura e referência
  ENDEREÇO: h("O endereço de uma célula, como texto.", "núm_linha", "núm_col", "[núm_abs]", "[a1]", "[texto_planilha]"),
  ÁREAS: h("Quantas áreas há numa referência.", "ref"),
  PROC: h("Procura um valor num intervalo de uma linha ou coluna.", "valor_procurado", "vetor_proc", "[vetor_result]"),
  CORRESPX: h("Posição de um valor num intervalo (como PROCX).", "valor_procurado", "matriz_procurada", "[modo_correspondência]", "[modo_pesquisa]"),
  HIPERLINK: h("Cria um link para um endereço.", "local_vínculo", "[nome_amigável]"),
  ESCOLHERCOLS: h("Escolhe colunas de uma matriz.", "matriz", "núm_col1", "[núm_col2]", "…"),
  ESCOLHERLINS: h("Escolhe linhas de uma matriz.", "matriz", "núm_lin1", "[núm_lin2]", "…"),
  EMPILHARV: h("Empilha matrizes na vertical.", "matriz1", "[matriz2]", "…"),
  EMPILHARH: h("Empilha matrizes na horizontal.", "matriz1", "[matriz2]", "…"),
  DESCARTAR: h("Descarta linhas ou colunas do começo ou do fim.", "matriz", "linhas", "[colunas]"),
  PEGAR: h("Pega linhas ou colunas do começo ou do fim.", "matriz", "linhas", "[colunas]"),
  EXPANDIR: h("Expande uma matriz até o tamanho indicado.", "matriz", "linhas", "[colunas]", "[preencher]"),
  PARACOL: h("Põe a matriz numa única coluna.", "matriz", "[ignorar]", "[varrer_por_col]"),
  PARALIN: h("Põe a matriz numa única linha.", "matriz", "[ignorar]", "[varrer_por_col]"),
  QUEBRARLINS: h("Quebra um vetor em linhas de tamanho fixo.", "vetor", "quebrar_contagem", "[preencher]"),
  QUEBRARCOLS: h("Quebra um vetor em colunas de tamanho fixo.", "vetor", "quebrar_contagem", "[preencher]"),
  MATRIZALEATÓRIA: h("Matriz de números aleatórios.", "[linhas]", "[colunas]", "[mín]", "[máx]", "[inteiro]"),
  // Mais texto
  EXATO: h("Verdadeiro se dois textos forem idênticos.", "texto1", "texto2"),
  MUDAR: h("Troca parte de um texto por outro, pela posição.", "texto_antigo", "núm_inicial", "núm_caract", "novo_texto"),
  CARACT: h("O caractere de um código.", "núm"),
  CÓDIGO: h("O código do primeiro caractere de um texto.", "texto"),
  UNICODE: h("O código Unicode do primeiro caractere.", "texto"),
  DBCS: h("Converte letras de meia largura em largura total (só altera o texto em idiomas do Leste Asiático).", "texto"),
  JIS: h("Converte letras de meia largura em largura total (só altera o texto em idiomas do Leste Asiático).", "texto"),
  PHONETIC: h("Devolve os caracteres fonéticos de um texto (aqui, o próprio texto).", "ref"),
  CARACTUNICODE: h("O caractere de um código Unicode.", "núm"),
  TEXTOANTES: h("O texto que vem antes de um delimitador.", "texto", "delimitador", "[instância]"),
  TEXTODEPOIS: h("O texto que vem depois de um delimitador.", "texto", "delimitador", "[instância]"),
  DIVIDIRTEXTO: h("Divide um texto em células por delimitadores.", "texto", "delimitador_col", "[delimitador_lin]"),
  VALORNUMÉRICO: h("Converte texto em número, com separadores dados.", "texto", "[sep_decimal]", "[sep_grupo]"),
  VALORPARATEXTO: h("Converte um valor em texto.", "valor", "[formato]"),
  "REGEX.TESTAR": h("Verdadeiro se o texto casar com a expressão regular.", "texto", "padrão", "[caso]"),
  "REGEX.EXTRAIR": h("Extrai do texto o que casa com a expressão regular.", "texto", "padrão", "[retorno]", "[caso]"),
  "REGEX.SUBSTITUIR": h("Troca o que casa com a expressão regular.", "texto", "padrão", "substituição", "[ocorrência]", "[caso]"),
  CODIFURL: h("Codifica um texto para usar numa URL.", "texto"),
  MOEDA: h("Converte um número em texto de moeda.", "núm", "[decimais]"),
  // Mais data e hora
  HORA: h("A hora de um horário (0 a 23).", "núm_série"),
  MINUTO: h("O minuto de um horário (0 a 59).", "núm_série"),
  SEGUNDO: h("O segundo de um horário (0 a 59).", "núm_série"),
  TEMPO: h("Monta um horário a partir de hora, minuto e segundo.", "hora", "minuto", "segundo"),
  "DATA.VALOR": h("Converte uma data em texto em número de série.", "texto_data"),
  "VALOR.TEMPO": h("Converte um horário em texto em número de série.", "texto_hora"),
  DIAS: h("Número de dias entre duas datas.", "data_final", "data_inicial"),
  DIAS360: h("Dias entre duas datas num ano de 360 dias.", "data_inicial", "data_final", "[método]"),
  NÚMSEMANA: h("O número da semana do ano de uma data.", "núm_série", "[tipo_retorno]"),
  NÚMSEMANAISO: h("O número da semana ISO do ano de uma data.", "núm_série"),
  FRAÇÃOANO: h("A fração do ano entre duas datas.", "data_inicial", "data_final", "[base]"),
  // Mais financeiras
  IPGTO: h("Juros pagos numa parcela de um empréstimo.", "taxa", "período", "nper", "vp", "[vf]", "[tipo]"),
  PPGTO: h("Principal pago numa parcela de um empréstimo.", "taxa", "período", "nper", "vp", "[vf]", "[tipo]"),
  MTIR: h("Taxa interna de retorno modificada.", "valores", "taxa_financ", "taxa_reinvest"),
  XVPL: h("Valor presente líquido de fluxos com datas.", "taxa", "valores", "datas"),
  XTIR: h("Taxa interna de retorno de fluxos com datas.", "valores", "datas", "[estimativa]"),
  NOMINAL: h("Taxa de juros nominal anual.", "taxa_efetiva", "nper"),
  EFETIVA: h("Taxa de juros efetiva anual.", "taxa_nominal", "nper"),
  SDA: h("Depreciação pelo método da soma dos anos.", "custo", "salvamento", "vida", "período"),
  DPD: h("Depreciação pelo método dos saldos decrescentes.", "custo", "salvamento", "vida", "período", "[fator]"),
  VFPLANO: h("Valor futuro com uma série de taxas de juros.", "principal", "plano"),
  // Completando as categorias da aba Fórmulas
  AMORLINC: h("Depreciação linear de cada período contábil (sistema contábil francês).", "custo", "data_aquisição", "primeiro_período", "valor_residual", "período", "taxa", "[base]"),
  CLASSIFICARPOR: h("Classifica um intervalo pelos valores de outros intervalos.", "matriz", "por_matriz1", "[ordem1]", "…"),
  CRESCIMENTO: h("Valores de uma curva de crescimento exponencial ajustada aos dados.", "y_conhecido", "[x_conhecido]", "[novo_x]", "[constante]"),
  CÉL: h("Informações sobre a formatação, a posição ou o conteúdo de uma célula.", "tipo_info", "[ref]"),
  DURAÇÃO: h("Duração anual de um título que paga juros periódicos.", "liquidação", "vencimento", "taxa", "lucro", "frequência", "[base]"),
  INFORMAÇÃO: h("Informações sobre o ambiente de trabalho atual.", "tipo_info"),
  "INV.NORM.N": h("Inverso da distribuição normal para uma média e um desvio padrão.", "probabilidade", "média", "desvio_padrão"),
  LUCRO: h("Taxa de rendimento anual de um título que paga juros periódicos.", "liquidação", "vencimento", "taxa", "preço", "resgate", "frequência", "[base]"),
  PGTOCAPACUM: h("Capital acumulado pago num empréstimo entre dois períodos.", "taxa", "nper", "vp", "início_período", "fim_período", "tipo"),
  PGTOJURACUM: h("Juros acumulados pagos num empréstimo entre dois períodos.", "taxa", "nper", "vp", "início_período", "fim_período", "tipo"),
  PREÇO: h("Preço por R$ 100 de valor nominal de um título que paga juros periódicos.", "liquidação", "vencimento", "taxa", "lucro", "resgate", "frequência", "[base]"),
  "TIPO.ERRO": h("Número que corresponde a um tipo de erro (por exemplo, 2 para #DIV/0!).", "valor_erro"),
};

/** Ajuda de todas as funções; a das mais usadas fica em `BASE_HELP`. */
export const FUNCTION_HELP: Record<string, FunctionHelp> = { ...EXTRA_HELP, ...BASE_HELP };

/**
 * A função cujos parênteses estão abertos na posição do cursor, e em qual
 * argumento ele está (a partir de zero). `null` fora de qualquer chamada.
 * Textos entre aspas não contam.
 */
export function callAt(text: string, caret: number): { name: string; arg: number } | null {
  if (!text.startsWith("=")) return null;
  const stack: { name: string; arg: number }[] = [];
  let quoted = false;
  for (let i = 1; i < caret; i++) {
    const c = text[i];
    if (c === '"') quoted = !quoted;
    if (quoted) continue;
    if (c === "(") {
      const before = /([\p{L}][\p{L}\p{N}._]*)$/u.exec(text.slice(0, i));
      stack.push({ name: before ? before[1] : "", arg: 0 });
    } else if (c === ")") stack.pop();
    else if (c === ";" || c === ",") {
      const top = stack[stack.length - 1];
      if (top) top.arg++;
    }
  }
  // Parênteses soltos (de agrupamento, sem função) não têm ajuda.
  for (let i = stack.length - 1; i >= 0; i--) if (stack[i].name) return stack[i];
  return null;
}

/** Qual argumento da assinatura destacar: os que se repetem (`…`) valem para os seguintes. */
export function argIndex(args: string[], arg: number): number {
  if (arg < args.length) return args[arg] === "…" ? Math.max(0, args.length - 2) : arg;
  return args[args.length - 1] === "…" ? Math.max(0, args.length - 2) : -1;
}
