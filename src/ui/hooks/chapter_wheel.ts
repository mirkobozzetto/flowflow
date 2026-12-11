// The chapter wheel the reading pill opens into (webview only).
//
// The pill (#<barId> [data-pill]) grows into the glass panel (#<panelId>)
// and folds back into it. Inside, the list turns like a wheel: the row under
// the fixed lens in its middle is the chosen one ([data-focus]). The rail
// beside it keeps its bead on that row, the panel's header names its
// chapter, and the note behind scrolls to it. The finger turns the list
// wherever it lands; let go, the list keeps its momentum, then settles a
// row exactly under the lens; a finger on a gliding list stops it; only a
// clean tap picks a row. Held, the rail turns the list to the slot under
// the finger. Rows carry data-n: -1 the note's top, -2 its end, else the
// chapter's number.
//
// Rust hears "tick" (a row reached the lens), "down" (a finger on the
// rail), {pick: n | null} (a row tapped, or the panel closed) and "done"
// (folded back into the pill: unmount it).
//
// Source of truth: this .ts; `make js` -> .js, filled by build_chapter_wheel.

// A module, for the top-level await below; bun emits no export for it.
export {};

const CFG = {
  panelId: "__PANEL__",
  barId: "__BAR__",
  chapter: "__CHAPTER__",
};
const TOP = -1;
const END = -2;
// The panel's height, and what its header (h-11 and a hairline) and the
// padding around the list take from it, as wheel.rs draws them.
const PANEL_PX = 446;
const HEAD_PX = 45;
const BODY_PAD_PX = 14;
// Half the note's top and end rows: the room they need to reach the lens.
const EDGE_HALF_PX = 22;
// The panel overhangs the pill on each side and stays clear of the composer.
const SIDE_PX = 8;
const BOTTOM_PX = 104;
const PILL_RADIUS_PX = 22;
const PANEL_RADIUS_PX = 28;
// The fold back into the pill (tailwind.css, .chapter-wheel).
const FOLD_MS = 380;
// Past this the finger drags; short of it, a lift is a tap.
const TAP_PX = 6;
// How far the momentum carries the list: its speed at the lift times this,
// the speed read over the last moves.
const FLING_MS = 220;
const VELOCITY_MS = 90;
// The list settles once it has been still this long.
const IDLE_MS = 140;
// A list that scrolled this recently is still gliding.
const GLIDING_MS = 80;
const SETTLE_MIN_MS = 240;
const SETTLE_MAX_MS = 520;
const SETTLE_MS_PER_PX = 0.5;
// A wheel nudge past this moves one chapter on.
const NUDGE_PX = 6;
const BEAD_HALF_PX = 13;
// chapter_scroll.ts tucks a heading this far under the bar on a jump.
const LEAD_PX = 4;

type Box = { x: number; y: number; w: number; h: number };
type Parts = Record<
  | "panel"
  | "scrim"
  | "bar"
  | "pill"
  | "note"
  | "list"
  | "box"
  | "lens"
  | "rail"
  | "bead"
  | "bubble"
  | "body",
  HTMLElement
>;

function find(): Parts | null {
  const panel = document.getElementById(CFG.panelId);
  const bar = document.getElementById(CFG.barId);
  const part = (k: string) =>
    panel?.querySelector<HTMLElement>(`[data-wheel="${k}"]`) ?? null;
  const found = {
    panel,
    bar,
    scrim: document.getElementById(`${CFG.panelId}-scrim`),
    pill: bar?.querySelector<HTMLElement>("[data-pill]") ?? null,
    note: document.querySelector<HTMLElement>(".note-scroll"),
    list: part("list"),
    box: part("box"),
    lens: part("lens"),
    rail: part("rail"),
    bead: part("bead"),
    bubble: part("bubble"),
    body: part("body"),
  };
  return Object.values(found).every(Boolean) ? (found as Parts) : null;
}

function start(): boolean {
  const parts = find();
  if (!parts) return false;
  const { panel, scrim, bar, pill, note, list, box, lens, rail, bead } = parts;
  const { bubble, body } = parts;

  const rows = () => Array.from(list.querySelectorAll<HTMLElement>("[data-n]"));
  const rowOf = (n: number) =>
    list.querySelector<HTMLElement>(`[data-n="${n}"]`);
  const slots = () =>
    Array.from(rail.querySelectorAll<HTMLElement>("[data-slot]"));
  const num = (el: HTMLElement) => Number(el.dataset.n);
  const clamp = (v: number, lo: number, hi: number) =>
    Math.max(lo, Math.min(hi, v));
  const rowAt = (t: EventTarget | null) =>
    ((t as HTMLElement | null)?.closest?.("[data-n]") ?? null) as
      | HTMLElement
      | null;

  let focus: number | null = null;
  let railing = false;
  let folding = false;
  // The slot a finger just landed on: "down" already gave its tap.
  let quiet: number | null = null;
  let idle: ReturnType<typeof setTimeout> | undefined;
  let glide = 0;
  // The settle under way, and the last wheel event: the list is moving.
  let settling: number | null = null;
  let wheeled = Number.NEGATIVE_INFINITY;
  let wheel: { from: number | null; sum: number } | null = null;
  let drag: {
    y0: number;
    top0: number;
    moved: boolean;
    row: HTMLElement | null;
    hist: [number, number][];
  } | null = null;

  function place(b: Box, radius: number): void {
    Object.assign(panel.style, {
      left: `${b.x}px`,
      top: `${b.y}px`,
      width: `${b.w}px`,
      height: `${b.h}px`,
      borderRadius: `${radius}px`,
    });
  }
  function pillBox(): Box {
    const r = pill.getBoundingClientRect();
    return { x: r.left, y: r.top, w: r.width, h: r.height };
  }
  function text(root: HTMLElement, sel: string, value: string): void {
    const el = root.querySelector(sel);
    if (el) el.textContent = value;
  }

  // The list's scroll that puts a row exactly under the lens.
  const topFor = (el: HTMLElement) =>
    el.offsetTop + el.offsetHeight / 2 - list.clientHeight / 2;
  function middleRow(at = list.scrollTop): HTMLElement | null {
    const mid = at + list.clientHeight / 2;
    let best: HTMLElement | null = null;
    let gap = Number.POSITIVE_INFINITY;
    for (const r of rows()) {
      const d = Math.abs(r.offsetTop + r.offsetHeight / 2 - mid);
      if (d < gap) {
        gap = d;
        best = r;
      }
    }
    return best;
  }
  function slotY(n: number): number {
    const s = rail.querySelector<HTMLElement>(`[data-slot="${n}"]`);
    return s ? s.offsetTop + s.offsetHeight / 2 : 0;
  }

  // The header names the chapter the note lands on: its first one for the
  // note's top, its last for the end.
  function head(n: number): void {
    const chapters = rows().filter((r) => num(r) >= 0);
    const k = n === TOP ? 0 : n === END ? chapters.length - 1 : n;
    const r = chapters[k];
    if (!r) return;
    text(panel, '[data-head="clock"]', r.dataset.clock ?? "");
    text(panel, '[data-head="title"]', r.dataset.title ?? "");
    text(panel, '[data-head="count"]', `${k + 1}/${chapters.length}`);
  }
  // The note behind lands where a jump from the pill puts it: the chapter's
  // heading tucked under the bar.
  function jumpNote(n: number): void {
    if (n === TOP) {
      note.scrollTop = 0;
      return;
    }
    if (n === END) {
      note.scrollTop = note.scrollHeight - note.clientHeight;
      return;
    }
    const h = note.querySelector<HTMLElement>(`[data-chapter="${n}"]`);
    if (!h) return;
    note.scrollTop +=
      h.getBoundingClientRect().top -
      note.getBoundingClientRect().top -
      bar.offsetHeight +
      LEAD_PX;
  }
  function showBubble(n: number): void {
    const r = rowOf(n);
    if (!r) return;
    text(bubble, '[data-bubble="n"]', n >= 0 ? `${CFG.chapter} ${n + 1}` : "");
    text(bubble, '[data-bubble="clock"]', r.dataset.clock ?? "");
    text(bubble, '[data-bubble="title"]', r.dataset.title ?? "");
    const y = rail.offsetTop + slotY(n) - bubble.offsetHeight / 2;
    bubble.style.top = `${clamp(y, 0, body.offsetHeight - bubble.offsetHeight)}px`;
  }

  function setFocus(el: HTMLElement, felt: boolean): void {
    const n = num(el);
    focus = n;
    for (const r of rows()) r.toggleAttribute("data-focus", r === el);
    lens.style.height = `${el.offsetHeight}px`;
    for (const s of slots()) {
      s.toggleAttribute("data-ink", Number(s.dataset.slot) === n);
    }
    if (railing) showBubble(n);
    else bead.style.top = `${slotY(n)}px`;
    head(n);
    jumpNote(n);
    if (felt && quiet !== n) dioxus.send("tick");
    quiet = null;
  }

  // Comes to rest with a row exactly under the lens, frame by frame, so a
  // finger or the wheel stops it at once.
  function settle(n: number): void {
    const el = rowOf(n);
    if (!el || folding) return;
    const from = list.scrollTop;
    const to = topFor(el);
    const my = ++glide;
    if (Math.abs(to - from) <= 1) {
      list.scrollTop = to;
      return;
    }
    const t0 = performance.now();
    const ms = Math.min(
      SETTLE_MAX_MS,
      SETTLE_MIN_MS + Math.abs(to - from) * SETTLE_MS_PER_PX,
    );
    settling = my;
    const step = (now: number) => {
      if (glide !== my) {
        if (settling === my) settling = null;
        return;
      }
      const k = clamp((now - t0) / ms, 0, 1);
      list.scrollTop = k < 1 ? from + (to - from) * (1 - (1 - k) ** 3) : to;
      if (k < 1) requestAnimationFrame(step);
      else settling = null;
    };
    requestAnimationFrame(step);
  }
  // At rest the nearest row comes under the lens; a small wheel nudge that
  // left the same row still moves one chapter on, never back.
  function rest(): void {
    if (focus === null) return;
    let n = focus;
    if (wheel && n === wheel.from && Math.abs(wheel.sum) > NUDGE_PX) {
      const order = rows().map(num);
      const i = order.indexOf(n) + Math.sign(wheel.sum);
      n = order[clamp(i, 0, order.length - 1)];
    }
    wheel = null;
    settle(n);
  }
  function arm(): void {
    clearTimeout(idle);
    if (!drag && !railing && !folding) idle = setTimeout(rest, IDLE_MS);
  }

  function open(): void {
    const from = pillBox();
    place(from, PILL_RADIUS_PX);
    pill.style.visibility = "hidden";
    panel.setAttribute("data-shown", "");
    // The panel takes the pill's place before it grows from there.
    void panel.offsetWidth;
    const h = Math.min(PANEL_PX, window.innerHeight - from.y - BOTTOM_PX);
    panel.setAttribute("data-open", "");
    scrim.setAttribute("data-open", "");
    place(
      { x: from.x - SIDE_PX, y: from.y, w: from.w + 2 * SIDE_PX, h },
      PANEL_RADIUS_PX,
    );
    const boxH = h - HEAD_PX - BODY_PAD_PX;
    box.style.height = `${boxH}px`;
    list.style.padding = `${boxH / 2 - EDGE_HALF_PX}px 0`;
    const cur = list.querySelector<HTMLElement>("[data-current]") ?? rowOf(TOP);
    if (!cur) return;
    bead.setAttribute("data-still", "");
    list.scrollTop = topFor(cur);
    setFocus(cur, false);
    void bead.offsetWidth;
    bead.removeAttribute("data-still");
  }
  function fold(n: number | null): void {
    if (folding) return;
    folding = true;
    clearTimeout(idle);
    glide++;
    dioxus.send({ pick: n });
    panel.removeAttribute("data-open");
    scrim.removeAttribute("data-open");
    place(pillBox(), PILL_RADIUS_PX);
    setTimeout(() => {
      pill.style.visibility = "";
      dioxus.send("done");
    }, FOLD_MS);
  }

  // Every scroll lands here: the finger, the wheel, the rail, a settle.
  list.addEventListener(
    "scroll",
    () => {
      const el = middleRow();
      if (el && num(el) !== focus) setFocus(el, true);
      arm();
    },
    { passive: true },
  );
  list.addEventListener(
    "wheel",
    (e) => {
      if (drag || railing || folding) return;
      glide++;
      wheeled = performance.now();
      if (!wheel) wheel = { from: focus, sum: 0 };
      wheel.sum += e.deltaY;
      arm();
    },
    { passive: true },
  );

  // The list: a drag turns it wherever the finger lands, a clean tap picks.
  list.addEventListener("pointerdown", (e) => {
    if (folding) return;
    clearTimeout(idle);
    // A finger on a gliding list stops it: that touch is a grab, not a tap.
    const gliding =
      settling !== null || performance.now() - wheeled < GLIDING_MS;
    glide++;
    wheel = null;
    drag = {
      y0: e.clientY,
      top0: list.scrollTop,
      moved: gliding,
      row: rowAt(e.target),
      hist: [[performance.now(), e.clientY]],
    };
  });
  list.addEventListener("pointermove", (e) => {
    if (!drag) return;
    const dy = e.clientY - drag.y0;
    if (!drag.moved && Math.abs(dy) > TAP_PX) drag.moved = true;
    if (drag.moved) {
      list.setPointerCapture(e.pointerId);
      list.scrollTop = drag.top0 - dy;
    }
    const t = performance.now();
    drag.hist.push([t, e.clientY]);
    while (drag.hist.length > 2 && t - drag.hist[0][0] > VELOCITY_MS) {
      drag.hist.shift();
    }
  });
  function lift(cancelled: boolean): void {
    const d = drag;
    drag = null;
    if (!d) return;
    if (!d.moved) {
      if (!cancelled && d.row) fold(num(d.row));
      else arm();
      return;
    }
    const [t0, y0] = d.hist[0];
    const [t1, y1] = d.hist[d.hist.length - 1];
    const v = t1 > t0 ? (y1 - y0) / (t1 - t0) : 0;
    const el = middleRow(list.scrollTop - v * FLING_MS);
    if (el) settle(num(el));
  }
  list.addEventListener("pointerup", () => lift(false));
  list.addEventListener("pointercancel", () => lift(true));

  // The rail: held, the bead stays under the finger and turns the list.
  function slotAt(y: number): number {
    const r = rail.getBoundingClientRect();
    const ss = slots();
    const i = Math.floor(((y - r.top) / r.height) * ss.length);
    return Number(ss[clamp(i, 0, ss.length - 1)].dataset.slot);
  }
  function railTo(y: number): void {
    const r = rail.getBoundingClientRect();
    const top = clamp(y - r.top, BEAD_HALF_PX, rail.offsetHeight - BEAD_HALF_PX);
    bead.style.top = `${top}px`;
    const el = rowOf(slotAt(y));
    if (el) list.scrollTop = topFor(el);
  }
  rail.addEventListener("pointerdown", (e) => {
    if (folding) return;
    railing = true;
    glide++;
    clearTimeout(idle);
    wheel = null;
    quiet = slotAt(e.clientY);
    rail.setAttribute("data-drag", "");
    bubble.setAttribute("data-on", "");
    showBubble(quiet);
    rail.setPointerCapture(e.pointerId);
    dioxus.send("down");
    railTo(e.clientY);
  });
  rail.addEventListener("pointermove", (e) => {
    if (railing) railTo(e.clientY);
  });
  function letGo(): void {
    if (!railing) return;
    railing = false;
    rail.removeAttribute("data-drag");
    bubble.removeAttribute("data-on");
    if (focus !== null) bead.style.top = `${slotY(focus)}px`;
    arm();
  }
  rail.addEventListener("pointerup", letGo);
  rail.addEventListener("pointercancel", letGo);

  scrim.addEventListener("click", () => fold(null));
  for (const el of panel.querySelectorAll<HTMLElement>('[data-wheel="close"]')) {
    el.addEventListener("click", () => fold(null));
  }

  open();
  return true;
}

// Awaiting keeps this eval alive: Dioxus closes its channel as soon as the
// script returns, and the picks would then go nowhere.
if (start()) {
  for (;;) await dioxus.recv();
}
