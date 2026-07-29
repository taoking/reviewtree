import type { NodeItem } from '../types';

export interface VisibleNode {
  node: NodeItem;
  level: number;
  hasChildren: boolean;
}

export function childrenByParent(nodes: NodeItem[]): Map<string | null, NodeItem[]> {
  const result = new Map<string | null, NodeItem[]>();
  for (const node of nodes) {
    const siblings = result.get(node.parentId) ?? [];
    siblings.push(node);
    result.set(node.parentId, siblings);
  }
  for (const siblings of result.values()) siblings.sort((a, b) => a.sortOrder - b.sortOrder || a.createdAt.localeCompare(b.createdAt));
  return result;
}

export function visibleNodes(nodes: NodeItem[], expanded: Set<string>, showCompleted: boolean): VisibleNode[] {
  const children = childrenByParent(nodes);
  const rows: VisibleNode[] = [];
  const visit = (parentId: string | null, level: number) => {
    for (const node of children.get(parentId) ?? []) {
      const childNodes = children.get(node.id) ?? [];
      if (showCompleted || node.status !== 'completed') rows.push({ node, level, hasChildren: childNodes.length > 0 });
      if (expanded.has(node.id)) visit(node.id, level + 1);
    }
  };
  visit(null, 0);
  return rows;
}

export function ancestorIds(nodes: NodeItem[], nodeId: string): string[] {
  const byId = new Map(nodes.map((node) => [node.id, node]));
  const result: string[] = [];
  const seen = new Set<string>();
  let current = byId.get(nodeId);
  while (current?.parentId && !seen.has(current.parentId)) {
    result.push(current.parentId);
    seen.add(current.parentId);
    current = byId.get(current.parentId);
  }
  return result;
}

export function formatDuration(seconds: number): string {
  if (seconds < 60) return seconds > 0 ? `${seconds} 秒` : '0 分钟';
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  return hours > 0 ? `${hours} 小时${minutes > 0 ? ` ${minutes} 分` : ''}` : `${minutes} 分钟`;
}
