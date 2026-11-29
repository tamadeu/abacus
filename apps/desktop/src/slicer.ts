import type { Engine, Pivot, PivotField } from "./engine";

interface Deps {
  engine: Engine;
  /** Onde os painéis flutuam. */
  host: HTMLElement;
  /** Grava uma tabela com as segmentações novas e redesenha. */
  changed: (pivot: Pivot) => Promise<void>;
  status: (text: string) => void;
}

const WIDTH = 188;

/** O campo da segmentação, com o agrupamento que ele tem nas linhas ou colunas. */
function fieldOf(pivot: Pivot, name: string): PivotField {
  const used = pivot.rows.concat(pivot.cols).find((f) => f.name === name);
  return used ?? { name, group: "none", step: 10, sort: "labelAsc", sortValue: 0, top: null };
}

/** Painéis de segmentação de dados: botões de itens que filtram a tabela dinâmica. */
export function setupSlicers(deps: Deps) {
  const { engine, host } = deps;
  const layer = document.createElement("div");
  layer.id = "slicers";
  host.append(layer);
  /** Onde o usuário deixou cada painel (só na tela; não vai para o arquivo). */
  const placed = new Map<string, { left: number; top: number }>();
  let generation = 0;

  async function render(pivots: Pivot[]) {
    const mine = ++generation;
    const cards: HTMLElement[] = [];
    let index = 0;
    for (const pivot of pivots) {
      for (const slicer of pivot.slicers ?? []) {
        let items: string[];
        try {
          items = await engine.pivotItems(pivot.sourceSheet, pivot.source, fieldOf(pivot, slicer.field));
        } catch {
          items = [];
        }
        if (mine !== generation) return;
        cards.push(card(pivot, slicer.field, slicer.hidden, items, index++));
      }
    }
    layer.replaceChildren(...cards);
  }

  function card(pivot: Pivot, field: string, hidden: string[], items: string[], index: number): HTMLElement {
    const id = `${pivot.id}|${field}`;
    const box = document.createElement("section");
    box.className = "slicer";
    const spot = placed.get(id) ?? {
      left: Math.max(8, host.clientWidth - WIDTH - 24 - index * (WIDTH + 12)),
      top: 36,
    };
    box.style.left = `${spot.left}px`;
    box.style.top = `${spot.top}px`;

    const head = document.createElement("header");
    const title = document.createElement("span");
    title.textContent = field;
    const clear = document.createElement("button");
    clear.type = "button";
    clear.title = "Limpar filtro";
    clear.textContent = "⨯";
    clear.disabled = hidden.length === 0;
    const close = document.createElement("button");
    close.type = "button";
    close.title = "Remover a segmentação";
    close.textContent = "×";
    head.append(title, clear, close);

    const list = document.createElement("div");
    list.className = "slicer-items";
    for (const item of items) {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = item === "" ? "(vazio)" : item;
      const on = !hidden.includes(item);
      button.className = on ? "on" : "";
      button.setAttribute("aria-pressed", String(on));
      button.addEventListener("click", (event) => {
        let next: string[];
        if (event.ctrlKey || event.metaKey || event.shiftKey) {
          next = on ? [...hidden, item] : hidden.filter((h) => h !== item);
        } else {
          // Só esse item; de novo, volta a mostrar todos.
          const onlyThis = on && items.every((other) => other === item || hidden.includes(other));
          next = onlyThis ? [] : items.filter((other) => other !== item);
        }
        void save(pivot, field, (slicer) => ({ ...slicer, hidden: next }));
      });
      list.append(button);
    }
    clear.addEventListener("click", () => void save(pivot, field, (slicer) => ({ ...slicer, hidden: [] })));
    close.addEventListener("click", () => void save(pivot, field, () => null));

    // Arrastar pelo título.
    head.addEventListener("pointerdown", (event) => {
      if ((event.target as HTMLElement).closest("button")) return;
      event.preventDefault();
      const grab = { x: event.clientX - box.offsetLeft, y: event.clientY - box.offsetTop };
      const move = (e: PointerEvent) => {
        const left = Math.max(0, Math.min(e.clientX - grab.x, host.clientWidth - 60));
        const top = Math.max(0, Math.min(e.clientY - grab.y, host.clientHeight - 30));
        box.style.left = `${left}px`;
        box.style.top = `${top}px`;
        placed.set(id, { left, top });
      };
      const stop = () => {
        window.removeEventListener("pointermove", move);
        window.removeEventListener("pointerup", stop);
      };
      window.addEventListener("pointermove", move);
      window.addEventListener("pointerup", stop);
    });

    box.append(head, list);
    return box;
  }

  async function save(
    pivot: Pivot,
    field: string,
    change: (slicer: { field: string; hidden: string[] }) => { field: string; hidden: string[] } | null,
  ) {
    const slicers = (pivot.slicers ?? [])
      .map((slicer) => (slicer.field === field ? change(slicer) : slicer))
      .filter((slicer): slicer is { field: string; hidden: string[] } => slicer !== null);
    try {
      await deps.changed({ ...pivot, slicers });
    } catch (error) {
      deps.status(`Erro na segmentação: ${error}`);
    }
  }

  return { render };
}
