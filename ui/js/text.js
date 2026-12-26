// Memory text as readable type, built as DOM nodes: nothing from the memory is ever markup.
export function element(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (key.startsWith("on")) node.addEventListener(key.slice(2), value);
    else if (key in node && key !== "role") node[key] = value;
    else node.setAttribute(key, value);
  }
  node.append(...children.filter((c) => c !== null && c !== undefined));
  return node;
}

export function dot(colour) {
  const node = element("span", { className: "dot" });
  node.style.color = colour;
  return node;
}

const INLINE = /(\*\*[^*]+\*\*|`[^`]+`|\[[^\]]*\]\([^)]*\))/;

function inline(line) {
  return line.split(INLINE).map((part) => {
    if (part.startsWith("**") && part.endsWith("**") && part.length > 4) return element("strong", {}, part.slice(2, -2));
    if (part.startsWith("`") && part.endsWith("`") && part.length > 2) return element("code", {}, part.slice(1, -1));
    const link = part.match(/^\[([^\]]*)\]\([^)]*\)$/);
    return link ? link[1] : part;
  });
}

export function prose(text) {
  const root = element("div", { className: "prose" });
  let paragraph = null, list = null, code = null;
  const end = () => (paragraph = list = null);
  for (const line of text.split("\n")) {
    if (line.trimStart().startsWith("```")) {
      if (code) code = null;
      else {
        end();
        code = element("code");
        root.append(element("pre", {}, code));
      }
      continue;
    }
    if (code) {
      code.append(`${line}\n`);
      continue;
    }
    const heading = line.match(/^(#{1,4})\s+(.*)/);
    const item = line.match(/^\s*(?:([-*•])|(\d{1,3})[.)])\s+(.*)/);
    if (!line.trim()) end();
    else if (heading) {
      end();
      root.append(element(`h${Math.min(4, heading[1].length + 1)}`, {}, ...inline(heading[2])));
    } else if (item) {
      const tag = item[2] ? "OL" : "UL";
      paragraph = null;
      if (list?.tagName !== tag) {
        list = element(tag.toLowerCase(), item[2] ? { start: Number(item[2]) } : {});
        root.append(list);
      }
      list.append(element("li", {}, ...inline(item[3])));
    } else {
      list = null;
      if (paragraph) paragraph.append(element("br"));
      else root.append((paragraph = element("p")));
      paragraph.append(...inline(line));
    }
  }
  return root;
}

export function ago(iso) {
  const then = Date.parse(iso);
  if (Number.isNaN(then)) return "";
  const minutes = Math.max(0, Math.round((Date.now() - then) / 60000));
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes} min ago`;
  if (minutes < 60 * 24) return `${Math.round(minutes / 60)} h ago`;
  const days = Math.round(minutes / 1440);
  if (days < 45) return `${days} day${days === 1 ? "" : "s"} ago`;
  return new Date(then).toLocaleDateString("en", { day: "numeric", month: "short", year: "numeric" });
}
