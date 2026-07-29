// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

vi.mock('../api', () => ({
  api: {
    listNodeSessions: vi.fn().mockResolvedValue({ sessions: [], nextOffset: null }),
    updateStudySession: vi.fn(),
    deleteStudySession: vi.fn(),
  },
}));

import { NodeDetail } from './NodeDetail';
import type { NodeItem } from '../types';

afterEach(() => { cleanup(); vi.useRealTimers(); });

const node: NodeItem = {
  id: 'node-1', parentId: null, title: '复习', status: 'not_started', ownProgress: 0, progressMode: 'manual', note: '', sortOrder: 0, createdAt: '', updatedAt: '', directSeconds: 0, totalSeconds: 0, calculatedProgress: 0,
};

describe('NodeDetail 自动保存', () => {
  it('备注在 700ms 防抖后只保存一次', async () => {
    vi.useFakeTimers();
    const onUpdate = vi.fn().mockResolvedValue({ ...node, note: '第二版' });
    render(<NodeDetail node={node} activeTimer={null} now={0} onUpdate={onUpdate} onStart={vi.fn()} onStop={vi.fn()} onManualSession={vi.fn()} onSessionChanged={vi.fn().mockResolvedValue(undefined)} onDelete={vi.fn()} />);
    fireEvent.change(screen.getByPlaceholderText(/记录本次复习/), { target: { value: '第一版' } });
    fireEvent.change(screen.getByPlaceholderText(/记录本次复习/), { target: { value: '第二版' } });
    await act(async () => { await vi.advanceTimersByTimeAsync(699); });
    expect(onUpdate).not.toHaveBeenCalled();
    await act(async () => { await vi.advanceTimersByTimeAsync(1); });
    expect(onUpdate).toHaveBeenCalledTimes(1);
    expect(onUpdate).toHaveBeenCalledWith('node-1', { note: '第二版' });
    expect((screen.getByPlaceholderText(/记录本次复习/) as HTMLTextAreaElement).value).toBe('第二版');
  });

  it('状态变更后使用服务端进度，并且失焦不会写回旧草稿', async () => {
    const completed = { ...node, status: 'completed' as const, ownProgress: 100, calculatedProgress: 100 };
    const onUpdate = vi.fn().mockResolvedValue(completed);
    render(<NodeDetail node={node} activeTimer={null} now={0} onUpdate={onUpdate} onStart={vi.fn()} onStop={vi.fn()} onManualSession={vi.fn()} onSessionChanged={vi.fn().mockResolvedValue(undefined)} onDelete={vi.fn()} />);

    fireEvent.change(screen.getByLabelText('状态'), { target: { value: 'completed' } });
    await waitFor(() => expect((screen.getByLabelText('自身进度') as HTMLInputElement).value).toBe('100'));
    fireEvent.focus(screen.getByLabelText('自身进度'));
    fireEvent.blur(screen.getByLabelText('自身进度'));
    expect(onUpdate).toHaveBeenCalledTimes(1);
    expect(onUpdate).toHaveBeenCalledWith('node-1', { status: 'completed' });
  });

  it('同一节点刷新时保护未保存备注，已保存备注会同步', async () => {
    const onUpdate = vi.fn().mockResolvedValue(node);
    const props = { activeTimer: null, now: 0, onUpdate, onStart: vi.fn(), onStop: vi.fn(), onManualSession: vi.fn(), onSessionChanged: vi.fn().mockResolvedValue(undefined), onDelete: vi.fn() };
    const view = render(<NodeDetail {...props} node={{ ...node, note: '服务端旧备注' }} />);
    const textarea = screen.getByPlaceholderText(/记录本次复习/);
    fireEvent.change(textarea, { target: { value: '本地草稿' } });
    view.rerender(<NodeDetail {...props} node={{ ...node, note: '服务端新备注' }} />);
    expect((textarea as HTMLTextAreaElement).value).toBe('本地草稿');

    view.unmount();
    render(<NodeDetail {...props} node={{ ...node, note: '服务端已保存备注' }} />);
    await waitFor(() => expect((screen.getByPlaceholderText(/记录本次复习/) as HTMLTextAreaElement).value).toBe('服务端已保存备注'));
  });

  it('切换节点时重置标题、备注和进度草稿', async () => {
    const onUpdate = vi.fn().mockResolvedValue(node);
    const props = { activeTimer: null, now: 0, onUpdate, onStart: vi.fn(), onStop: vi.fn(), onManualSession: vi.fn(), onSessionChanged: vi.fn().mockResolvedValue(undefined), onDelete: vi.fn() };
    const view = render(<NodeDetail {...props} node={node} />);
    const next = { ...node, id: 'node-2', title: '新节点', note: '新的备注', ownProgress: 60, calculatedProgress: 60 };
    view.rerender(<NodeDetail {...props} node={next} />);
    await waitFor(() => expect((screen.getByLabelText('标题') as HTMLInputElement).value).toBe('新节点'));
    expect((screen.getByPlaceholderText(/记录本次复习/) as HTMLTextAreaElement).value).toBe('新的备注');
    expect((screen.getByLabelText('自身进度') as HTMLInputElement).value).toBe('60');
  });
});
