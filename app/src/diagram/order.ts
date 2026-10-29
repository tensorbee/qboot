// Reading order of a scene's elements (spec/09 §5.7: `tab` and arrow keys move
// between elements in reading order). No imports beyond types: e2e tests use it.

import type { Item, Layout } from "../ipc/bindings.gen";

/** The element an item belongs to (texts without one have none). */
const elementOf = (i: Item): string | null => i.element ?? null;

/** Top-left cell of an item, for reading order. */
function origin(i: Item): [number, number] {
  switch (i.type) {
    case "box":
    case "group":
      return [i.rect.y, i.rect.x];
    case "edge":
      return [i.path[0]?.y ?? 0, i.path[0]?.x ?? 0];
    case "lifeline":
      return [i.y0, i.x];
    case "text":
      return [i.at.y, i.at.x];
  }
}

/** Every element of a scene once, in reading order: top to bottom, then left to right. */
export function readingOrder(scene: Layout): string[] {
  const first = new Map<string, [number, number]>();
  for (const item of scene.items) {
    const e = elementOf(item);
    if (!e) continue;
    const [y, x] = origin(item);
    const seen = first.get(e);
    if (!seen || y < seen[0] || (y === seen[0] && x < seen[1])) first.set(e, [y, x]);
  }
  return [...first.entries()]
    .sort((a, b) => a[1][0] - b[1][0] || a[1][1] - b[1][1] || a[0].localeCompare(b[0]))
    .map(([e]) => e);
}
