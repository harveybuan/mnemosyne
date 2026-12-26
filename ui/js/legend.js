// The legend is also the filter.
import { LEGEND, colourOf } from "./kinds.js";
import { dot, element } from "./text.js";

export function createLegend({ changed, colouring }) {
  const rows = document.getElementById("rows");
  const toggle = document.getElementById("legend-toggle");
  const body = document.getElementById("legend-body");
  const off = new Set();
  const collapse = (closed) => {
    body.hidden = closed;
    toggle.setAttribute("aria-expanded", String(!closed));
  };
  toggle.addEventListener("click", () => collapse(!body.hidden));
  // Folds away by itself where the window is too low for it, and returns after.
  const low = matchMedia("(max-height: 600px)");
  collapse(low.matches);
  low.addEventListener("change", () => collapse(low.matches));
  const modes = [["by-kind", false], ["by-project", true]];
  for (const [id, byProject] of modes) {
    document.getElementById(id).addEventListener("click", () => {
      for (const [other, value] of modes) document.getElementById(other).setAttribute("aria-pressed", String(value === byProject));
      colouring(byProject);
    });
  }
  return {
    isOff: (kind) => off.has(kind),
    /** Counts of the stars in the open view; kinds with none are not listed. */
    count(kinds) {
      const per = new Array(16).fill(0);
      for (const k of kinds) per[k]++;
      rows.replaceChildren(...LEGEND.map(([name, members]) => {
        const total = members.reduce((sum, k) => sum + per[k], 0);
        if (!total) return null;
        const row = element("button", { className: "row", "aria-pressed": String(!off.has(members[0])) },
          dot(colourOf(members[0])), name, element("span", { className: "count" }, total.toLocaleString("en")));
        row.addEventListener("click", () => {
          const hide = !off.has(members[0]);
          members.forEach((k) => (hide ? off.add(k) : off.delete(k)));
          row.setAttribute("aria-pressed", String(!hide));
          changed();
        });
        return row;
      }).filter(Boolean));
    },
  };
}
