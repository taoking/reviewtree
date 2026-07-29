// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { TreePanel } from './TreePanel';
import type { VisibleNode } from '../domain/tree';

const rows: VisibleNode[] = [
  { node: { id: 'root', parentId: null, title: '根节点', status: 'not_started', ownProgress: 0, progressMode: 'manual', note: '', sortOrder: 0, createdAt: '', updatedAt: '', directSeconds: 0, totalSeconds: 0, calculatedProgress: 0 }, level: 0, hasChildren: true },
  { node: { id: 'child', parentId: 'root', title: '子节点', status: 'in_progress', ownProgress: 20, progressMode: 'manual', note: '', sortOrder: 0, createdAt: '', updatedAt: '', directSeconds: 0, totalSeconds: 0, calculatedProgress: 20 }, level: 1, hasChildren: false },
];

const props = () => ({
  rows,
  selectedId: 'root',
  expanded: new Set(['root']),
  createRequest: null,
  onSelect: vi.fn(),
  onToggle: vi.fn(),
  onStartCreate: vi.fn(),
  onCancelCreate: vi.fn(),
  onCreate: vi.fn().mockResolvedValue(undefined),
  onRename: vi.fn().mockResolvedValue(undefined),
  onDropOn: vi.fn(),
  onIndent: vi.fn(),
  onDelete: vi.fn(),
});

describe('TreePanel 键盘与临时创建', () => {
  afterEach(() => cleanup());

  it('使用 roving tabindex 和方向键移动选择', () => {
    const input = props();
    render(<TreePanel {...input} />);
    const items = screen.getAllByRole('treeitem');
    expect(items[0].getAttribute('tabindex')).toBe('0');
    expect(items[0].getAttribute('aria-expanded')).toBe('true');
    expect(items[1].getAttribute('tabindex')).toBe('-1');
    fireEvent.keyDown(items[0], { key: 'ArrowDown' });
    expect(input.onSelect).toHaveBeenCalledWith('child');
  });

  it('临时输入行可取消且不会调用创建接口', () => {
    const input = { ...props(), createRequest: { id: 1, parentId: null } };
    render(<TreePanel {...input} />);
    const draft = screen.getByLabelText('新节点标题');
    expect(document.activeElement).toBe(draft);
    fireEvent.keyDown(draft, { key: 'Escape' });
    expect(input.onCancelCreate).toHaveBeenCalledTimes(1);
    expect(input.onCreate).not.toHaveBeenCalled();
  });

  it('Enter 仅创建一次，并在成功后继续同级新建', async () => {
    const input = { ...props(), createRequest: { id: 1, parentId: 'root' } };
    render(<TreePanel {...input} />);
    const draft = screen.getByLabelText('新节点标题');
    fireEvent.change(draft, { target: { value: '第一条' } });
    fireEvent.keyDown(draft, { key: 'Enter' });
    fireEvent.blur(draft);
    await waitFor(() => expect(input.onCreate).toHaveBeenCalledTimes(1));
    expect(input.onCreate).toHaveBeenCalledWith('root', '第一条');
    await waitFor(() => expect(input.onStartCreate).toHaveBeenCalledWith('root'));
    expect(input.onCancelCreate).not.toHaveBeenCalled();
  });

  it('失焦保存后结束创建，失败时保留标题并可重试', async () => {
    const input = {
      ...props(),
      createRequest: { id: 1, parentId: null },
      onCreate: vi.fn().mockRejectedValueOnce(new Error('网络错误')).mockResolvedValueOnce(undefined),
    };
    render(<TreePanel {...input} />);
    const draft = screen.getByLabelText('新节点标题');
    fireEvent.change(draft, { target: { value: '失败后重试' } });
    fireEvent.blur(draft);
    await waitFor(() => expect(screen.getByRole('alert').textContent).toContain('网络错误'));
    expect((draft as HTMLInputElement).value).toBe('失败后重试');
    expect(input.onCancelCreate).not.toHaveBeenCalled();
    fireEvent.keyDown(draft, { key: 'Enter' });
    await waitFor(() => expect(input.onCreate).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(input.onStartCreate).toHaveBeenCalledWith(null));
  });
});
