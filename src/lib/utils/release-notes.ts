export type ReleaseNoteBlock =
  | { kind: 'heading' | 'text'; text: string }
  | { kind: 'list'; items: string[] };

/** Markdown marks and commit links say nothing inside the app, so only the words stay. */
function plainText(line: string): string {
  return line
    .replace(/\s*\(\[[0-9a-f]{7,40}\]\([^)]*\)\)\s*$/i, '')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/\*\*|__|`/g, '')
    .trim();
}

/**
 * Splits release notes into headings, lists and paragraphs for display as plain text.
 * A title that only repeats the product and version is dropped, so notes without any real
 * content come back empty.
 */
export function parseReleaseNotes(notes: string | null | undefined, productName: string): ReleaseNoteBlock[] {
  const blocks: ReleaseNoteBlock[] = [];
  for (const raw of (notes ?? '').split(/\r?\n/)) {
    const line = raw.trim();
    const heading = /^#{1,6}\s+/.exec(line);
    const item = /^[-*]\s+/.exec(line);
    const text = plainText(line.slice((heading ?? item)?.[0].length ?? 0));
    if (!text) continue;
    const rest = text.startsWith(productName) ? text.slice(productName.length).trim() : null;
    if (rest !== null && /^v?\d+(\.\d+)*$/.test(rest)) continue;
    const last = blocks[blocks.length - 1];
    if (item && last?.kind === 'list') last.items.push(text);
    else if (item) blocks.push({ kind: 'list', items: [text] });
    else blocks.push({ kind: heading ? 'heading' : 'text', text });
  }
  return blocks;
}
