// Fuzzy matching for the command palette and composer completion (spec/09 §5.15).

export interface Match {
  score: number;
  /** Matched character indices in the candidate. */
  positions: number[];
}

/** Case-insensitive subsequence match; word starts and runs score higher. */
export function fuzzyMatch(query: string, candidate: string): Match | null {
  const q = [...query.replace(/\s+/g, "").toLowerCase()];
  if (q.length === 0) return { score: 0, positions: [] };
  const chars = [...candidate];
  const positions: number[] = [];
  let score = 0;
  let qi = 0;
  let prev = -2;
  for (let i = 0; i < chars.length && qi < q.length; i++) {
    const c = chars[i] ?? "";
    if (c.toLowerCase() !== q[qi]) continue;
    const before = chars[i - 1];
    const wordStart = i === 0 || (before !== undefined && !/[\p{L}\p{N}]/u.test(before));
    score += 1 + (wordStart ? 8 : 0) + (prev === i - 1 ? 5 : 0);
    positions.push(i);
    prev = i;
    qi++;
  }
  if (qi < q.length) return null;
  // Prefer shorter candidates on ties.
  return { score: score * 100 - chars.length, positions };
}
