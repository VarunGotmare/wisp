// Marks the letters of a title that the query matched: whole keywords first,
// otherwise a left-to-right subsequence that prefers word starts.

const isStart = (s: string, i: number) =>
  i === 0 || /[\s_\-./\\()[\]]/.test(s[i - 1]) || (/[a-z]/.test(s[i - 1]) && /[A-Z]/.test(s[i]));

export function matchedIndexes(title: string, query: string): Set<number> {
  const hay = title.toLowerCase();
  const hits = new Set<number>();
  for (const word of query.toLowerCase().split(/[\s/\\]+/).filter(Boolean)) {
    const at = hay.indexOf(word);
    if (at >= 0) {
      for (let i = 0; i < word.length; i++) hits.add(at + i);
      continue;
    }
    const found: number[] = [];
    let from = 0;
    for (const ch of word) {
      let i = from;
      while (i < hay.length && !(hay[i] === ch && (isStart(title, i) || i === from))) i++;
      if (i >= hay.length) i = hay.indexOf(ch, from);
      if (i < 0) break;
      found.push(i);
      from = i + 1;
    }
    if (found.length === word.length) found.forEach((i) => hits.add(i));
  }
  return hits;
}

export function Highlight({ text, query }: { text: string; query: string }) {
  const hits = matchedIndexes(text, query);
  if (hits.size === 0) return <>{text}</>;
  const parts: React.ReactNode[] = [];
  for (let i = 0; i < text.length; ) {
    const on = hits.has(i);
    let j = i + 1;
    while (j < text.length && hits.has(j) === on) j++;
    const chunk = text.slice(i, j);
    parts.push(on ? <mark key={i}>{chunk}</mark> : chunk);
    i = j;
  }
  return <>{parts}</>;
}
