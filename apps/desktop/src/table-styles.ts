import type { TableStyle } from "./engine";

/** Estilos da galeria "Formatar como tabela". */
export const TABLE_STYLES: { name: string; style: TableStyle }[] = [
  { name: "Índigo", style: { headerFill: "#4f46e5", headerText: "#ffffff", bandFill: "#e0e7ff", borders: false } },
  { name: "Azul", style: { headerFill: "#2563eb", headerText: "#ffffff", bandFill: "#dbeafe", borders: false } },
  { name: "Verde", style: { headerFill: "#16a34a", headerText: "#ffffff", bandFill: "#dcfce7", borders: false } },
  { name: "Laranja", style: { headerFill: "#ea580c", headerText: "#ffffff", bandFill: "#ffedd5", borders: false } },
  { name: "Cinza", style: { headerFill: "#374151", headerText: "#ffffff", bandFill: "#e5e7eb", borders: false } },
  { name: "Simples", style: { headerFill: "", headerText: "", bandFill: "#f3f4f6", borders: true } },
];
