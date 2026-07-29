// @vitest-environment jsdom
import { act, fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

vi.mock('../api', () => ({
  api: {
    listNodeSessions: vi.fn().mockResolvedValue({ sessions: [], nextOffset: null }),
    updateStudySession: vi.fn(),
    deleteStudySession: vi.fn(),
  },
}));

import { NodeDetail } from './NodeDetail';
import type { NodeItem } from '../types';

const node: NodeItem = {
  id: 'node-1', parentId: null, title: '复习', status: 'not_started', ownProgress: 0, progressMode: 'manual', note: '', sortOrder: 0, createdAt: '', updatedAt: '', directSeconds: 0, totalSeconds: 0, calculatedProgress: 0,
};

describe('NodeDetail 自动保存', () => {
  it('备注在 700ms 防抖后只保存一次', async () => {
    vi.useFakeTimers();
    const onUpdate = vi.fn().mockResolvedValue(undefined);
    render(<NodeDetail node={node} activeTimer={null} now={0} onUpdate={onUpdate} onStart={vi.fn()} onStop={vi.fn()} onManualSession={vi.fn()} onSessionChanged={vi.fn().mockResolvedValue(undefined)} onDelete={vi.fn()} />);
    fireEvent.change(screen.getByPlaceholderText(/记录本次复习/), { target: { value: '第一版' } });
    fireEvent.change(screen.getByPlaceholderText(/记录本次复习/), { target: { value: '第二版' } });
    await act(async () => { await vi.advanceTimersByTimeAsync(699); });
    expect(onUpdate).not.toHaveBeenCalled();
    await act(async () => { await vi.advanceTimersByTimeAsync(1); });
    expect(onUpdate).toHaveBeenCalledTimes(1);
    expect(onUpdate).toHaveBeenCalledWith('node-1', { note: '第二版' });
    vi.useRealTimers();
  });
});
