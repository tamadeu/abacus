import type { ObjectView, ShapeName, SparkKind, CellLink, Engine, PasteSpecialOptions, Range, SpecialKind, SplitText } from "./engine";

interface Deps {
  engine: Engine;
  sheet: () => number;
  selection: () => Range;
  /** Depois de inserir um objeto: seleciona-o. */
  objectAdded: (obj: ObjectView) => void;
  /** Grava as mudanças de um objeto. */
  saveObject: (obj: ObjectView) => Promise<void>;
  /** Lê `A1:C5` como intervalo. */
  parseRange: (text: string) => Range | null;
  rangeText: (range: Range) => string;
  /** O texto da nota da célula, se houver. */
  noteAt: (col: number, row: number) => string | undefined;
  /** O link da célula, se houver. */
  linkAt: (col: number, row: number) => CellLink | undefined;
  /** O texto da célula (para os títulos das colunas). */
  textAt: (col: number, row: number) => string;
  /** Salva o que está em edição; `false` se não pôde. */
  flush: () => Promise<boolean>;
  /** Marca o arquivo como alterado e redesenha. */
  changed: () => Promise<void>;
  /** Seleciona um intervalo na grade. */
  select: (range: Range) => void;
  /** Marca as células encontradas e vai para a primeira. */
  showFound: (cells: { col: number; row: number }[]) => Promise<void>;
  status: (text: string) => void;
}

const colName = (col: number): string => {
  let n = col;
  let out = "";
  do {
    out = String.fromCharCode(65 + (n % 26)) + out;
    n = Math.floor(n / 26) - 1;
  } while (n >= 0);
  return out;
};

type Field = { label: string; input: HTMLInputElement };

/** Caixas de diálogo das ferramentas de dados: Colar especial, Texto para colunas, Remover duplicatas. */
export function setupDataTools(deps: Deps) {
  const el = <K extends keyof HTMLElementTagNameMap>(
    tag: K,
    cls = "",
    text = "",
  ) => {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text) node.textContent = text;
    return node;
  };

  let counter = 0;
  const choice = (
    name: string,
    type: "radio" | "checkbox",
    label: string,
    value: string,
    checked = false,
  ): Field => {
    const row = el("label", "dlg-choice");
    const input = el("input");
    input.type = type;
    input.name = name;
    input.value = value;
    input.checked = checked;
    row.append(input, el("span", "", label));
    return { label, input: Object.assign(input, { row }) as HTMLInputElement };
  };
  const rowOf = (field: Field) =>
    (field.input as HTMLInputElement & { row: HTMLElement }).row;

  /** Abre a caixa e devolve o botão OK (já ligado) e o corpo, para o chamador montar. */
  function open(
    title: string,
    build: (
      body: HTMLElement,
      error: (text: string) => void,
    ) => () => Promise<boolean>,
    done: () => void | Promise<void>,
  ) {
    const dialog = el("dialog", "dlg");
    const head = el("h3", "", title);
    const body = el("div", "dlg-body");
    const message = el("p", "dlg-error");
    message.hidden = true;
    const ok = el("button", "dlg-ok", "OK");
    ok.type = "button";
    const cancel = el("button", "", "Cancelar");
    cancel.type = "button";
    const foot = el("div", "dlg-foot");
    foot.append(cancel, ok);
    dialog.append(head, body, message, foot);
    document.body.append(dialog);
    const run = build(body, (text) => {
      message.textContent = text;
      message.hidden = text === "";
    });
    const close = () => {
      dialog.close();
      dialog.remove();
    };
    cancel.addEventListener("click", close);
    dialog.addEventListener("cancel", () => dialog.remove());
    ok.addEventListener("click", async () => {
      ok.disabled = true;
      try {
        if (await run()) {
          close();
          await done();
        }
      } catch (error) {
        message.textContent = String(error);
        message.hidden = false;
      }
      ok.disabled = false;
    });
    dialog.showModal();
  }

  const group = (
    body: HTMLElement,
    title: string,
    ...fields: (Field | HTMLElement)[]
  ) => {
    const box = el("fieldset", "dlg-group");
    box.append(el("legend", "", title));
    for (const field of fields)
      box.append("input" in field ? rowOf(field) : field);
    body.append(box);
  };

  // -- Colar especial ---------------------------------------------------------

  async function pasteSpecial(col: number, row: number): Promise<Range | null> {
    if (!(await deps.flush())) return null;
    return new Promise((resolve) => {
      let result: Range | null = null;
      const id = `ps${counter++}`;
      open(
        "Colar especial",
        (body, error) => {
          const what = [
            choice(`${id}-what`, "radio", "Tudo", "all", true),
            choice(`${id}-what`, "radio", "Valores", "values"),
            choice(
              `${id}-what`,
              "radio",
              "Valores e formatos",
              "valuesAndFormats",
            ),
            choice(`${id}-what`, "radio", "Formatos", "formats"),
          ];
          const op = [
            choice(`${id}-op`, "radio", "Nenhuma", "none", true),
            choice(`${id}-op`, "radio", "Adicionar", "add"),
            choice(`${id}-op`, "radio", "Subtrair", "subtract"),
            choice(`${id}-op`, "radio", "Multiplicar", "multiply"),
            choice(`${id}-op`, "radio", "Dividir", "divide"),
          ];
          const skip = choice(
            `${id}-skip`,
            "checkbox",
            "Ignorar células em branco",
            "skip",
          );
          const transpose = choice(
            `${id}-t`,
            "checkbox",
            "Transpor (linhas viram colunas)",
            "t",
          );
          group(body, "Colar", ...what);
          group(body, "Operação", ...op);
          group(body, "Opções", skip, transpose);
          return async () => {
            const pick = (list: Field[]) =>
              list.find((f) => f.input.checked)?.input.value ?? "";
            const options: PasteSpecialOptions = {
              what: pick(what) as PasteSpecialOptions["what"],
              op: pick(op) as PasteSpecialOptions["op"],
              skipBlanks: skip.input.checked,
              transpose: transpose.input.checked,
            };
            try {
              result = await deps.engine.pasteSpecial(
                deps.sheet(),
                col,
                row,
                options,
              );
            } catch (e) {
              error(String(e));
              return false;
            }
            return true;
          };
        },
        async () => {
          if (result) {
            deps.select(result);
            await deps.changed();
          }
          resolve(result);
        },
      );
    });
  }

  // -- Texto para colunas -----------------------------------------------------

  function textToColumns() {
    const range = deps.selection();
    if (range.cols !== 1) {
      deps.status("Selecione uma só coluna para dividir");
      return;
    }
    const id = `tc${counter++}`;
    let applied: Range | null = null;
    open(
      "Texto para colunas",
      (body, error) => {
        const delimited = choice(
          `${id}-kind`,
          "radio",
          "Delimitado (separadores)",
          "delimited",
          true,
        );
        const fixed = choice(`${id}-kind`, "radio", "Largura fixa", "fixed");
        group(body, "Dividir por", delimited, fixed);
        const tab = choice(`${id}-sep`, "checkbox", "Tabulação", "\t");
        const semi = choice(
          `${id}-sep`,
          "checkbox",
          "Ponto e vírgula",
          ";",
          true,
        );
        const comma = choice(`${id}-sep`, "checkbox", "Vírgula", ",");
        const space = choice(`${id}-sep`, "checkbox", "Espaço", " ");
        const other = choice(`${id}-sep`, "checkbox", "Outro:", "");
        const otherText = el("input", "dlg-short");
        otherText.type = "text";
        otherText.maxLength = 3;
        rowOf(other).append(otherText);
        const merge = choice(
          `${id}-merge`,
          "checkbox",
          "Tratar separadores seguidos como um só",
          "m",
        );
        group(body, "Separadores", tab, semi, comma, space, other, merge);
        const positions = el("input", "dlg-wide");
        positions.type = "text";
        positions.placeholder = "Posições onde começa cada coluna, ex.: 4, 10";
        group(body, "Largura fixa", positions);
        return async () => {
          let split: SplitText;
          if (fixed.input.checked) {
            const at = positions.value
              .split(/[\s,;]+/)
              .filter(Boolean)
              .map(Number);
            if (
              at.length === 0 ||
              at.some((n) => !Number.isInteger(n) || n < 1)
            ) {
              error("Digite as posições como números inteiros, ex.: 4, 10");
              return false;
            }
            split = { kind: "fixed", at };
          } else {
            const chars = [tab, semi, comma, space]
              .filter((f) => f.input.checked)
              .map((f) => f.input.value)
              .join("")
              .concat(other.input.checked ? otherText.value : "");
            if (!chars) {
              error("Escolha pelo menos um separador");
              return false;
            }
            split = { kind: "delimited", chars, merge: merge.input.checked };
          }
          if (!(await deps.flush())) return false;
          try {
            applied = await deps.engine.textToColumns(
              deps.sheet(),
              range,
              split,
            );
          } catch (e) {
            error(String(e));
            return false;
          }
          return true;
        };
      },
      async () => {
        if (!applied) return;
        deps.select(applied);
        deps.status("Texto dividido em colunas");
        await deps.changed();
      },
    );
  }

  // -- Remover duplicatas -----------------------------------------------------

  function removeDuplicates() {
    const range = deps.selection();
    if (range.rows < 2) {
      deps.status("Selecione os dados, com pelo menos duas linhas");
      return;
    }
    const id = `rd${counter++}`;
    let outcome: [number, number] | null = null;
    open(
      "Remover duplicatas",
      (body, error) => {
        const header = choice(
          `${id}-h`,
          "checkbox",
          "Meus dados têm cabeçalho",
          "h",
          true,
        );
        group(body, "Linhas", header);
        const columns: Field[] = [];
        const list = el("div", "dlg-columns");
        const titles = () => {
          for (let i = 0; i < columns.length; i++) {
            const text = header.input.checked
              ? deps.textAt(range.col + i, range.row).trim()
              : "";
            const name = text || `Coluna ${colName(range.col + i)}`;
            columns[i].input.nextElementSibling!.textContent = name;
          }
        };
        for (let i = 0; i < range.cols; i++) {
          const field = choice(`${id}-c`, "checkbox", "", String(i), true);
          columns.push(field);
          list.append(rowOf(field));
        }
        titles();
        header.input.addEventListener("change", titles);
        group(body, "Colunas que definem a duplicata", list);
        return async () => {
          const chosen = columns
            .filter((f) => f.input.checked)
            .map((f) => Number(f.input.value));
          if (chosen.length === 0) {
            error("Escolha pelo menos uma coluna");
            return false;
          }
          if (!(await deps.flush())) return false;
          try {
            outcome = await deps.engine.removeDuplicates(
              deps.sheet(),
              range,
              chosen,
              header.input.checked,
            );
          } catch (e) {
            error(String(e));
            return false;
          }
          return true;
        };
      },
      async () => {
        if (!outcome) return;
        const [removed, left] = outcome;
        deps.status(
          removed === 0
            ? "Nenhum valor duplicado encontrado"
            : `${removed} valores duplicados removidos; ${left} valores únicos permanecem`,
        );
        if (removed > 0) await deps.changed();
      },
    );
  }

  function goToSpecial() {
    const range = deps.selection();
    const id = `gs${counter++}`;
    const kinds: [SpecialKind, string][] = [
      ["formulas", "Fórmulas"],
      ["constants", "Constantes (valores digitados)"],
      ["numbers", "Números"],
      ["text", "Texto"],
      ["errors", "Erros"],
      ["blanks", "Células vazias"],
    ];
    let found: { col: number; row: number }[] | null = null;
    let label = "";
    open(
      "Ir para especial",
      (body, error) => {
        const fields = kinds.map(([value, text], i) =>
          choice(id, "radio", text, value, i === 0),
        );
        group(body, range.rows * range.cols === 1 ? "Selecionar na planilha toda" : "Selecionar na seleção", ...fields);
        return async () => {
          const chosen = fields.find((f) => f.input.checked)!;
          label = chosen.label.toLowerCase();
          try {
            found = await deps.engine.findSpecial(
              deps.sheet(),
              range,
              chosen.input.value as SpecialKind,
            );
          } catch (e) {
            error(String(e));
            return false;
          }
          return true;
        };
      },
      async () => {
        if (!found) return;
        if (found.length === 0) {
          deps.status(`Nenhuma célula do tipo "${label}" encontrada`);
          return;
        }
        await deps.showFound(found);
        deps.status(`${found.length} células encontradas (${label}). F3 percorre.`);
      },
    );
  }

  // -- Hiperlink ------------------------------------------------------------

  function hyperlink(col: number, row: number) {
    const existing = deps.linkAt(col, row);
    const id = `hl${counter++}`;
    let applied = false;
    open(
      existing ? "Editar hiperlink" : "Inserir hiperlink",
      (body, error) => {
        const text = el("input", "dlg-wide");
        text.type = "text";
        text.value = deps.textAt(col, row);
        text.placeholder = "(o endereço, se ficar vazio)";
        const web = choice(id, "radio", "Página, e-mail ou arquivo", "external", existing?.kind !== "internal");
        const here = choice(id, "radio", "Local neste documento (ex.: Planilha1!A1)", "internal", existing?.kind === "internal");
        const target = el("input", "dlg-wide");
        target.type = "text";
        target.value = existing?.target ?? "";
        target.placeholder = "https://exemplo.com";
        const tip = el("input", "dlg-wide");
        tip.type = "text";
        tip.value = existing?.tooltip ?? "";
        const labelled = (label: string, input: HTMLElement) => {
          const wrap = el("label", "dlg-field");
          wrap.append(el("span", "", label), input);
          return wrap;
        };
        const sync = () => {
          target.placeholder = here.input.checked ? "Planilha1!A1" : "https://exemplo.com";
        };
        web.input.addEventListener("change", sync);
        here.input.addEventListener("change", sync);
        sync();
        group(body, "Texto a exibir", text);
        group(body, "Vincular a", web, here, labelled("Endereço", target), labelled("Dica", tip));
        if (existing && !existing.dynamic) {
          const remove = el("button", "", "Remover hiperlink");
          remove.type = "button";
          remove.addEventListener("click", async () => {
            try {
              if (!(await deps.flush())) return;
              await deps.engine.removeLink(deps.sheet(), col, row);
              body.closest("dialog")?.querySelector<HTMLElement>(".dlg-foot button")?.click();
              deps.status("Hiperlink removido");
              await deps.changed();
            } catch (e) {
              error(String(e));
            }
          });
          body.append(remove);
        }
        return async () => {
          if (target.value.trim() === "") {
            error("Escreva o endereço do link");
            return false;
          }
          if (existing?.dynamic) {
            error("Este link vem de uma fórmula HYPERLINK; edite a fórmula");
            return false;
          }
          if (!(await deps.flush())) return false;
          const kind = here.input.checked ? "internal" : "external";
          let address = target.value.trim();
          if (kind === "external" && !/^[a-z][a-z0-9+.-]*:/i.test(address)) {
            address = address.includes("@") && !address.includes("/") ? `mailto:${address}` : `https://${address}`;
          }
          try {
            await deps.engine.setLink(
              deps.sheet(),
              col,
              row,
              { col, row, kind, target: address, tooltip: tip.value, dynamic: false },
              text.value === deps.textAt(col, row) ? null : text.value,
            );
          } catch (e) {
            error(String(e));
            return false;
          }
          applied = true;
          return true;
        };
      },
      async () => {
        if (!applied) return;
        deps.status("Hiperlink inserido");
        await deps.changed();
      },
    );
  }

  // -- Notas ----------------------------------------------------------------

  function note(col: number, row: number) {
    const existing = deps.noteAt(col, row);
    let saved = false;
    open(
      existing === undefined ? "Nova nota" : "Editar nota",
      (body, error) => {
        const text = el("textarea", "dlg-note");
        text.rows = 6;
        text.value = existing ?? "";
        body.append(text);
        setTimeout(() => text.focus(), 0);
        return async () => {
          if (!(await deps.flush())) return false;
          try {
            await deps.engine.setNote(deps.sheet(), col, row, text.value);
          } catch (e) {
            error(String(e));
            return false;
          }
          saved = true;
          return true;
        };
      },
      async () => {
        if (!saved) return;
        deps.status("Nota salva");
        await deps.changed();
      },
    );
  }

  async function deleteNote(col: number, row: number) {
    if (deps.noteAt(col, row) === undefined) {
      deps.status("A célula não tem nota");
      return;
    }
    try {
      await deps.engine.setNote(deps.sheet(), col, row, "");
      deps.status("Nota excluída");
      await deps.changed();
    } catch (e) {
      deps.status(String(e));
    }
  }

  // -- Minigráficos -----------------------------------------------------------

  function sparkline() {
    const sel = deps.selection();
    const id = `sp${counter++}`;
    let made = 0;
    open(
      "Criar minigráficos",
      (body, error) => {
        const field = (value: string) => {
          const input = el("input", "dlg-wide");
          input.type = "text";
          input.value = value;
          return input;
        };
        const oneDimensional = sel.rows === 1 || sel.cols === 1;
        const guess: Range = oneDimensional
          ? { col: sel.col + sel.cols, row: sel.row, cols: 1, rows: 1 }
          : { col: sel.col + sel.cols, row: sel.row, cols: 1, rows: sel.rows };
        const data = field(deps.rangeText(sel));
        const where = field(deps.rangeText(guess));
        const labelled = (label: string, input: HTMLElement) => {
          const wrap = el("label", "dlg-field");
          wrap.append(el("span", "", label), input);
          return wrap;
        };
        const kinds: [SparkKind, string][] = [
          ["line", "Linha"],
          ["column", "Coluna"],
          ["winloss", "Ganhos e perdas"],
        ];
        const fields = kinds.map(([value, text], i) => choice(id, "radio", text, value, i === 0));
        const color = el("input");
        color.type = "color";
        color.value = "#376092";
        group(body, "Escolha os dados", labelled("Intervalo de dados", data));
        group(body, "Escolha o local", labelled("Células do minigráfico", where));
        group(body, "Tipo", ...fields, labelled("Cor", color));
        return async () => {
          const source = deps.parseRange(data.value);
          const place = deps.parseRange(where.value);
          if (!source || !place) {
            error("Escreva os intervalos assim: A1:C5");
            return false;
          }
          if (!(await deps.flush())) return false;
          const kind = fields.find((f) => f.input.checked)!.input.value as SparkKind;
          try {
            made = await deps.engine.addSparklines(deps.sheet(), source, place, kind, color.value);
          } catch (e) {
            error(String(e));
            return false;
          }
          return true;
        };
      },
      async () => {
        if (made === 0) return;
        deps.status(made === 1 ? "Minigráfico criado" : `${made} minigráficos criados`);
        await deps.changed();
      },
    );
  }

  async function clearSparklines() {
    try {
      const count = await deps.engine.removeSparklines(deps.sheet(), deps.selection());
      deps.status(count === 0 ? "Nenhum minigráfico na seleção" : `${count} minigráficos removidos`);
      if (count > 0) await deps.changed();
    } catch (e) {
      deps.status(String(e));
    }
  }

  // -- Imagens e formas ---------------------------------------------------------

  function picture(col: number, row: number) {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = "image/png,image/jpeg,image/gif,image/bmp,image/webp";
    input.addEventListener("change", async () => {
      const file = input.files?.[0];
      if (!file) return;
      try {
        if (!(await deps.flush())) return;
        const url = await new Promise<string>((resolve, reject) => {
          const reader = new FileReader();
          reader.onload = () => resolve(String(reader.result));
          reader.onerror = () => reject(new Error("não foi possível ler o arquivo"));
          reader.readAsDataURL(file);
        });
        const size = await new Promise<{ w: number; h: number }>((resolve) => {
          const img = new Image();
          img.onload = () => resolve({ w: img.naturalWidth, h: img.naturalHeight });
          img.onerror = () => resolve({ w: 300, h: 200 });
          img.src = url;
        });
        // No máximo 480 x 360 pixels, mantendo a proporção.
        const scale = Math.min(1, 480 / size.w, 360 / size.h);
        const obj = await deps.engine.addPicture(
          deps.sheet(),
          col,
          row,
          url.slice(url.indexOf(",") + 1),
          size.w * scale,
          size.h * scale,
        );
        deps.objectAdded(obj);
        deps.status("Imagem inserida");
        await deps.changed();
      } catch (e) {
        deps.status(`Erro ao inserir a imagem: ${e}`);
      }
    });
    input.click();
  }

  async function shape(kind: ShapeName, col: number, row: number) {
    try {
      if (!(await deps.flush())) return;
      const obj = await deps.engine.addShape(deps.sheet(), col, row, kind);
      deps.objectAdded(obj);
      deps.status("Forma inserida");
      await deps.changed();
    } catch (e) {
      deps.status(`Erro ao inserir a forma: ${e}`);
    }
  }

  /** Cores e texto de uma forma. */
  function formatObject(obj: ObjectView) {
    if (obj.kind === "picture") {
      deps.status("Arraste para mover, use o canto para redimensionar e Delete para excluir");
      return;
    }
    const isLine = obj.kind === "line" || obj.kind === "arrow";
    open(
      "Formatar forma",
      (body, error) => {
        const color = (value: string) => {
          const input = el("input");
          input.type = "color";
          input.value = value || "#4472c4";
          return input;
        };
        const labelled = (label: string, input: HTMLElement) => {
          const wrap = el("label", "dlg-field");
          wrap.append(el("span", "", label), input);
          return wrap;
        };
        const fill = color(obj.fill);
        const line = color(obj.line);
        const text = el("textarea", "dlg-note");
        text.rows = 3;
        text.value = obj.text;
        group(body, "Cores", ...(isLine ? [] : [labelled("Preenchimento", fill)]), labelled("Linha", line));
        if (!isLine) group(body, "Texto", text);
        return async () => {
          try {
            await deps.saveObject({ ...obj, fill: isLine ? "" : fill.value, line: line.value, text: isLine ? "" : text.value });
          } catch (e) {
            error(String(e));
            return false;
          }
          return true;
        };
      },
      () => {},
    );
  }

  // -- Atingir meta -----------------------------------------------------------

  function goalSeek(col: number, row: number) {
    const cellName = (c: number, r: number) => deps.rangeText({ col: c, row: r, cols: 1, rows: 1 }).split(":")[0];
    let message = "";
    open(
      "Atingir meta",
      (body, error) => {
        const field = (value: string) => {
          const input = el("input", "dlg-wide");
          input.type = "text";
          input.value = value;
          return input;
        };
        const labelled = (label: string, input: HTMLElement) => {
          const wrap = el("label", "dlg-field");
          wrap.append(el("span", "", label), input);
          return wrap;
        };
        const target = field(cellName(col, row));
        const goal = field("");
        const changing = field("");
        goal.placeholder = "ex.: 1000";
        group(
          body,
          "Procurar um valor",
          labelled("Definir célula (com a fórmula)", target),
          labelled("Para o valor", goal),
          labelled("Alterando a célula", changing),
        );
        return async () => {
          const t = deps.parseRange(target.value);
          const c = deps.parseRange(changing.value);
          const wanted = Number(goal.value.trim().replace(/\./g, "").replace(",", "."));
          if (!t || !c || t.cols * t.rows !== 1 || c.cols * c.rows !== 1) {
            error("Escreva uma célula em cada campo, como B4");
            return false;
          }
          if (goal.value.trim() === "" || !Number.isFinite(wanted)) {
            error("Digite o valor que a célula deve atingir");
            return false;
          }
          if (!(await deps.flush())) return false;
          try {
            const result = await deps.engine.goalSeek(deps.sheet(), [t.col, t.row], wanted, [c.col, c.row]);
            const fmt = (n: number) => new Intl.NumberFormat("pt-BR", { maximumFractionDigits: 6 }).format(n);
            message = result.found
              ? `Meta atingida: ${cellName(c.col, c.row)} = ${fmt(result.value)}`
              : `Sem solução: ${cellName(t.col, t.row)} chegou a ${fmt(result.reached)}; nada foi alterado`;
          } catch (e) {
            error(String(e));
            return false;
          }
          return true;
        };
      },
      async () => {
        deps.status(message);
        await deps.changed();
      },
    );
  }

  // -- Tabela de dados ----------------------------------------------------------

  function dataTable() {
    const range = deps.selection();
    if (range.rows < 2 || range.cols < 2) {
      deps.status("Selecione a tabela inteira (fórmula, valores e espaço dos resultados)");
      return;
    }
    let done: Range | null = null;
    open(
      "Tabela de dados",
      (body, error) => {
        const field = () => {
          const input = el("input", "dlg-wide");
          input.type = "text";
          return input;
        };
        const labelled = (label: string, input: HTMLElement) => {
          const wrap = el("label", "dlg-field");
          wrap.append(el("span", "", label), input);
          return wrap;
        };
        const rowCell = field();
        const colCell = field();
        const hint = el("p", "dlg-hint", "A fórmula fica no canto (ou na primeira linha/coluna, se só houver uma entrada). Os resultados entram como valores.");
        group(body, "Células de entrada", labelled("Célula de entrada da linha", rowCell), labelled("Célula de entrada da coluna", colCell), hint);
        return async () => {
          const parse = (text: string) => {
            if (text.trim() === "") return null;
            const r = deps.parseRange(text);
            return r && r.cols * r.rows === 1 ? ([r.col, r.row] as [number, number]) : undefined;
          };
          const rowIn = parse(rowCell.value);
          const colIn = parse(colCell.value);
          if (rowIn === undefined || colIn === undefined) {
            error("Escreva uma célula, como B1");
            return false;
          }
          if (!rowIn && !colIn) {
            error("Informe pelo menos uma célula de entrada");
            return false;
          }
          if (!(await deps.flush())) return false;
          try {
            done = await deps.engine.dataTable(deps.sheet(), range, rowIn, colIn);
          } catch (e) {
            error(String(e));
            return false;
          }
          return true;
        };
      },
      async () => {
        if (!done) return;
        deps.status("Tabela de dados calculada");
        await deps.changed();
      },
    );
  }

  // -- Cenários ---------------------------------------------------------------

  async function scenarios() {
    const sheet = deps.sheet();
    let list = await deps.engine.scenarios(sheet);
    let applied = "";
    open(
      "Gerenciador de cenários",
      (body, error) => {
        const id = `sc${counter++}`;
        const box = el("div", "dlg-columns");
        let fields: Field[] = [];
        const render = () => {
          box.replaceChildren();
          fields = list.map((s, i) => choice(id, "radio", `${s.name} (${s.cells.length} células${s.comment ? ` — ${s.comment}` : ""})`, s.name, i === 0));
          if (fields.length === 0) box.append(el("p", "dlg-hint", "Nenhum cenário. Selecione as células variáveis, dê um nome e guarde."));
          for (const f of fields) box.append(rowOf(f));
        };
        render();
        group(body, "Cenários", box);

        const chosen = () => fields.find((f) => f.input.checked)?.input.value;
        const cellName = (c: number, r: number) => deps.rangeText({ col: c, row: r, cols: 1, rows: 1 }).split(":")[0];
        const nameField = el("input", "dlg-wide");
        nameField.type = "text";
        nameField.placeholder = "Nome do novo cenário";
        const add = el("button", "", "Guardar seleção");
        add.type = "button";
        add.addEventListener("click", () => {
          const sel = deps.selection();
          const name = nameField.value;
          const cells: [number, number][] = [];
          for (let r = sel.row; r < sel.row + sel.rows; r++) for (let c = sel.col; c < sel.col + sel.cols; c++) cells.push([c, r]);
          void (async () => {
            try {
              await deps.flush();
              await deps.engine.saveScenario(sheet, name, cells, `${cellName(sel.col, sel.row)}${cells.length > 1 ? `:${cellName(sel.col + sel.cols - 1, sel.row + sel.rows - 1)}` : ""}`);
              list = await deps.engine.scenarios(sheet);
              render();
              nameField.value = "";
              error("");
            } catch (e) {
              error(String(e));
            }
          })();
        });
        const remove = el("button", "", "Excluir");
        remove.type = "button";
        remove.addEventListener("click", () => {
          const name = chosen();
          if (!name) return;
          void (async () => {
            try {
              await deps.engine.deleteScenario(sheet, name);
              list = await deps.engine.scenarios(sheet);
              render();
            } catch (e) {
              error(String(e));
            }
          })();
        });
        const bar = el("div", "dlg-foot");
        bar.append(add, remove);
        body.append(nameField, bar, el("p", "dlg-hint", "\"Guardar seleção\" grava os valores de agora das células selecionadas com esse nome. OK mostra o cenário escolhido."));
        return async () => {
          const name = chosen();
          if (!name) return true;
          if (!(await deps.flush())) return false;
          try {
            const n = await deps.engine.applyScenario(sheet, name);
            applied = `Cenário "${name}" aplicado (${n} células)`;
          } catch (e) {
            error(String(e));
            return false;
          }
          return true;
        };
      },
      async () => {
        if (!applied) return;
        deps.status(applied);
        await deps.changed();
      },
    );
  }

  return { scenarios, dataTable, goalSeek, pasteSpecial, textToColumns, removeDuplicates, goToSpecial, hyperlink, note, deleteNote, sparkline, clearSparklines, picture, shape, formatObject };
}
