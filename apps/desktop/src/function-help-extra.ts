import type { FunctionHelp } from "./function-help";

/**
 * Ajuda das funções menos comuns (engenharia, banco de dados, títulos,
 * distribuições…). Uma por linha: `NOME|o que faz|arg1,[arg2],…`.
 */
const TABLE = `
ACOSH|Cosseno hiperbólico inverso de um número.|núm
ACOT|Arco cotangente de um número, em radianos.|núm
ACOTH|Cotangente hiperbólica inversa de um número.|núm
ASENH|Seno hiperbólico inverso de um número.|núm
ATANH|Tangente hiperbólica inversa de um número.|núm
COSEC|Cossecante de um ângulo em radianos.|núm
COSECH|Cossecante hiperbólica de um número.|núm
COT|Cotangente de um ângulo em radianos.|núm
COTH|Cotangente hiperbólica de um número.|núm
SEC|Secante de um ângulo em radianos.|núm
SECH|Secante hiperbólica de um número.|núm
RAIZPI|Raiz quadrada de um número multiplicado por pi.|núm
RQUAD|Raiz quadrada de um número multiplicado por pi (nome antigo de RAIZPI).|núm
ARREDMULTB.MAT|Arredonda um número para baixo até o múltiplo mais próximo, em direção a zero ou ao infinito negativo.|núm,[significância],[modo]
ARREDMULTB.PRECISO|Arredonda um número para baixo até o múltiplo mais próximo de significância.|núm,[significância]
TETO.MAT|Arredonda um número para cima até o múltiplo mais próximo.|núm,[significância],[modo]
TETO.PRECISO|Arredonda um número para cima até o múltiplo mais próximo de significância.|núm,[significância]
ISO.TETO|Arredonda um número para cima até o inteiro ou múltiplo de significância mais próximo.|núm,[significância]
ECMA.TETO|Arredonda um número para cima até o múltiplo de significância mais próximo (padrão ECMA).|núm,significância
COMBINA|Número de combinações com repetições.|núm,núm_escolhido
MULTINOMIAL|Multinomial de um conjunto de números.|núm1,[núm2],…
PERMUTAS|Número de permutações com repetições.|núm,núm_escolhido
DECIMAL|Converte a representação em texto de um número, numa base dada, para decimal.|texto,base
BASE|Converte um número decimal em texto, numa base dada.|núm,base,[tamanho_mín]
ASC|Converte caracteres de largura total em largura média.|texto
DIREITAB|Últimos caracteres de um texto, contando bytes.|texto,[núm_bytes]
ESQUERDAB|Primeiros caracteres de um texto, contando bytes.|texto,[núm_bytes]
EXT.TEXTOB|Caracteres do meio de um texto, contando bytes.|texto,núm_inicial,núm_bytes
NÚM.CARACTB|Número de bytes de um texto.|texto
LOCALIZARB|Posição de um texto dentro de outro, contando bytes e sem diferenciar maiúsculas.|texto_procurado,no_texto,[núm_inicial]
PROCURARB|Posição de um texto dentro de outro, contando bytes e diferenciando maiúsculas.|texto_procurado,no_texto,[núm_inicial]
SUBSTITUIRB|Troca parte de um texto por outro, contando bytes.|texto_antigo,núm_inicial,núm_bytes,novo_texto
MATRIZPARATEXTO|Converte uma matriz em texto.|matriz,[formato]
PORCENTAGEMDE|Porcentagem que um valor representa de outro.|valor,total
APARARINTERVALO|Remove linhas e colunas vazias das bordas de um intervalo.|matriz
ISOMITTED|Verifica se um argumento de LAMBDA foi omitido.|argumento
DIATRABALHO.INTL|Data que fica alguns dias úteis antes ou depois de outra, com fins de semana personalizados.|data_inicial,dias,[fim_de_semana],[feriados]
DIATRABALHOTOTAL.INTL|Dias úteis entre duas datas, com fins de semana personalizados.|data_inicial,data_final,[fim_de_semana],[feriados]
BD|Depreciação de um bem por período, pelo método de saldos fixos.|custo,residual,vida_útil,período,[mês]
BDD|Depreciação de um bem pelo método de saldos decrescentes duplos ou outro fator.|custo,residual,vida_útil,período,[fator]
BDV|Depreciação de um bem em qualquer período, incluindo parciais, pelo método de saldos decrescentes variáveis.|custo,residual,vida_útil,início_período,fim_período,[fator],[sem_mudança]
BDCONTAR|Conta as células com números de um banco de dados que atendem aos critérios.|banco_dados,campo,critérios
BDCONTARA|Conta as células não vazias de um banco de dados que atendem aos critérios.|banco_dados,campo,critérios
BDDESVPA|Desvio padrão de uma população, a partir dos registros do banco de dados que atendem aos critérios.|banco_dados,campo,critérios
BDEST|Desvio padrão de uma amostra, a partir dos registros do banco de dados que atendem aos critérios.|banco_dados,campo,critérios
BDEXTRAIR|Extrai um único registro de um banco de dados que atende aos critérios.|banco_dados,campo,critérios
BDMULTIPL|Multiplica os valores de um campo dos registros que atendem aos critérios.|banco_dados,campo,critérios
BDMÁX|Maior valor de um campo dos registros que atendem aos critérios.|banco_dados,campo,critérios
BDMÉDIA|Média dos valores de um campo dos registros que atendem aos critérios.|banco_dados,campo,critérios
BDMÍN|Menor valor de um campo dos registros que atendem aos critérios.|banco_dados,campo,critérios
BDSOMA|Soma os valores de um campo dos registros que atendem aos critérios.|banco_dados,campo,critérios
BDVAREST|Variância de uma amostra, a partir dos registros do banco de dados que atendem aos critérios.|banco_dados,campo,critérios
BDVARP|Variância de uma população, a partir dos registros do banco de dados que atendem aos critérios.|banco_dados,campo,critérios
BESSELI|Função de Bessel modificada In(x).|x,n
BESSELJ|Função de Bessel Jn(x).|x,n
BESSELK|Função de Bessel modificada Kn(x).|x,n
BESSELY|Função de Bessel Yn(x).|x,n
BINADEC|Converte um número binário em decimal.|núm
BINAHEX|Converte um número binário em hexadecimal.|núm,[casas]
BINAOCT|Converte um número binário em octal.|núm,[casas]
DECABIN|Converte um número decimal em binário.|núm,[casas]
DECAHEX|Converte um número decimal em hexadecimal.|núm,[casas]
DECAOCT|Converte um número decimal em octal.|núm,[casas]
HEXABIN|Converte um número hexadecimal em binário.|núm,[casas]
HEXADEC|Converte um número hexadecimal em decimal.|núm
HEXAOCT|Converte um número hexadecimal em octal.|núm,[casas]
OCTABIN|Converte um número octal em binário.|núm,[casas]
OCTADEC|Converte um número octal em decimal.|núm
OCTAHEX|Converte um número octal em hexadecimal.|núm,[casas]
BITAND|E bit a bit de dois números.|núm1,núm2
BITOR|OU bit a bit de dois números.|núm1,núm2
BITXOR|OU exclusivo bit a bit de dois números.|núm1,núm2
DESLOCESQBIT|Desloca os bits de um número para a esquerda.|núm,quantidade
DESLOCDIRBIT|Desloca os bits de um número para a direita.|núm,quantidade
COMPLEXO|Cria um número complexo a partir das partes real e imaginária.|núm_real,i_núm,[sufixo]
CONVERTER|Converte um número de uma unidade de medida para outra.|núm,de_unidade,para_unidade
DEF.NÚM.DEC|Converte um número em texto, numa base dada, para decimal.|texto,base
DEGRAU|Testa se um número é maior ou igual a um limite.|núm,[limite]
DELTA|Testa se dois números são iguais.|núm1,[núm2]
FUNERRO|Função de erro entre um limite inferior e superior.|limite_inferior,[limite_superior]
FUNERRO.PRECISO|Função de erro entre zero e um limite.|x
FUNERROCOMPL|Função de erro complementar entre um limite e o infinito.|x
FUNERROCOMPL.PRECISO|Função de erro complementar entre um limite e o infinito.|x
GAMA|Valor da função gama.|núm
LNGAMA|Logaritmo natural da função gama.|núm
LNGAMA.PRECISO|Logaritmo natural da função gama.|núm
GAUSS|Probabilidade de um valor padrão ficar entre a média e z desvios padrões.|z
PHI|Valor da função de densidade da distribuição normal padrão.|x
IMABS|Valor absoluto (módulo) de um número complexo.|núm_complexo
IMAGINÁRIO|Parte imaginária de um número complexo.|núm_complexo
IMREAL|Parte real de um número complexo.|núm_complexo
IMARG|Argumento (ângulo em radianos) de um número complexo.|núm_complexo
IMCONJ|Conjugado de um número complexo.|núm_complexo
IMCOS|Cosseno de um número complexo.|núm_complexo
IMCOSEC|Cossecante de um número complexo.|núm_complexo
IMCOSECH|Cossecante hiperbólica de um número complexo.|núm_complexo
IMCOSH|Cosseno hiperbólico de um número complexo.|núm_complexo
IMCOT|Cotangente de um número complexo.|núm_complexo
IMDIV|Quociente de dois números complexos.|núm_complexo1,núm_complexo2
IMEXP|Exponencial de um número complexo.|núm_complexo
IMLN|Logaritmo natural de um número complexo.|núm_complexo
IMLOG10|Logaritmo de base 10 de um número complexo.|núm_complexo
IMLOG2|Logaritmo de base 2 de um número complexo.|núm_complexo
IMPOT|Número complexo elevado a uma potência.|núm_complexo,núm
IMPROD|Produto de números complexos.|núm_complexo1,[núm_complexo2],…
IMRAIZ|Raiz quadrada de um número complexo.|núm_complexo
IMSEC|Secante de um número complexo.|núm_complexo
IMSECH|Secante hiperbólica de um número complexo.|núm_complexo
IMSENH|Seno hiperbólico de um número complexo.|núm_complexo
IMSENO|Seno de um número complexo.|núm_complexo
IMSOMA|Soma de números complexos.|núm_complexo1,[núm_complexo2],…
IMSUBTR|Diferença entre dois números complexos.|núm_complexo1,núm_complexo2
IMTAN|Tangente de um número complexo.|núm_complexo
AMORDEGRC|Depreciação de cada período contábil, com coeficiente de depreciação (sistema contábil francês).|custo,data_aquisição,primeiro_período,valor_residual,período,taxa,[base]
CUPDATAANT|Data do cupom anterior à data de liquidação.|liquidação,vencimento,frequência,[base]
CUPDATAPRÓX|Data do próximo cupom após a data de liquidação.|liquidação,vencimento,frequência,[base]
CUPDIAS|Número de dias do período do cupom que contém a data de liquidação.|liquidação,vencimento,frequência,[base]
CUPDIASINLIQ|Número de dias do início do cupom até a data de liquidação.|liquidação,vencimento,frequência,[base]
CUPDIASPRÓX|Número de dias da liquidação até o próximo cupom.|liquidação,vencimento,frequência,[base]
CUPNÚM|Número de cupons a pagar entre a liquidação e o vencimento.|liquidação,vencimento,frequência,[base]
DURAÇÃOP|Número de períodos necessários para um investimento atingir um valor.|taxa,vp,vf
MDURAÇÃO|Duração de Macauley modificada de um título.|liquidação,vencimento,taxa,lucro,frequência,[base]
JUROSACUM|Juros acumulados de um título que paga juros periódicos.|emissão,primeiro_juro,liquidação,taxa,valor_nominal,frequência,[base],[método_cálculo]
JUROSACUMV|Juros acumulados de um título que paga juros no vencimento.|emissão,liquidação,taxa,valor_nominal,[base]
LUCRODESC|Taxa de rendimento anual de um título descontado.|liquidação,vencimento,preço,resgate,[base]
LUCROPRIMINC|Rendimento de um título com primeiro período irregular.|liquidação,vencimento,emissão,primeiro_cupom,taxa,preço,resgate,frequência,[base]
LUCROÚLTINC|Rendimento de um título com último período irregular.|liquidação,vencimento,último_juro,taxa,preço,resgate,frequência,[base]
LUCROVENC|Rendimento anual de um título que paga juros no vencimento.|liquidação,vencimento,emissão,taxa,preço,[base]
PREÇODESC|Preço por R$ 100 de valor nominal de um título descontado.|liquidação,vencimento,desconto,resgate,[base]
PREÇOPRIMINC|Preço por R$ 100 de um título com primeiro período irregular.|liquidação,vencimento,emissão,primeiro_cupom,taxa,lucro,resgate,frequência,[base]
PREÇOÚLTINC|Preço por R$ 100 de um título com último período irregular.|liquidação,vencimento,último_juro,taxa,lucro,resgate,frequência,[base]
PREÇOVENC|Preço por R$ 100 de um título que paga juros no vencimento.|liquidação,vencimento,emissão,taxa,lucro,[base]
RECEBER|Valor recebido no vencimento de um título totalmente investido.|liquidação,vencimento,investimento,taxa_desconto,[base]
TAXAJURO|Taxa de juros de um título totalmente investido.|liquidação,vencimento,investimento,resgate,[base]
TAXAJUROS|Taxa de juros de um título totalmente investido.|liquidação,vencimento,investimento,resgate,[base]
OTN|Rendimento equivalente a uma letra do tesouro.|liquidação,vencimento,taxa
OTNLUCRO|Rendimento de uma letra do tesouro.|liquidação,vencimento,preço
OTNVALOR|Preço por R$ 100 de valor nominal de uma letra do tesouro.|liquidação,vencimento,taxa
MOEDADEC|Converte um preço em fração para decimal.|moeda_fracionária,fração
MOEDAFRA|Converte um preço decimal em fração.|moeda_decimal,fração
TIRAR|Remove caracteres não imprimíveis de um texto.|texto
ÉPGTO|Juros pagos durante um período de um investimento.|taxa,período,nper,vp
VARA|Variância de uma amostra, incluindo texto e valores lógicos.|valor1,[valor2],…
VARP|Variância de uma população.|núm1,[núm2],…
VARPA|Variância de uma população, incluindo texto e valores lógicos.|valor1,[valor2],…
DESVPADA|Desvio padrão de uma amostra, incluindo texto e valores lógicos.|valor1,[valor2],…
DESVPADP|Desvio padrão de uma população.|núm1,[núm2],…
DESVPADPA|Desvio padrão de uma população, incluindo texto e valores lógicos.|valor1,[valor2],…
DESVQ|Soma dos quadrados dos desvios em relação à média.|núm1,[núm2],…
MÁXIMOA|Maior valor, incluindo texto e valores lógicos.|valor1,[valor2],…
MÉDIAA|Média, incluindo texto e valores lógicos.|valor1,[valor2],…
MÍNIMOA|Menor valor, incluindo texto e valores lógicos.|valor1,[valor2],…
MODO.MULT|Valores mais frequentes de um conjunto, como matriz vertical.|núm1,[núm2],…
MODO.ÚNICO|Valor mais frequente de um conjunto.|núm1,[núm2],…
COVAR|Covariância de uma população entre dois conjuntos de dados.|matriz1,matriz2
COVARIAÇÃO.P|Covariância de uma população entre dois conjuntos de dados.|matriz1,matriz2
COVARIAÇÃO.S|Covariância de uma amostra entre dois conjuntos de dados.|matriz1,matriz2
DISTORÇÃO.P|Assimetria de uma distribuição, com base numa população.|núm1,[núm2],…
ORDEM.PORCENTUAL|Posição de um valor num conjunto, como porcentagem.|matriz,x,[significância]
ORDEM.PORCENTUAL.EXC|Posição de um valor num conjunto, como porcentagem (exclui 0 e 1).|matriz,x,[significância]
ORDEM.PORCENTUAL.INC|Posição de um valor num conjunto, como porcentagem (inclui 0 e 1).|matriz,x,[significância]
PERCENTIL.EXC|K-ésimo percentil de um conjunto, com k entre 0 e 1 exclusivos.|matriz,k
QUARTIL.EXC|Quartil de um conjunto, com base em percentis entre 0 e 1 exclusivos.|matriz,quarto
PREVISÃO|Valor futuro previsto por uma tendência linear.|x,y_conhecido,x_conhecido
PREVISÃO.ETS|Valor futuro previsto por suavização exponencial.|data_alvo,valores,linha_do_tempo,[sazonalidade],[preencher_dados],[agregação]
PREVISÃO.ETS.CONFINT|Intervalo de confiança de um valor previsto por suavização exponencial.|data_alvo,valores,linha_do_tempo,[nível_confiança],[sazonalidade],[preencher_dados],[agregação]
PREVISÃO.ETS.SAZONALIDADE|Duração do padrão sazonal detectado nos dados.|valores,linha_do_tempo,[preencher_dados],[agregação]
PREVISÃO.ETS.STAT|Estatística da previsão por suavização exponencial.|valores,linha_do_tempo,tipo_estatística,[sazonalidade],[preencher_dados],[agregação]
PROJ.LIN|Estatísticas de uma reta ajustada aos dados, como matriz.|y_conhecido,[x_conhecido],[constante],[estatística]
PROJ.LOG|Estatísticas de uma curva exponencial ajustada aos dados, como matriz.|y_conhecido,[x_conhecido],[constante],[estatística]
FISHER|Transformação de Fisher.|x
FISHERINV|Inverso da transformação de Fisher.|y
SOMAX2DY2|Soma da diferença dos quadrados dos valores correspondentes de duas matrizes.|matriz_x,matriz_y
SOMAX2SY2|Soma da soma dos quadrados dos valores correspondentes de duas matrizes.|matriz_x,matriz_y
SOMAXMY2|Soma dos quadrados das diferenças dos valores correspondentes de duas matrizes.|matriz_x,matriz_y
DISTNORM|Distribuição normal acumulada (nome antigo de DIST.NORM.N).|x,média,desv_padrão,cumulativo
DISTNORMP|Distribuição normal padrão acumulada (nome antigo).|z
DISTBETA|Distribuição beta acumulada (nome antigo de DIST.BETA).|x,alfa,beta,[A],[B]
DIST.BETA|Distribuição beta.|x,alfa,beta,cumulativo,[A],[B]
BETA.ACUM.INV|Inverso da distribuição beta acumulada.|probabilidade,alfa,beta,[A],[B]
INV.BETA|Inverso da distribuição beta acumulada.|probabilidade,alfa,beta,[A],[B]
DIST.BIN.NEG|Distribuição binomial negativa.|núm_fracassos,núm_sucessos,prob_sucesso
DIST.BIN.NEG.N|Distribuição binomial negativa.|núm_fracassos,núm_sucessos,prob_sucesso,cumulativo
DESC|Taxa de desconto de um título.|liquidação,vencimento,preço,resgate,[base]
DISTRBINOM|Probabilidade da distribuição binomial (nome antigo).|núm_s,tentativas,probabilidade_s,cumulativo
DISTR.EXPON|Distribuição exponencial.|x,lambda,cumulativo
DISTEXPON|Distribuição exponencial (nome antigo).|x,lambda,cumulativo
DIST.F|Distribuição de probabilidade F (cauda esquerda).|x,graus_liberdade1,graus_liberdade2,cumulativo
DIST.F.CD|Distribuição de probabilidade F (cauda direita).|x,graus_liberdade1,graus_liberdade2
DISTF|Distribuição de probabilidade F, cauda direita (nome antigo).|x,graus_liberdade1,graus_liberdade2
DIST.GAMA|Distribuição gama.|x,alfa,beta,cumulativo
DISTGAMA|Distribuição gama (nome antigo).|x,alfa,beta,cumulativo
DIST.HIPERGEOM|Distribuição hipergeométrica (nome antigo).|amostra_s,núm_amostra,população_s,núm_população
DIST.HIPERGEOM.N|Distribuição hipergeométrica.|amostra_s,núm_amostra,população_s,núm_população,cumulativo
DIST.LOGNORMAL|Distribuição lognormal acumulada (nome antigo).|x,média,desv_padrão
DIST.LOGNORMAL.N|Distribuição lognormal.|x,média,desv_padrão,cumulativo
POISSON|Distribuição de Poisson (nome antigo).|x,média,cumulativo
DIST.QUI|Distribuição qui-quadrado, cauda direita (nome antigo).|x,graus_liberdade
DIST.QUIQUA|Distribuição qui-quadrado, cauda esquerda.|x,graus_liberdade,cumulativo
DIST.QUIQUA.CD|Distribuição qui-quadrado, cauda direita.|x,graus_liberdade
DIST.T|Distribuição t de Student (nome antigo).|x,graus_liberdade,caudas
DIST.T.BC|Distribuição t de Student, bicaudal.|x,graus_liberdade
DIST.T.CD|Distribuição t de Student, cauda direita.|x,graus_liberdade
DISTT|Distribuição t de Student (nome antigo).|x,graus_liberdade,caudas
DIST.WEIBULL|Distribuição de Weibull.|x,alfa,beta,cumulativo
WEIBULL|Distribuição de Weibull (nome antigo).|x,alfa,beta,cumulativo
CRIT.BINOM|Menor valor para o qual a distribuição binomial acumulada atinge um critério.|tentativas,probabilidade_s,alfa
INV.BINOM|Menor valor para o qual a distribuição binomial acumulada atinge um critério.|tentativas,probabilidade_s,alfa
INTERV.DISTR.BINOM|Probabilidade de um resultado de tentativas usando a distribuição binomial.|tentativas,probabilidade_s,núm_s,[núm_s2]
INV.F|Inverso da distribuição F, cauda esquerda.|probabilidade,graus_liberdade1,graus_liberdade2
INV.F.CD|Inverso da distribuição F, cauda direita.|probabilidade,graus_liberdade1,graus_liberdade2
INVF|Inverso da distribuição F, cauda direita (nome antigo).|probabilidade,graus_liberdade1,graus_liberdade2
INV.GAMA|Inverso da distribuição gama acumulada.|probabilidade,alfa,beta
INVGAMA|Inverso da distribuição gama acumulada (nome antigo).|probabilidade,alfa,beta
INV.LOGNORMAL|Inverso da distribuição lognormal acumulada.|probabilidade,média,desv_padrão
INVLOG|Inverso da distribuição lognormal acumulada (nome antigo).|probabilidade,média,desv_padrão
INV.NORMP.N|Inverso da distribuição normal padrão acumulada.|probabilidade
INV.QUI|Inverso da distribuição qui-quadrado, cauda direita (nome antigo).|probabilidade,graus_liberdade
INV.QUIQUA|Inverso da distribuição qui-quadrado, cauda esquerda.|probabilidade,graus_liberdade
INV.QUIQUA.CD|Inverso da distribuição qui-quadrado, cauda direita.|probabilidade,graus_liberdade
INV.T|Inverso da distribuição t de Student, cauda esquerda.|probabilidade,graus_liberdade
INV.T.BC|Inverso da distribuição t de Student, bicaudal.|probabilidade,graus_liberdade
INVT|Inverso da distribuição t de Student, bicaudal (nome antigo).|probabilidade,graus_liberdade
INT.CONFIANÇA.NORM|Intervalo de confiança da média de uma população, pela distribuição normal.|alfa,desv_padrão,tamanho
INT.CONFIANÇA.T|Intervalo de confiança da média de uma população, pela distribuição t de Student.|alfa,desv_padrão,tamanho
TESTE.F|Resultado do teste F de duas matrizes.|matriz1,matriz2
TESTEF|Resultado do teste F de duas matrizes (nome antigo).|matriz1,matriz2
TESTE.QUI|Teste de independência qui-quadrado (nome antigo).|intervalo_real,intervalo_esperado
TESTE.QUIQUA|Teste de independência qui-quadrado.|intervalo_real,intervalo_esperado
TESTE.T|Probabilidade associada ao teste t de Student.|matriz1,matriz2,caudas,tipo
TESTET|Probabilidade associada ao teste t de Student (nome antigo).|matriz1,matriz2,caudas,tipo
TESTE.Z|Valor P bicaudal de um teste z.|matriz,x,[sigma]
TESTEZ|Valor P bicaudal de um teste z (nome antigo).|matriz,x,[sigma]
EPADYX|Erro padrão do valor y previsto para cada x de uma regressão.|y_conhecido,x_conhecido
`;

export const EXTRA_HELP: Record<string, FunctionHelp> = Object.fromEntries(
  TABLE.trim()
    .split("\n")
    .map((line) => {
      const [name, doc, args] = line.split("|");
      return [name, { doc, args: args.split(",") }];
    }),
);
