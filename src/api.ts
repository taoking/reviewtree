import { invoke } from '@tauri-apps/api/core';
import type { ActiveTimer, BootstrapData, ImportMode, ImportPreview, NodeItem, SearchResult, SessionPage, StudySession } from './types';

type UpdateInput = Partial<Pick<NodeItem, 'title' | 'status' | 'ownProgress' | 'progressMode' | 'note'>> & { id: string };

const call = <T>(command: string, payload?: Record<string, unknown>) => invoke<T>(command, payload);

export const api = {
  bootstrap: () => call<BootstrapData>('bootstrap'),
  createNode: (parentId: string | null, title: string) => call<NodeItem>('create_node', { input: { parentId, title } }),
  updateNode: (input: UpdateInput) => call<NodeItem>('update_node', { input }),
  moveNode: (id: string, parentId: string | null, index: number) => call<void>('move_node', { input: { id, parentId, index } }),
  deleteSummary: (id: string) => call<[number, number, number]>('delete_summary', { id }),
  deleteNode: (id: string) => call<string>('delete_node', { id }),
  search: (query: string) => call<SearchResult[]>('search_nodes', { query }),
  startTimer: (nodeId: string) => call<ActiveTimer>('start_timer', { nodeId }),
  stopTimer: (note: string) => call<StudySession>('stop_timer', { input: { note } }),
  discardTimer: () => call<void>('discard_timer'),
  addManualSession: (nodeId: string, durationMinutes: number, note: string) =>
    call<StudySession>('create_manual_session', { input: { nodeId, durationMinutes, note } }),
  listNodeSessions: (nodeId: string, offset = 0, limit = 30) => call<SessionPage>('list_node_sessions', { nodeId, offset, limit }),
  updateStudySession: (id: string, durationMinutes: number, note: string) =>
    call<StudySession>('update_study_session', { input: { id, durationMinutes, note } }),
  deleteStudySession: (id: string) => call<void>('delete_study_session', { id }),
  exportJson: () => call<string>('export_json'),
  exportMarkdown: () => call<string>('export_markdown'),
  exportCsv: () => call<string>('export_csv'),
  createBackup: () => call<string>('create_backup'),
  previewImport: (format: string, content: string, mode: ImportMode, targetParentId: string | null) =>
    call<ImportPreview>('preview_import', { format, content, mode, targetParentId }),
  runImport: (format: string, content: string, mode: ImportMode, targetParentId: string | null) =>
    call<{ created: number; updated: number; backupPath: string }>('run_import', { input: { format, content, mode, targetParentId } }),
  writeExportFile: (path: string, content: string) => call<void>('write_export_file', { path, content }),
};
