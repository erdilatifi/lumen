export const CONTEXT_CHARS = 48;
export const FUZZY_CONTEXT_CHARS = 24;
const FUZZY_SLACK = 64;

const INVISIBLE = [
  [0x00ad, 0x00ad],
  [0x200b, 0x200c],
  [0x200e, 0x200f],
  [0x202a, 0x202e],
  [0x2060, 0x2064],
  [0x2066, 0x2069],
  [0xfeff, 0xfeff],
  [0xe0000, 0xe0fff],
];
const IDEOGRAPH_SELECTORS = [[0xe0100, 0xe01ef]];
const FORM_SELECTORS = [[0xfe00, 0xfe0f]];
const IDEOGRAPHS = [
  [0x3007, 0x3007],
  [0x3400, 0x4dbf],
  [0x4e00, 0x9fff],
  [0xf900, 0xfaff],
  [0x20000, 0x3fffd],
];

const points = (s) => Array.from(s);

const within = (ranges, c) => {
  const code = c?.codePointAt(0) ?? -1;
  return ranges.some(([lo, hi]) => code >= lo && code <= hi);
};

const takesNoForm = (c) =>
  c === undefined ||
  /^[A-Za-z\p{White_Space}]$/u.test(c) ||
  within([...FORM_SELECTORS, ...IDEOGRAPH_SELECTORS], c);

const isHidden = (c, before) => {
  if (within(IDEOGRAPH_SELECTORS, c)) return !within(IDEOGRAPHS, before);
  if (within(FORM_SELECTORS, c)) return takesNoForm(before);
  return within(INVISIBLE, c);
};

export function normalize(raw) {
  const kept = [];
  for (const c of points(raw.split("\r\n").join("\n"))) {
    if (!isHidden(c, kept.at(-1))) kept.push(c);
  }
  return kept.join("");
}

export function slice(text, start, end) {
  return points(text).slice(start, end).join("");
}

export function capture(doc, start, end) {
  const cps = points(doc);
  return {
    text: cps.slice(start, end).join(""),
    prefix: cps.slice(Math.max(0, start - CONTEXT_CHARS), start).join(""),
    suffix: cps.slice(end, end + CONTEXT_CHARS).join(""),
  };
}

function matchesAt(hay, needle, at) {
  if (at + needle.length > hay.length) return false;
  for (let k = 0; k < needle.length; k++) {
    if (hay[at + k] !== needle[k]) return false;
  }
  return true;
}

function nonOverlapping(hay, needle, from = 0) {
  const found = [];
  let i = from;
  while (i + needle.length <= hay.length) {
    if (matchesAt(hay, needle, i)) {
      found.push(i);
      i += needle.length;
    } else {
      i += 1;
    }
  }
  return found;
}

function firstFrom(hay, needle, from) {
  for (let i = from; i + needle.length <= hay.length; i++) {
    if (matchesAt(hay, needle, i)) return i;
  }
  return -1;
}

function agreeBackward(hay, at, ctx) {
  let n = 0;
  while (n < at && n < ctx.length && hay[at - 1 - n] === ctx[ctx.length - 1 - n]) n++;
  return n;
}

function agreeForward(hay, at, ctx) {
  let n = 0;
  while (at + n < hay.length && n < ctx.length && hay[at + n] === ctx[n]) n++;
  return n;
}

export function reanchor(doc, anchor) {
  const hay = points(doc);
  const text = points(anchor.text);
  const before = points(anchor.prefix);
  const after = points(anchor.suffix);
  if (text.length > 0) {
    let best = -1;
    let bestScore = -1;
    for (const i of nonOverlapping(hay, text)) {
      const score = agreeBackward(hay, i, before) + agreeForward(hay, i + text.length, after);
      if (score > bestScore) {
        best = i;
        bestScore = score;
      }
    }
    if (best >= 0) return { kind: "exact", span: [best, best + text.length] };
  }
  const prefix = before.slice(Math.max(0, before.length - FUZZY_CONTEXT_CHARS));
  const suffix = after.slice(0, FUZZY_CONTEXT_CHARS);
  if (prefix.length === 0 || suffix.length === 0) return { kind: "stale", span: null };
  const maxLen = text.length * 2 + FUZZY_SLACK;
  for (const p of nonOverlapping(hay, prefix)) {
    const bodyStart = p + prefix.length;
    const bodyEnd = firstFrom(hay, suffix, bodyStart);
    if (bodyEnd >= 0 && bodyEnd - bodyStart <= maxLen) {
      return { kind: "fuzzy", span: [bodyStart, bodyEnd] };
    }
  }
  return { kind: "stale", span: null };
}
