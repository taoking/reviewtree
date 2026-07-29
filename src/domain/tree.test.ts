import { describe, expect, it } from 'vitest';
import { ancestorIds, childrenByParent, formatDuration, visibleNodes } from './tree';
import type { NodeItem } from '../types';

const node = (id: string, parentId: string | null, sortOrder: number): NodeItem => ({
  id, parentId, sortOrder, title: id, status: 'not_started', ownProgress: 0, progressMode: 'manual', note: '',
  createdAt: '2026-01-01T00:00:00Z', updatedAt: '2026-01-01T00:00:00Z', directSeconds: 0, totalSeconds: 0, calculatedProgress: 0,
});

describe('tree helpers', () => {
  const nodes = [node('java', null, 1), node('php', null, 0), node('jvm', 'java', 0)];
  it('orders and flattens expanded branches', () => {
    expect(childrenByParent(nodes).get(null)?.map((item) => item.id)).toEqual(['php', 'java']);
    expect(visibleNodes(nodes, new Set(['java']), true).map((item) => item.node.id)).toEqual(['php', 'java', 'jvm']);
  });
  it('finds ancestors and formats duration', () => {
    expect(ancestorIds(nodes, 'jvm')).toEqual(['java']);
    expect(formatDuration(3660)).toBe('1 小时 1 分');
  });
});
