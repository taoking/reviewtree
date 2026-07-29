// @vitest-environment jsdom
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { ImportDialog } from './ImportDialog';
import type { ImportPreview } from '../types';

const preview: ImportPreview = {
  format: 'json',
  nodeCount: 12,
  sessionCount: 4,
  settingsCount: 2,
  maxDepth: 3,
  emptyTitleCount: 0,
  updateCount: 0,
  createCount: 12,
  replaceExistingNodeCount: 6,
  replaceExistingSessionCount: 1,
  replaceExistingSettingsCount: 1,
  warnings: [],
};

describe('ImportDialog JSON 恢复限制', () => {
  it('切换到 JSON 后强制完整恢复，并将模式传给预览', async () => {
    const onPreview = vi.fn().mockResolvedValue(preview);
    render(
      <ImportDialog
        initialFormat="markdown"
        selectedNode={null}
        onPreview={onPreview}
        onConfirm={vi.fn()}
        onClose={vi.fn()}
      />,
    );

    fireEvent.change(screen.getByLabelText('格式'), { target: { value: 'json' } });
    expect(screen.getByText('JSON 是完整备份格式')).toBeTruthy();
    expect(screen.queryByText(/仅新增到/)).toBeNull();
    expect(screen.queryByText(/按稳定 ID 更新/)).toBeNull();
    expect(screen.getByRole('button', { name: '确认完整恢复' })).toBeTruthy();

    fireEvent.change(screen.getByPlaceholderText(/粘贴 Markdown/), { target: { value: '{"format":"reviewtree-backup"}' } });
    fireEvent.click(screen.getByRole('button', { name: '解析预览' }));
    await waitFor(() => expect(onPreview).toHaveBeenCalledWith('json', '{"format":"reviewtree-backup"}', 'replace', null));
    expect(screen.getByText(/将恢复 12 个节点、4 条学习记录和 2 项设置/)).toBeTruthy();
  });
});
