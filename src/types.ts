export type NodeStatus = 'not_started' | 'in_progress' | 'completed' | 'paused' | 'skipped';
export type ProgressMode = 'manual' | 'children';

export interface NodeItem {
  id: string;
  parentId: string | null;
  title: string;
  status: NodeStatus;
  ownProgress: number;
  progressMode: ProgressMode;
  note: string;
  sortOrder: number;
  createdAt: string;
  updatedAt: string;
  directSeconds: number;
  totalSeconds: number;
  calculatedProgress: number;
}

export interface StudySession {
  id: string;
  nodeId: string;
  startedAt: string;
  endedAt: string;
  durationSeconds: number;
  note: string;
  createdAt: string;
  updatedAt: string;
}

export interface ActiveTimer {
  nodeId: string;
  startedAt: string;
  accumulatedSeconds: number;
  state: 'running';
  updatedAt: string;
}

export interface AppInfo {
  databasePath: string;
  backupPath: string;
  logPath: string;
}

export interface BootstrapData {
  nodes: NodeItem[];
  activeTimer: ActiveTimer | null;
  appInfo: AppInfo;
}

export interface SessionPage {
  sessions: StudySession[];
  nextOffset: number | null;
}

export interface SearchResult {
  id: string;
  title: string;
  path: string;
  status: NodeStatus;
  calculatedProgress: number;
}

export interface ImportPreview {
  format: 'json' | 'markdown' | 'csv';
  nodeCount: number;
  sessionCount: number;
  settingsCount: number;
  maxDepth: number;
  emptyTitleCount: number;
  updateCount: number;
  createCount: number;
  replaceExistingNodeCount: number;
  replaceExistingSessionCount: number;
  replaceExistingSettingsCount: number;
  warnings: string[];
}

export type ImportMode = 'append' | 'upsert' | 'replace';

export const statusLabels: Record<NodeStatus, string> = {
  not_started: '未开始',
  in_progress: '进行中',
  completed: '已完成',
  paused: '已暂停',
  skipped: '已跳过',
};
