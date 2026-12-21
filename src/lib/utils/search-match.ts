/**
 * Ranking for the global search: pure text matching, no stores and no locale access.
 *
 * Every query word must match somewhere. The start of the title beats the start of a later
 * title word, which beats a keyword; letters found in the middle of a word come last, because
 * "ram" inside "program" says little.
 */

/** Lower-case, accent-free, with everything that is not a letter or digit turned into a space. */
export function normalizeSearchText(text: string): string {
  return text
    .normalize('NFD')
    .replace(/\p{M}/gu, '')
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, ' ')
    .trim();
}

/** One searchable item, prepared once so that typing only compares strings. */
export interface SearchHaystack {
  /** Normalized title. */
  title: string;
  titleWords: string[];
  /** First letters of the title words: "dm" finds "Device Manager". */
  initials: string;
  /** The title without spaces, for loose "letters in order" matches. */
  compact: string;
  keywordWords: string[];
}

export function buildSearchHaystack(title: string, keywords = ''): SearchHaystack {
  const normalized = normalizeSearchText(title);
  const titleWords = normalized ? normalized.split(' ') : [];
  const keywordText = normalizeSearchText(keywords);
  return {
    title: normalized,
    titleWords,
    initials: titleWords.map((word) => word[0]).join(''),
    compact: titleWords.join(''),
    keywordWords: keywordText ? keywordText.split(' ') : [],
  };
}

export function searchTokens(query: string): string[] {
  const normalized = normalizeSearchText(query);
  return normalized ? normalized.split(' ') : [];
}

/**
 * Length of the shortest stretch of `text` that contains the letters of `token` in order
 * (0 when they are not all there). "tskmgr" spans most of "taskmanager".
 */
function subsequenceSpan(token: string, text: string): number {
  let best = 0;
  for (let start = text.indexOf(token[0]!); start >= 0; start = text.indexOf(token[0]!, start + 1)) {
    let at = start;
    let matched = 1;
    while (matched < token.length) {
      at = text.indexOf(token[matched]!, at + 1);
      if (at < 0) break;
      matched += 1;
    }
    if (matched < token.length) break;
    const span = at - start + 1;
    if (!best || span < best) best = span;
  }
  return best;
}

/** Scores at or above this come from the start of a title word or from the title's initials. */
const TITLE_MATCH = 500;

function scoreToken(token: string, hay: SearchHaystack): number {
  if (hay.title.startsWith(token)) return 800;
  if (hay.titleWords.some((word) => word.startsWith(token))) return 600;
  if (token.length >= 2 && hay.initials.startsWith(token)) return TITLE_MATCH;
  if (hay.keywordWords.includes(token)) return 350;
  if (hay.keywordWords.some((word) => word.startsWith(token))) return 300;
  if (hay.title.includes(token)) return 250;
  if (token.length >= 3 && hay.keywordWords.some((word) => word.includes(token))) return 200;
  if (token.length >= 3) {
    const span = subsequenceSpan(token, hay.compact);
    // Letters scattered across the whole title are a coincidence, not a match.
    if (span && span <= token.length * 2 + 1) return 120 - (span - token.length) * 8;
  }
  return 0;
}

/** 0 = no match. Higher is better; equal scores keep the caller's order. */
export function scoreSearchMatch(tokens: readonly string[], hay: SearchHaystack): number {
  if (!tokens.length) return 0;
  let total = 0;
  let allInTitle = true;
  for (const token of tokens) {
    const score = scoreToken(token, hay);
    if (!score) return 0;
    if (score < TITLE_MATCH) allInTitle = false;
    total += score;
  }
  if (hay.title === tokens.join(' ')) total += 1000;
  // Among equal title matches the shorter title is the closer one. Keyword matches say nothing
  // about the title, so they stay tied and keep the caller's order.
  return allInTitle ? total - Math.min(hay.title.length, 60) * 0.1 : total;
}
