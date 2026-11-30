/** Categorias da aba Fórmulas, como a "Biblioteca de Funções" do Excel. */
export interface FunctionCategory {
  id: string;
  label: string;
  icon: string;
  names: string[];
}

const list = (text: string) => text.split(/\s+/).filter(Boolean);

export const FUNCTION_CATEGORIES: FunctionCategory[] = [
  {
    id: "financial",
    label: "Financeira",
    icon: "i-money",
    names: list(
      "PGTO VP VF TAXA NPER VPL TIR IPGTO PPGTO DPD SDA MTIR XTIR XVPL EFETIVA NOMINAL PGTOJURACUM PGTOCAPACUM AMORLINC DURAÇÃO PREÇO LUCRO",
    ),
  },
  {
    id: "logical",
    label: "Lógica",
    icon: "i-logic",
    names: list("SE SES E OU NÃO XOR SEERRO SENÃODISP VERDADEIRO FALSO LET LAMBDA"),
  },
  {
    id: "text",
    label: "Texto",
    icon: "i-text",
    names: list(
      "CONCAT CONCATENAR UNIRTEXTO ESQUERDA DIREITA EXT.TEXTO NÚM.CARACT MAIÚSCULA MINÚSCULA PRI.MAIÚSCULA ARRUMAR SUBSTITUIR MUDAR LOCALIZAR PROCURAR TEXTO VALOR REPT EXATO DIVIDIRTEXTO TEXTOANTES TEXTODEPOIS REGEX.TESTAR REGEX.EXTRAIR REGEX.SUBSTITUIR",
    ),
  },
  {
    id: "date",
    label: "Data e Hora",
    icon: "i-calendar",
    names: list(
      "HOJE AGORA DATA ANO MÊS DIA HORA MINUTO SEGUNDO DIA.DA.SEMANA NÚMSEMANA DATADIF DATAM FIMMÊS DIAS DIATRABALHO DIATRABALHOTOTAL DATA.VALOR TEMPO VALOR.TEMPO DIAS360 FRAÇÃOANO",
    ),
  },
  {
    id: "lookup",
    label: "Pesquisa e Referência",
    icon: "i-find",
    names: list(
      "PROCV PROCH PROCX PROC ÍNDICE CORRESP CORRESPX ESCOLHER DESLOC INDIRETO LIN COL LINS COLS TRANSPOR FILTRO CLASSIFICAR CLASSIFICARPOR ÚNICO SEQUÊNCIA HIPERLINK ENDEREÇO",
    ),
  },
  {
    id: "math",
    label: "Matemática",
    icon: "i-sigma",
    names: list(
      "SOMA SOMASE SOMASES SOMARPRODUTO SUBTOTAL AGREGAR MULT ABS ARRED ARREDONDAR.PARA.CIMA ARREDONDAR.PARA.BAIXO INT TRUNCAR MOD POTÊNCIA RAIZ EXP LN LOG LOG10 FATORIAL MDC MMC ALEATÓRIO ALEATÓRIOENTRE PI SINAL QUOCIENTE TETO SEN COS TAN ASEN ACOS ATAN GRAUS RADIANOS",
    ),
  },
  {
    id: "stats",
    label: "Estatística",
    icon: "i-column",
    names: list(
      "MÉDIA MÉDIASE MÉDIASES MED MODO MÁXIMO MÍNIMO MAIOR MENOR CONT.NÚM CONT.VALORES CONT.SE CONT.SES CONTAR.VAZIO MÁXIMOSES MÍNIMOSES DESVPAD DESVPAD.P DESVPAD.A VAR VAR.P CORREL PERCENTIL QUARTIL ORDEM ORDEM.EQ INCLINAÇÃO INTERCEPÇÃO PREVISÃO.LINEAR TENDÊNCIA CRESCIMENTO FREQÜÊNCIA DIST.NORM.N INV.NORM.N",
    ),
  },
  {
    id: "info",
    label: "Informações",
    icon: "i-info",
    names: list(
      "ÉNÚM ÉTEXTO ÉERRO ÉERROS É.NÃO.DISP ÉLÓGICO ÉREF ÉCÉL.VAZIA ÉPAR ÉIMPAR ÉFÓRMULA TIPO TIPO.ERRO N T CÉL INFORMAÇÃO NÃO.DISP FÓRMULATEXTO",
    ),
  },
];
