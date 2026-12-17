// Fuzzy matching for app search: what was typed against an app's name.
// After the subsequence scoring in emiralbayrak038's Command Palette and the
// substring-first rule in vovalopuh13's, both on 21st.dev.

export type Match = { score: number; hits: number[] };

/** Where words start: after a space or punctuation, and at camel humps
 *  (WhatsApp, PowerShell). */
function boundaries(name: string) {
  const out = new Set<number>([0]);
  for (let i = 1; i < name.length; i++) {
    const a = name[i - 1];
    const b = name[i];
    if (/[\s\-_.()]/.test(a) || (a === a.toLowerCase() && b !== b.toLowerCase() && /\p{L}/u.test(b))) {
      out.add(i);
    }
  }
  return out;
}

/** The letters of `q` in order in `t`. Preferring word starts finds "vsc"
 *  in Visual Studio Code by its initials; plain greedy is the fallback,
 *  since jumping ahead can miss a match that exists. */
function subsequence(t: string, q: string, starts: Set<number>, preferStarts: boolean) {
  const hits: number[] = [];
  let from = 0;
  for (const ch of q) {
    let found = -1;
    if (preferStarts) {
      if (hits.length && t[from] === ch) found = from;
      else
        for (let i = from; i < t.length; i++)
          if (t[i] === ch && starts.has(i)) {
            found = i;
            break;
          }
    }
    if (found < 0) found = t.indexOf(ch, from);
    if (found < 0) return null;
    hits.push(found);
    from = found + 1;
  }
  return hits;
}

/** Score an app name against what was typed: a run of the letters beats
 *  scattered ones, a start beats a middle, shorter names win ties. Null
 *  when the letters are not all there in order. */
export function match(name: string, query: string): Match | null {
  const q = query.toLowerCase().replace(/\s+/g, " ").trim();
  if (!q) return { score: 0, hits: [] };
  const t = name.toLowerCase();
  const starts = boundaries(name);
  const at = t.indexOf(q);
  if (at >= 0) {
    const hits = Array.from({ length: q.length }, (_, i) => at + i);
    const score =
      1000 - at * 4 + (at === 0 ? 300 : starts.has(at) ? 150 : 0) + (q.length === t.length ? 200 : 0) - t.length;
    return { score, hits };
  }
  const bare = q.replace(/ /g, "");
  const hits = subsequence(t, bare, starts, true) ?? subsequence(t, bare, starts, false);
  if (!hits) return null;
  // Every letter starts a word: the user typed the initials ("vsc", "pp"
  // for PowerPoint). That beats the letters found inside one word.
  if (hits.length > 1 && hits.every((h) => starts.has(h))) {
    return { score: 1100 + hits.length * 10 - t.length * 0.5, hits };
  }
  let score = 0;
  let prev = -2;
  for (const h of hits) {
    score += h === prev + 1 ? 6 : 1;
    if (starts.has(h)) score += 8;
    prev = h;
  }
  score -= hits[hits.length - 1] - hits[0];
  score -= t.length * 0.5;
  return { score, hits };
}
