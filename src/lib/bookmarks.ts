// Editing the outline as a tree. Every operation returns a new tree; each
// bookmark remembers where it was when read, so the core keeps its target and
// style when its page is unchanged.
import type { Bookmark, OutlineItem } from "./api";

export interface Node {
  title: string;
  page: number | null;
  /** Position in the outline as read; null for a new bookmark. */
  source: number[] | null;
  origPage: number | null;
  children: Node[];
}

export type Path = number[];

export function fromOutline(items: OutlineItem[], path: Path = []): Node[] {
  return items.map((it, i) => ({
    title: it.title,
    page: it.page,
    origPage: it.page,
    source: [...path, i],
    children: fromOutline(it.children, [...path, i]),
  }));
}

export function toBookmarks(nodes: Node[]): Bookmark[] {
  return nodes.map((n) => ({
    title: n.title,
    page: n.page,
    source: n.source,
    keepTarget: n.source !== null && n.page === n.origPage,
    children: toBookmarks(n.children),
  }));
}

export interface Row {
  node: Node;
  depth: number;
  path: Path;
}

export function flatten(nodes: Node[], depth = 0, path: Path = []): Row[] {
  return nodes.flatMap((node, i) => [{ node, depth, path: [...path, i] }, ...flatten(node.children, depth + 1, [...path, i])]);
}

const clone = (t: Node[]): Node[] => JSON.parse(JSON.stringify(t)) as Node[];
/** The list holding `path`'s node, and its index there. */
function locate(tree: Node[], path: Path): { list: Node[]; i: number } {
  let list = tree;
  for (const step of path.slice(0, -1)) list = list[step]!.children;
  return { list, i: path[path.length - 1]! };
}

export function at(tree: Node[], path: Path): Node | undefined {
  const { list, i } = locate(tree, path);
  return list[i];
}

export function rename(tree: Node[], path: Path, title: string): Node[] {
  const t = clone(tree);
  at(t, path)!.title = title;
  return t;
}

export function setPage(tree: Node[], path: Path, page: number): Node[] {
  const t = clone(tree);
  at(t, path)!.page = page;
  return t;
}

export function remove(tree: Node[], path: Path): Node[] {
  const t = clone(tree);
  const { list, i } = locate(t, path);
  list.splice(i, 1);
  return t;
}

/** Inserts `node` after `path`, or at the end when there is none. Returns the
 * tree and the new node's path. */
export function insertAfter(tree: Node[], path: Path | null, node: Node): [Node[], Path] {
  const t = clone(tree);
  if (!path || !path.length) {
    t.push(node);
    return [t, [t.length - 1]];
  }
  const { list, i } = locate(t, path);
  list.splice(i + 1, 0, node);
  return [t, [...path.slice(0, -1), i + 1]];
}

/** Moves a bookmark up or down among its siblings. */
export function shift(tree: Node[], path: Path, by: -1 | 1): [Node[], Path] {
  const t = clone(tree);
  const { list, i } = locate(t, path);
  const j = i + by;
  if (j < 0 || j >= list.length) return [tree, path];
  [list[i], list[j]] = [list[j]!, list[i]!];
  return [t, [...path.slice(0, -1), j]];
}

/** Makes a bookmark the last child of the one above it. */
export function indent(tree: Node[], path: Path): [Node[], Path] {
  const t = clone(tree);
  const { list, i } = locate(t, path);
  if (i === 0) return [tree, path];
  const [node] = list.splice(i, 1);
  const above = list[i - 1]!;
  above.children.push(node!);
  return [t, [...path.slice(0, -1), i - 1, above.children.length - 1]];
}

/** Moves a bookmark out of its parent, to just after it. */
export function outdent(tree: Node[], path: Path): [Node[], Path] {
  if (path.length < 2) return [tree, path];
  const t = clone(tree);
  const { list, i } = locate(t, path);
  const [node] = list.splice(i, 1);
  const parentPath = path.slice(0, -1);
  const { list: outer, i: p } = locate(t, parentPath);
  outer.splice(p + 1, 0, node!);
  return [t, [...parentPath.slice(0, -1), p + 1]];
}
