import { CHART_HANDLE, type Box } from "./chart-draw";
import type { Engine, ObjectEdit, ObjectView, ShapeName } from "./engine";

interface Cell {
  col: number;
  row: number;
}

interface Deps {
  engine: Engine;
  sheet: () => number;
  /** Retângulo do objeto na tela, ou `null` se o canto dele não está visível. */
  boxOf: (obj: ObjectView) => Box | null;
  cellAt: (px: number, py: number) => Cell;
  maxCol: number;
  maxRow: number;
  redraw: () => void;
  /** Depois de gravar: marca como alterado e refaz a tela. */
  changed: () => Promise<void>;
  status: (text: string) => void;
}

const ACCENT = "#4F46E5";

/** Imagens e formas sobre a planilha: desenho, seleção, mover e redimensionar. */
export function setupObjects(deps: Deps) {
  let list: ObjectView[] = [];
  const images = new Map<number, HTMLImageElement | null>();
  let selected: number | null = null;
  let drag: { id: number; mode: "move" | "resize"; grab: Cell; origin: ObjectView; moved: boolean } | null = null;

  const clamp = (n: number, max: number) => Math.max(0, Math.min(n, max));

  function load(next: ObjectView[]) {
    list = next;
    if (selected !== null && !list.some((o) => o.id === selected)) selected = null;
    for (const obj of list) {
      if (obj.kind === "picture" && !images.has(obj.id)) {
        images.set(obj.id, null);
        deps.engine
          .objectImage(obj.id)
          .then((url) => {
            const img = new Image();
            img.onload = () => {
              images.set(obj.id, img);
              deps.redraw();
            };
            img.src = url;
          })
          .catch(() => images.delete(obj.id));
      }
    }
  }

  function draw(ctx: CanvasRenderingContext2D) {
    for (const obj of list) {
      const box = deps.boxOf(obj);
      if (!box) continue;
      ctx.save();
      if (obj.kind === "picture") {
        const img = images.get(obj.id);
        if (img) ctx.drawImage(img, box.left, box.top, box.width, box.height);
        else {
          ctx.fillStyle = "#eee";
          ctx.fillRect(box.left, box.top, box.width, box.height);
        }
      } else {
        drawShape(ctx, obj, box);
      }
      if (obj.id === selected) {
        ctx.strokeStyle = ACCENT;
        ctx.lineWidth = 1.5;
        ctx.setLineDash([4, 3]);
        ctx.strokeRect(box.left, box.top, box.width, box.height);
        ctx.setLineDash([]);
        ctx.fillStyle = ACCENT;
        ctx.fillRect(box.left + box.width - CHART_HANDLE, box.top + box.height - CHART_HANDLE, CHART_HANDLE, CHART_HANDLE);
      }
      ctx.restore();
    }
  }

  function drawShape(ctx: CanvasRenderingContext2D, obj: ObjectView, box: Box) {
    const { left, top, width, height } = box;
    ctx.lineWidth = 1.5;
    ctx.strokeStyle = obj.line;
    ctx.fillStyle = obj.fill || "transparent";
    ctx.beginPath();
    if (obj.kind === "line" || obj.kind === "arrow") {
      ctx.lineWidth = 2;
      ctx.moveTo(left, top);
      ctx.lineTo(left + width, top + height);
      ctx.stroke();
      if (obj.kind === "arrow") {
        const angle = Math.atan2(height, width);
        const size = 10;
        const x = left + width;
        const y = top + height;
        ctx.fillStyle = obj.line;
        ctx.beginPath();
        ctx.moveTo(x, y);
        ctx.lineTo(x - size * Math.cos(angle - 0.4), y - size * Math.sin(angle - 0.4));
        ctx.lineTo(x - size * Math.cos(angle + 0.4), y - size * Math.sin(angle + 0.4));
        ctx.closePath();
        ctx.fill();
      }
      return;
    }
    if (obj.kind === "ellipse") ctx.ellipse(left + width / 2, top + height / 2, width / 2, height / 2, 0, 0, Math.PI * 2);
    else if (obj.kind === "triangle") {
      ctx.moveTo(left + width / 2, top);
      ctx.lineTo(left + width, top + height);
      ctx.lineTo(left, top + height);
      ctx.closePath();
    } else if (obj.kind === "rounded") ctx.roundRect(left, top, width, height, Math.min(14, width / 4, height / 4));
    else ctx.rect(left, top, width, height);
    ctx.fill();
    ctx.stroke();
    if (obj.text) {
      ctx.fillStyle = "#ffffff";
      ctx.font = "13px Inter, system-ui, sans-serif";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      const lines = obj.text.split("\n");
      lines.forEach((line, i) => ctx.fillText(line, left + width / 2, top + height / 2 + (i - (lines.length - 1) / 2) * 16, width - 8));
    }
  }

  function hit(px: number, py: number): ObjectView | null {
    for (const obj of [...list].reverse()) {
      const box = deps.boxOf(obj);
      if (box && px >= box.left && px <= box.left + box.width && py >= box.top && py <= box.top + box.height) return obj;
    }
    return null;
  }

  function onHandle(obj: ObjectView, px: number, py: number): boolean {
    const box = deps.boxOf(obj);
    return box !== null && px >= box.left + box.width - CHART_HANDLE - 3 && py >= box.top + box.height - CHART_HANDLE - 3;
  }

  /** Começa a mover ou redimensionar o objeto sob o mouse. `true` se havia um. */
  function pointerDown(px: number, py: number): boolean {
    const obj = hit(px, py);
    if (!obj) {
      if (selected !== null) {
        selected = null;
        deps.redraw();
      }
      return false;
    }
    const resize = obj.id === selected && onHandle(obj, px, py);
    selected = obj.id;
    drag = { id: obj.id, mode: resize ? "resize" : "move", grab: deps.cellAt(px, py), origin: { ...obj }, moved: false };
    deps.redraw();
    return true;
  }

  function pointerMove(px: number, py: number) {
    const obj = drag && list.find((o) => o.id === drag!.id);
    if (!drag || !obj) return;
    const cell = deps.cellAt(px, py);
    const { origin } = drag;
    if (drag.mode === "move") {
      const cols = origin.toCol - origin.fromCol;
      const rows = origin.toRow - origin.fromRow;
      obj.fromCol = clamp(origin.fromCol + cell.col - drag.grab.col, deps.maxCol - 1 - cols);
      obj.fromRow = clamp(origin.fromRow + cell.row - drag.grab.row, deps.maxRow - 1 - rows);
      obj.toCol = obj.fromCol + cols;
      obj.toRow = obj.fromRow + rows;
    } else {
      obj.toCol = Math.max(cell.col, origin.fromCol);
      obj.toRow = Math.max(cell.row, origin.fromRow);
    }
    drag.moved = true;
    deps.redraw();
  }

  async function save(obj: ObjectView) {
    try {
      await deps.engine.updateObject(edit(obj));
      deps.status("Pronto");
    } catch (error) {
      deps.status(`Erro ao alterar o objeto: ${error}`);
    }
    await deps.changed();
  }

  const edit = (o: ObjectView): ObjectEdit => ({
    id: o.id,
    fromCol: o.fromCol,
    fromRow: o.fromRow,
    toCol: o.toCol,
    toRow: o.toRow,
    fill: o.fill,
    line: o.line,
    text: o.text,
  });

  function pointerUp() {
    const current = drag;
    drag = null;
    if (!current?.moved) return;
    const obj = list.find((o) => o.id === current.id);
    if (obj) void save(obj);
  }

  async function remove() {
    if (selected === null) return;
    try {
      await deps.engine.deleteObject(selected);
      selected = null;
      deps.status("Objeto excluído");
    } catch (error) {
      deps.status(String(error));
    }
    await deps.changed();
  }

  return {
    load,
    draw,
    hit,
    pointerDown,
    pointerMove,
    pointerUp,
    remove,
    save,
    isDragging: () => drag !== null,
    selected: () => (selected === null ? null : (list.find((o) => o.id === selected) ?? null)),
    select: (id: number | null) => {
      selected = id;
      deps.redraw();
    },
    cursor: (px: number, py: number): string | null => {
      const obj = hit(px, py);
      if (!obj) return null;
      return obj.id === selected && onHandle(obj, px, py) ? "nwse-resize" : "move";
    },
  };
}

export type { ShapeName };
