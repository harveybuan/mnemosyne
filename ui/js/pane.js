// The reading pane: one star, its words, and what it is connected to.
import { PROJECT, WORDS, PLURALS, colourOf } from "./kinds.js";
import { ago, dot, element, prose } from "./text.js";

export function createPane(root, { invoke, open, close, show }) {
  let asked = 0;

  function render(star, scroll) {
    const kinds = new Map();
    for (const item of star.connected) kinds.set(item.kind, [...(kinds.get(item.kind) ?? []), item]);
    const connected = [...kinds].map(([kind, items]) =>
      element("div", {},
        element("div", { className: "group" }, `${PLURALS[kind]}${star.more[kind] ? ` (${items.length} of ${items.length + star.more[kind]})` : ""}`),
        ...items.map((item) =>
          element("button", { className: "link", onclick: () => open(item.id), title: item.label },
            dot(colourOf(item.kind)), element("span", { className: "name" }, item.label)))));
    const actions = element("div", { className: "actions" });
    if (star.kind === PROJECT) actions.append(element("button", { onclick: () => show({ kind: "project", name: star.title }) }, "Step inside"));
    actions.append("Local graph",
      ...[1, 2, 3].map((depth) =>
        element("button", { onclick: () => show({ kind: "local", id: star.id, depth }), "aria-label": `Local graph, ${depth} step${depth > 1 ? "s" : ""}` }, String(depth))));
    const meta = [star.kind === PROJECT ? "" : star.project, ago(star.when)].filter(Boolean).join(" · ");
    const body = element("div", { className: "pane-scroll" },
      element("h1", {}, star.title),
      element("div", { className: "meta" }, meta),
      actions,
      star.text ? prose(star.text) : null,
      connected.length ? element("div", { className: "connected" }, element("div", { className: "group" }, "CONNECTED TO"), ...connected) : null);
    root.replaceChildren(
      element("div", { className: "pane-head" }, dot(colourOf(star.kind)), WORDS[star.kind],
        element("button", { className: "close", onclick: close, "aria-label": "Close" }, "✕")),
      body);
    body.scrollTop = scroll;
  }

  let current = null, last = "";
  return {
    get id() {
      return current;
    },
    /** False when something else was opened, or the pane closed, before this answer came. */
    async open(id) {
      const mine = ++asked;
      const same = current === id;
      current = id;
      let star;
      try {
        star = await invoke("read", { id });
      } catch (error) {
        if (mine !== asked) return current === id;
        root.hidden = false;
        root.replaceChildren(
          element("div", { className: "pane-head" }, element("button", { className: "close", onclick: close, "aria-label": "Close" }, "✕")),
          element("div", { className: "pane-scroll" }, String(error)));
        last = "";
        return true;
      }
      if (mine !== asked) return current === id;
      root.hidden = false;
      // A live change that leaves this star as it was must not disturb the reader.
      const next = JSON.stringify(star);
      if (same && next === last) return true;
      const scroll = same ? (root.querySelector(".pane-scroll")?.scrollTop ?? 0) : 0;
      last = next;
      render(star, scroll);
      return true;
    },
    close() {
      asked++;
      current = null;
      last = "";
      root.hidden = true;
      root.replaceChildren();
    },
  };
}
