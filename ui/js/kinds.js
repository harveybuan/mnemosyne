// What each kind of star is called and how it looks. The order matches the Rust side.
export const PROJECT = 0, SESSION = 1, MEMORY = 2, TOPIC = 9, GROUP = 10, PART = 11, TASK_DONE = 15;
export const isTask = (kind) => kind >= 12;

const BRIGHT = "#ffb08a";
const COLOURS = [
  "#ffd8a1", "#7f8db0", "#c4d5ff", BRIGHT, BRIGHT, BRIGHT, BRIGHT, BRIGHT, BRIGHT,
  "#74d3c4", "#a793ff", "#a793ff", "#9fd67a", "#9fd67a", "#f0a35e", "#9fd67a",
];
export const WORDS = [
  "Project", "Session", "Memory", "Decision", "Lesson", "Pattern", "Preference", "Action", "Summary", "Topic",
  "Code group", "Code", "Open task", "Task in work", "Waiting task", "Done task",
];
export const PLURALS = [
  "Projects", "Sessions", "Memories", "Decisions", "Lessons", "Patterns", "Preferences", "Actions", "Summaries", "Topics",
  "Code groups", "Code", "Open tasks", "Tasks in work", "Waiting tasks", "Done tasks",
];
/** One row of the legend, and the kinds it stands for. */
export const LEGEND = [
  ["Projects", [0]], ["Sessions", [1]], ["Memories", [2]], ["Decisions", [3]], ["Lessons", [4]], ["Patterns", [5]],
  ["Preferences", [6]], ["Actions", [7]], ["Summaries", [8]], ["Topics", [9]], ["Code", [10, 11]], ["Tasks", [12, 13, 14, 15]],
];
const HUES = ["#ff9d7a", "#ffd166", "#8fe388", "#5ed6c8", "#6fb6ff", "#9d9bff", "#d58cff", "#ff8cc6", "#c9e265", "#7fe0ff"];
const REST = "#66738f";

export const colourOf = (kind) => COLOURS[kind];
export const projectColour = (rank) => (rank >= 0 && rank < HUES.length ? HUES[rank] : REST);
export const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);

/** Radius in the sky's own units. */
export function radiusOf(kind, weight) {
  if (kind === PROJECT) return Math.min(7 + Math.sqrt(weight) * 0.3, 18);
  if (kind === SESSION) return Math.min(2 + Math.sqrt(weight) * 0.2, 5);
  if (kind === TOPIC) return Math.min(2 + Math.sqrt(weight) * 0.45, 8);
  if (kind === GROUP) return Math.min(3 + Math.sqrt(weight) * 0.22, 11);
  if (kind === PART) return Math.min(2 + Math.sqrt(weight) * 0.45, 8);
  if (kind >= 12) return 5;
  return kind === MEMORY ? 2.4 : 3.3;
}

/** How strongly a star shines. */
export const shineOf = (kind) => (kind === SESSION ? 0.62 : kind === TASK_DONE ? 0.4 : kind === MEMORY ? 0.74 : kind === PART ? 0.5 : kind === GROUP ? 0.75 : 1);
