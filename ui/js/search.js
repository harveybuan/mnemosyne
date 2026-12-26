// The search field: projects when empty, stars by kind when typing.
import { PROJECT, PLURALS, colourOf } from "./kinds.js";
import { ago, dot, element } from "./text.js";

export function createSearch({ invoke, projects, choose, matched }) {
  const input = document.getElementById("query");
  const box = document.getElementById("results");
  let options = [], selected = 0, asked = 0, timer = 0, shown = "";

  const close = () => {
    box.hidden = true;
    input.setAttribute("aria-expanded", "false");
  };
  const mark = () => {
    options.forEach((o, i) => o.node.setAttribute("aria-selected", String(i === selected)));
    options[selected]?.node.scrollIntoView({ block: "nearest" });
    input.setAttribute("aria-activedescendant", options[selected]?.node.id ?? "");
  };
  function list(groups, empty) {
    options = [];
    selected = 0;
    box.replaceChildren();
    for (const [title, items] of groups) {
      if (!items.length) continue;
      box.append(element("div", { className: "group" }, title));
      for (const item of items) {
        const node = element("button", { className: "option", role: "option", tabIndex: -1, id: `option-${options.length}`, onclick: () => pick(item.id) },
          dot(colourOf(item.kind)),
          element("span", { className: "name" }, item.label),
          element("span", { className: "aside" }, item.aside ?? ""),
          item.snippet ? element("span", { className: "snippet" }, item.snippet) : null);
        node.addEventListener("mousedown", (e) => e.preventDefault());
        options.push({ id: item.id, node });
        box.append(node);
      }
    }
    if (!options.length) box.append(element("div", { className: "nothing" }, empty));
    box.hidden = false;
    input.setAttribute("aria-expanded", "true");
    mark();
  }
  function listProjects() {
    const as = (p) => ({ id: p.id, label: p.name, kind: PROJECT, aside: `${p.count} · ${ago(p.last) || "no memories yet"}` });
    const all = projects();
    const recent = [...all].sort((a, b) => b.last.localeCompare(a.last)).slice(0, 5);
    list([["RECENTLY ACTIVE", recent.map(as)], ["LARGEST", all.filter((p) => !recent.includes(p)).map(as)]], "No projects yet.");
  }
  const clear = () => {
    input.value = "";
    clearTimeout(timer);
    asked++;
    shown = "";
    matched(null);
    close();
  };
  function pick(id) {
    clear();
    input.blur();
    choose(id);
  }
  /** Asks again. `again`: the memory changed, so an unchanged answer is left alone. */
  async function run(again = false) {
    const text = input.value.trim();
    const mine = ++asked;
    if (!text) {
      matched(null);
      if (document.activeElement === input) listProjects();
      return;
    }
    let hits = [];
    try {
      hits = await invoke("search", { text });
    } catch (error) {
      if (mine === asked && document.activeElement === input) list([], String(error));
      return;
    }
    if (mine !== asked) return;
    const answer = text + JSON.stringify(hits);
    if (again && answer === shown) return;
    shown = answer;
    matched(hits.map((h) => h.id));
    // Who has left the field does not want the list back.
    if (document.activeElement !== input) return close();
    const chosen = again ? options[selected]?.id : undefined;
    const groups = new Map();
    for (const hit of hits) {
      const title = PLURALS[hit.kind].toUpperCase();
      groups.set(title, [...(groups.get(title) ?? []), { ...hit, aside: hit.kind === PROJECT ? "" : hit.project }]);
    }
    list([...groups], "Nothing found.");
    const at = options.findIndex((o) => o.id === chosen);
    if (at > 0) {
      selected = at;
      mark();
    }
  }
  input.addEventListener("input", () => {
    clearTimeout(timer);
    // Whatever is still on its way belongs to the old words.
    asked++;
    timer = setTimeout(() => run(), 130);
  });
  input.addEventListener("focus", () => run());
  input.addEventListener("blur", () => setTimeout(() => document.activeElement !== input && close(), 100));
  input.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      selected = (selected + (e.key === "ArrowDown" ? 1 : options.length - 1)) % Math.max(1, options.length);
      mark();
    } else if (e.key === "Enter" && options[selected] && !box.hidden) {
      pick(options[selected].id);
    } else if (e.key === "Escape") {
      e.stopPropagation();
      clear();
      input.blur();
    }
  });
  return {
    focus() {
      input.focus();
      input.select();
    },
    clear,
    refresh: () => input.value.trim() && run(true),
    get active() {
      return Boolean(input.value);
    },
  };
}
