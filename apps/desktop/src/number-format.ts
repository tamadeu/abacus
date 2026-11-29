/**
 * Soma `delta` casas decimais a um formato numérico do Excel (`#,##0.00`,
 * `0%`, `"R$" #,##0.00`…), no mínimo zero. O formato geral vira `0.0` ao
 * aumentar, como no Excel. Textos e datas, sem parte numérica, ficam como estão.
 */
export function withDecimals(format: string, delta: number): string {
  if (format.toLowerCase() === "general" || format === "") return delta > 0 ? "0.0" : format;
  const match = /^(.*?)([#0,]*[0#])(?:\.(0+))?(.*)$/s.exec(format);
  if (!match || /[ymdhs]/i.test(match[1] + match[4].replace(/"[^"]*"/g, ""))) return format;
  const [, before, digits, decimals = "", after] = match;
  const count = Math.max(0, decimals.length + delta);
  return `${before}${digits}${count > 0 ? "." + "0".repeat(count) : ""}${after}`;
}
