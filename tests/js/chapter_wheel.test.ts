// Runs the built wheel script (src/ui/hooks/chapter_wheel.js, filled the way
// build_chapter_wheel fills it) the way Dioxus evaluates it, as an async
// function body given a `dioxus` channel, against a fake DOM laid out like
// the panel wheel.rs renders: the pill, the note behind with its chapter
// headings, the list of rows, the rail and its slots. A fake clock drives
// timers, frames and scroll events, one 16 ms frame at a time.
import { beforeEach, expect, test } from "bun:test";
import { readFileSync } from "node:fs";

const SCRIPT = readFileSync(
  new URL("../../src/ui/hooks/chapter_wheel.js", import.meta.url),
  "utf8",
)
  .replace('"__PANEL__"', '"chapter-wheel"')
  .replace('"__BAR__"', '"reading-bar"')
  .replace('"__CHAPTER__"', '"Chapitre"');
const AsyncFunction = async function () {}.constructor as new (
  ...args: string[]
) => (...args: unknown[]) => Promise<unknown>;

const TOP = -1;
const END = -2;
const CHAPTERS = 8;
const TITLES = Array.from({ length: CHAPTERS }, (_, i) => `Chapitre ${i}`);
const EDGE_H = 44;
const ROW_H = 60;
const PILL = { left: 16, top: 150, width: 358, height: 44 };
const SCREEN_H = 844;
// The panel wheel.rs opens: 446 high, its box under a 45 px header and
// 14 px of padding.
const PANEL_H = 446;
const BOX_H = PANEL_H - 45 - 14;
const SCROLLER_TOP = 100;
const BAR_H = 60;
const NOTE_H = 20000;
const NOTE_VIEW_H = 700;
// Where each chapter heading sits in the note.
const HEADING = (k: number) => 400 + k * 2000;
const RAIL_TOP = 300;
const RAIL_H = 380;
const FOLD_MS = 380;
const FRAME_MS = 16;
const CURRENT = 3;

type Ev = Record<string, unknown>;
type Fn = (e: Ev) => void;

class El {
  attrs = new Map<string, string>();
  dataset: Record<string, string> = {};
  style: Record<string, string> = {};
  on = new Map<string, Fn[]>();
  kids: El[] = [];
  parent: El | null = null;
  textContent = "";
  captured = false;
  offsetWidth = 1;
  getBoundingClientRect: () => Record<string, number> = () => ({});
  constructor(attrs: Record<string, string> = {}) {
    for (const [k, v] of Object.entries(attrs)) this.setAttribute(k, v);
  }
  add(...kids: El[]): this {
    for (const k of kids) {
      k.parent = this;
      this.kids.push(k);
    }
    return this;
  }
  setAttribute(a: string, v = ""): void {
    this.attrs.set(a, v);
    if (a.startsWith("data-")) this.dataset[a.slice(5)] = v;
  }
  removeAttribute(a: string): void {
    this.attrs.delete(a);
    if (a.startsWith("data-")) delete this.dataset[a.slice(5)];
  }
  hasAttribute(a: string): boolean {
    return this.attrs.has(a);
  }
  toggleAttribute(a: string, force?: boolean): boolean {
    const set = force ?? !this.attrs.has(a);
    if (set) this.setAttribute(a);
    else this.removeAttribute(a);
    return set;
  }
  addEventListener(t: string, f: Fn): void {
    this.on.set(t, [...(this.on.get(t) ?? []), f]);
  }
  removeEventListener(t: string, f: Fn): void {
    this.on.set(
      t,
      (this.on.get(t) ?? []).filter((g) => g !== f),
    );
  }
  // Bubbles up to the ancestors, as in the browser.
  fire(t: string, e: Ev = {}): void {
    const ev = { target: this, ...e };
    for (let el: El | null = this; el; el = el.parent) {
      for (const f of el.on.get(t) ?? []) f(ev);
    }
  }
  setPointerCapture(): void {
    this.captured = true;
  }
  matches(sel: string): boolean {
    const m = sel.match(/^\[([\w-]+)(?:="([^"]*)")?\]$/);
    if (!m) return false;
    return this.attrs.has(m[1]) && (m[2] === undefined || this.attrs.get(m[1]) === m[2]);
  }
  all(): El[] {
    return this.kids.flatMap((k) => [k, ...k.all()]);
  }
  querySelectorAll(sel: string): El[] {
    return this.all().filter((e) => e.matches(sel));
  }
  querySelector(sel: string): El | null {
    return this.querySelectorAll(sel)[0] ?? null;
  }
  closest(sel: string): El | null {
    for (let e: El | null = this; e; e = e.parent) if (e.matches(sel)) return e;
    return null;
  }
}

function setup() {
  let now = 0;
  const sent: unknown[] = [];
  let timers: { at: number; f: () => void; id: number }[] = [];
  let frames: FrameRequestCallback[] = [];
  let nextId = 1;

  // The note behind, its sticky bar and the pill in it.
  const pill = new El({ "data-pill": "" });
  pill.getBoundingClientRect = () => ({ ...PILL, bottom: PILL.top + PILL.height });
  const bar = new El({ id: "reading-bar" }).add(pill);
  (bar as El & { offsetHeight: number }).offsetHeight = BAR_H;
  const sc = new El();
  const scroller = sc as El & { scrollTop: number; scrollHeight: number; clientHeight: number };
  scroller.scrollTop = 0;
  scroller.scrollHeight = NOTE_H;
  scroller.clientHeight = NOTE_VIEW_H;
  sc.getBoundingClientRect = () => ({ top: SCROLLER_TOP });
  for (let k = 0; k < CHAPTERS; k++) {
    const h = new El({ "data-chapter": String(k) });
    h.getBoundingClientRect = () => ({ top: SCROLLER_TOP + HEADING(k) - scroller.scrollTop });
    sc.add(h);
  }

  // The panel.
  const panel = new El({ id: "chapter-wheel" });
  const scrim = new El({ id: "chapter-wheel-scrim" });
  const head = new El({ "data-wheel": "close" });
  const headClock = new El({ "data-head": "clock" });
  const headTitle = new El({ "data-head": "title" });
  const headCount = new El({ "data-head": "count" });
  head.add(headClock, headTitle, headCount);
  const box = new El({ "data-wheel": "box" });
  const lens = new El({ "data-wheel": "lens" });
  const list = new El({ "data-wheel": "list" });
  const ns = [TOP, ...Array.from({ length: CHAPTERS }, (_, i) => i), END];
  const rows = ns.map((n) => {
    const r = new El({
      "data-n": String(n),
      "data-title": n === TOP ? "Début de la note" : n === END ? "Fin de la note" : TITLES[n],
      "data-clock": n >= 0 ? `${n * 5}:00` : "",
    });
    if (n === CURRENT) r.setAttribute("data-current");
    return r;
  });
  const height = (n: number) => (n < 0 ? EDGE_H : ROW_H);
  const pad = () => parseFloat(list.style.padding || "0");
  rows.forEach((r, i) => {
    Object.defineProperty(r, "offsetHeight", { get: () => height(ns[i]) });
    Object.defineProperty(r, "offsetTop", {
      get: () => pad() + ns.slice(0, i).reduce((s, n) => s + height(n), 0),
    });
  });
  list.add(...rows);
  const content = () => 2 * pad() + ns.reduce((s, n) => s + height(n), 0);
  let top = 0;
  let scrollQueued = false;
  Object.defineProperty(list, "clientHeight", { get: () => parseFloat(box.style.height || "0") });
  Object.defineProperty(list, "scrollTop", {
    get: () => top,
    set: (v: number) => {
      const max = Math.max(0, content() - parseFloat(box.style.height || "0"));
      const next = Math.min(max, Math.max(0, v));
      if (next !== top) scrollQueued = true;
      top = next;
    },
  });
  box.add(lens, list);
  const bead = new El({ "data-wheel": "bead" });
  const rail = new El({ "data-wheel": "rail" }).add(bead);
  const slot = RAIL_H / ns.length;
  const slots = ns.map((n, i) => {
    const s = new El({ "data-slot": String(n) });
    Object.assign(s, { offsetTop: i * slot, offsetHeight: slot });
    return s;
  });
  rail.add(...slots);
  Object.assign(rail, { offsetTop: 8, offsetHeight: RAIL_H });
  rail.getBoundingClientRect = () => ({ top: RAIL_TOP, height: RAIL_H });
  const bubble = new El({ "data-wheel": "bubble" });
  const bubbleN = new El({ "data-bubble": "n" });
  const bubbleClock = new El({ "data-bubble": "clock" });
  const bubbleTitle = new El({ "data-bubble": "title" });
  bubble.add(bubbleN, bubbleClock, bubbleTitle);
  Object.assign(bubble, { offsetHeight: 60 });
  const body = new El({ "data-wheel": "body" }).add(box, rail, bubble);
  Object.assign(body, { offsetHeight: BOX_H });
  panel.add(head, body);

  const ids: Record<string, El> = {
    "chapter-wheel": panel,
    "chapter-wheel-scrim": scrim,
    "reading-bar": bar,
  };
  const g = globalThis as Record<string, unknown>;
  g.window = { innerHeight: SCREEN_H };
  g.innerHeight = SCREEN_H;
  g.document = {
    getElementById: (id: string) => ids[id] ?? null,
    querySelector: (sel: string) => (sel === ".note-scroll" ? sc : null),
  };
  g.performance = { now: () => now };
  g.setTimeout = (f: () => void, ms = 0) => {
    const id = nextId++;
    timers.push({ at: now + ms, f, id });
    return id;
  };
  g.clearTimeout = (id: number) => {
    timers = timers.filter((t) => t.id !== id);
  };
  g.requestAnimationFrame = (f: FrameRequestCallback) => {
    frames.push(f);
    return frames.length;
  };
  g.cancelAnimationFrame = () => {};

  const dioxus = {
    send: (m: unknown) => sent.push(m),
    recv: () => new Promise(() => {}),
  };
  // One frame: the scroll event of the last change, due timers, then frames.
  const frame = () => {
    now += FRAME_MS;
    if (scrollQueued) {
      scrollQueued = false;
      list.fire("scroll");
    }
    const due = timers.filter((t) => t.at <= now);
    timers = timers.filter((t) => t.at > now);
    for (const t of due) t.f();
    const fs = frames;
    frames = [];
    for (const f of fs) f(now);
  };
  const advance = (ms: number) => {
    for (let t = 0; t < ms; t += FRAME_MS) frame();
  };
  const run = async () => {
    new AsyncFunction("dioxus", SCRIPT)(dioxus);
    await Promise.resolve();
    frame();
  };
  const rowOf = (n: number) => rows[ns.indexOf(n)];
  // A row's scrollTop with it exactly under the lens.
  const centered = (n: number) => {
    const r = rowOf(n) as El & { offsetTop: number; offsetHeight: number };
    return r.offsetTop + r.offsetHeight / 2 - BOX_H / 2;
  };
  const focused = () => {
    const r = rows.find((r) => r.hasAttribute("data-focus"));
    return r ? Number(r.dataset.n) : null;
  };
  const pointer = (y: number, target: El) => ({ clientY: y, pointerId: 1, target });
  const slotY = (n: number) => RAIL_TOP + (ns.indexOf(n) + 0.5) * slot;
  return {
    sent,
    panel,
    scrim,
    head,
    headTitle,
    headCount,
    pill,
    list: list as El & { scrollTop: number },
    rows,
    rail,
    slots,
    bead,
    bubble,
    bubbleTitle,
    lens,
    scroller,
    run,
    frame,
    advance,
    rowOf,
    centered,
    focused,
    pointer,
    slotY,
    ticks: () => sent.filter((m) => m === "tick").length,
  };
}

let env: ReturnType<typeof setup>;
beforeEach(async () => {
  env = setup();
  await env.run();
});

test("the pill grows into the panel, which hides it", () => {
  expect(env.panel.style).toMatchObject({
    left: `${PILL.left - 8}px`,
    top: `${PILL.top}px`,
    width: `${PILL.width + 16}px`,
    height: `${PANEL_H}px`,
  });
  expect(env.panel.hasAttribute("data-open")).toBe(true);
  expect(env.scrim.hasAttribute("data-open")).toBe(true);
  expect(env.pill.style.visibility).toBe("hidden");
});

test("it opens on the current chapter, under the lens, without a tick", () => {
  expect(env.focused()).toBe(CURRENT);
  expect(env.list.scrollTop).toBe(env.centered(CURRENT));
  expect(env.lens.style.height).toBe(`${ROW_H}px`);
  expect(env.headTitle.textContent).toBe(TITLES[CURRENT]);
  expect(env.slots[CURRENT + 1].hasAttribute("data-ink")).toBe(true);
  expect(env.ticks()).toBe(0);
});

test("the start and the end of the note reach the lens", () => {
  env.list.scrollTop = 0;
  env.frame();
  expect(env.focused()).toBe(TOP);
  expect(env.list.scrollTop).toBe(env.centered(TOP));
  env.list.scrollTop = 1e6;
  env.frame();
  expect(env.focused()).toBe(END);
  expect(env.list.scrollTop).toBe(env.centered(END));
});

test("turning the list ticks once per chapter, the rail, header and note follow", () => {
  env.list.scrollTop = env.centered(CURRENT + 1);
  env.frame();
  expect(env.focused()).toBe(CURRENT + 1);
  expect(env.ticks()).toBe(1);
  expect(env.slots[CURRENT + 2].hasAttribute("data-ink")).toBe(true);
  expect(env.slots[CURRENT + 1].hasAttribute("data-ink")).toBe(false);
  expect(env.headTitle.textContent).toBe(TITLES[CURRENT + 1]);
  expect(env.headCount.textContent).toBe(`${CURRENT + 2}/${CHAPTERS}`);
  expect(env.scroller.scrollTop).toBe(HEADING(CURRENT + 1) - BAR_H + 4);
});

for (const [where, n] of [
  ["above the lens", CURRENT - 2],
  ["under the lens", CURRENT],
  ["below the lens", CURRENT + 2],
] as const) {
  test(`grabbed on a row ${where}, the list follows the finger`, () => {
    const start = env.list.scrollTop;
    const row = env.rowOf(n);
    row.fire("pointerdown", env.pointer(500, row));
    for (let dy = 10; dy <= 100; dy += 10) {
      env.list.fire("pointermove", env.pointer(500 - dy, row));
      expect(env.list.scrollTop).toBe(start + dy);
      env.frame();
    }
  });
}

test("grabbed in a blank, the list follows the finger the same way", () => {
  const start = env.list.scrollTop;
  env.list.fire("pointerdown", env.pointer(400, env.list as El));
  env.list.fire("pointermove", env.pointer(470, env.list as El));
  expect(env.list.scrollTop).toBe(start - 70);
});

test("a clean tap goes to the row under the finger and folds the panel", () => {
  const row = env.rowOf(CURRENT + 2);
  row.fire("pointerdown", env.pointer(500, row));
  env.list.fire("pointermove", env.pointer(503, row));
  env.list.fire("pointerup", env.pointer(503, row));
  expect(env.sent).toContainEqual({ pick: CURRENT + 2 });
  expect(env.panel.hasAttribute("data-open")).toBe(false);
  expect(env.sent).not.toContain("done");
  env.advance(FOLD_MS + FRAME_MS);
  expect(env.sent).toContain("done");
  expect(env.pill.style.visibility).toBe("");
});

test("a drag is never a tap", () => {
  const row = env.rowOf(CURRENT + 2);
  row.fire("pointerdown", env.pointer(500, row));
  env.list.fire("pointermove", env.pointer(480, row));
  env.list.fire("pointerup", env.pointer(480, row));
  expect(env.sent.some((m) => typeof m === "object")).toBe(false);
});

test("let go, the list keeps its momentum then settles a row under the lens", () => {
  const row = env.rowOf(CURRENT);
  let y = 600;
  row.fire("pointerdown", env.pointer(y, row));
  for (let i = 0; i < 6; i++) {
    env.frame();
    y -= 30;
    env.list.fire("pointermove", env.pointer(y, row));
  }
  const released = env.list.scrollTop;
  env.list.fire("pointerup", env.pointer(y, row));
  env.advance(900);
  const n = env.focused() as number;
  expect(env.list.scrollTop).toBe(env.centered(n));
  expect(env.list.scrollTop).toBeGreaterThan(released + ROW_H);
});

test("a finger on a gliding list stops it, and does not pick", () => {
  const row = env.rowOf(CURRENT);
  let y = 600;
  row.fire("pointerdown", env.pointer(y, row));
  for (let i = 0; i < 6; i++) {
    env.frame();
    y -= 30;
    env.list.fire("pointermove", env.pointer(y, row));
  }
  env.list.fire("pointerup", env.pointer(y, row));
  env.advance(3 * FRAME_MS);
  const held = env.rowOf(CURRENT + 1);
  held.fire("pointerdown", env.pointer(400, held));
  const stopped = env.list.scrollTop;
  env.advance(300);
  expect(env.list.scrollTop).toBe(stopped);
  env.list.fire("pointerup", env.pointer(400, held));
  expect(env.sent.some((m) => typeof m === "object")).toBe(false);
});

test("a small wheel nudge moves one chapter on, never back", () => {
  for (let i = 0; i < 3; i++) {
    const before = env.focused() as number;
    env.list.fire("wheel", { deltaY: 18 });
    env.list.scrollTop = env.list.scrollTop + 18;
    env.advance(700);
    expect(env.focused()).toBe(before + 1);
    expect(env.list.scrollTop).toBe(env.centered(before + 1));
  }
});

test("held, the rail turns the list to the slot under the finger", () => {
  env.rail.fire("pointerdown", env.pointer(env.slotY(6), env.rail));
  expect(env.sent).toContain("down");
  env.frame();
  expect(env.focused()).toBe(6);
  expect(env.list.scrollTop).toBe(env.centered(6));
  expect(env.bubble.hasAttribute("data-on")).toBe(true);
  expect(env.bubbleTitle.textContent).toBe(TITLES[6]);
  env.rail.fire("pointermove", env.pointer(env.slotY(END), env.rail));
  env.frame();
  expect(env.focused()).toBe(END);
  expect(env.bubbleTitle.textContent).toBe("Fin de la note");
  env.rail.fire("pointerup", env.pointer(env.slotY(END), env.rail));
  expect(env.bubble.hasAttribute("data-on")).toBe(false);
  const s = env.slots[env.slots.length - 1] as El & { offsetTop: number; offsetHeight: number };
  expect(env.bead.style.top).toBe(`${s.offsetTop + s.offsetHeight / 2}px`);
});

test("the dimmed note behind, or the header, folds the panel without a pick", () => {
  env.scrim.fire("click");
  expect(env.sent).toContainEqual({ pick: null });
  env.head.fire("click");
  expect(env.sent.filter((m) => typeof m === "object")).toHaveLength(1);
  env.advance(FOLD_MS + FRAME_MS);
  expect(env.sent).toContain("done");
});
