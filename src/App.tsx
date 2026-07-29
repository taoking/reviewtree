import { save } from '@tauri-apps/plugin-dialog';
import { useCallback, useEffect, useMemo, useState } from 'react';
import { api } from './api';
import { NodeDetail } from './components/NodeDetail';
import { TreePanel } from './components/TreePanel';
import { ImportDialog } from './components/ImportDialog';
import { ancestorIds, childrenByParent, formatDuration, visibleNodes } from './domain/tree';
import type { BootstrapData, ImportMode, NodeItem } from './types';

type DialogState = { format: 'json' | 'markdown' | 'csv'; content?: string } | null;

function errorMessage(error: unknown): string {
  return typeof error === 'string' ? error : error instanceof Error ? error.message : '操作失败，请查看本地日志后重试。';
}

function fileName(format: 'json' | 'markdown' | 'csv') {
  const timestamp = new Date().toISOString().replaceAll(':', '').replaceAll('.', '-');
  const suffix = format === 'markdown' ? 'md' : format;
  return format === 'json' ? `reviewtree-backup-${timestamp}.${suffix}` : `reviewtree-export-${timestamp}.${suffix}`;
}

export default function App() {
  const [data, setData] = useState<BootstrapData | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [showCompleted, setShowCompleted] = useState(true);
  const [query, setQuery] = useState('');
  const [results, setResults] = useState<Awaited<ReturnType<typeof api.search>>>([]);
  const [dialog, setDialog] = useState<DialogState>(null);
  const [message, setMessage] = useState('');
  const [now, setNow] = useState(() => Date.now());

  const refresh = useCallback(async (preserveSelection = true) => {
    const next = await api.bootstrap();
    setData(next);
    setExpanded((current) => current.size ? current : new Set(next.nodes.filter((node) => node.parentId === null).map((node) => node.id)));
    setSelectedId((current) => preserveSelection && current && next.nodes.some((node) => node.id === current) ? current : next.nodes[0]?.id ?? null);
  }, []);
  const run = useCallback(async (operation: () => Promise<void>) => {
    try { await operation(); } catch (error) { setMessage(errorMessage(error)); }
  }, []);

  useEffect(() => { const task = window.setTimeout(() => void run(() => refresh(false)), 0); return () => window.clearTimeout(task); }, [refresh, run]);
  useEffect(() => { const timer = window.setInterval(() => setNow(Date.now()), 1000); return () => window.clearInterval(timer); }, []);
  useEffect(() => {
    if (!query.trim()) return;
    const timer = window.setTimeout(() => void run(async () => setResults(await api.search(query))), 180);
    return () => window.clearTimeout(timer);
  }, [query, run]);

  const selectedNode = data?.nodes.find((node) => node.id === selectedId) ?? null;
  const rows = useMemo(() => visibleNodes(data?.nodes ?? [], expanded, showCompleted), [data?.nodes, expanded, showCompleted]);
  const activeTimerNode = data?.activeTimer ? data.nodes.find((node) => node.id === data.activeTimer?.nodeId) : null;

  const select = (id: string) => { setSelectedId(id); setExpanded((current) => new Set([...current, ...ancestorIds(data?.nodes ?? [], id)])); setQuery(''); setResults([]); };
  const toggle = (id: string) => setExpanded((current) => { const next = new Set(current); if (next.has(id)) next.delete(id); else next.add(id); return next; });
  const createNode = async (parentId: string | null, title = '新节点') => {
    const node = await api.createNode(parentId, title);
    if (parentId) setExpanded((current) => new Set(current).add(parentId));
    await refresh(); setSelectedId(node.id);
  };
  const updateNode = async (id: string, patch: Partial<NodeItem>) => { await api.updateNode({ id, ...patch }); await refresh(); };
  const deleteNode = async (id: string) => {
    const summary = await api.deleteSummary(id);
    const confirmed = window.confirm(`将删除 ${summary[0]} 个节点、${summary[1]} 条学习记录（${formatDuration(summary[2])}）。此操作不可直接撤销，是否继续？`);
    if (!confirmed) return;
    const backupPath = await api.deleteNode(id);
    setMessage(`已删除节点。保护备份：${backupPath}`); await refresh(false);
  };
  const moveInto = async (draggedId: string, targetId: string) => {
    const children = childrenByParent(data?.nodes ?? []).get(targetId) ?? [];
    await api.moveNode(draggedId, targetId, children.length); await refresh(); setExpanded((current) => new Set(current).add(targetId));
  };
  const startTimer = async (id: string) => { await api.startTimer(id); await refresh(); };
  const stopTimer = async () => { const note = window.prompt('为本次学习添加简短说明（可留空）：') ?? ''; await api.stopTimer(note); await refresh(); };
  const addManual = async (id: string, minutes: number, note: string) => { await api.addManualSession(id, minutes, note); await refresh(); };
  const exportData = async (format: 'json' | 'markdown' | 'csv') => {
    const content = format === 'json' ? await api.exportJson() : format === 'markdown' ? await api.exportMarkdown() : await api.exportCsv();
    const target = await save({ defaultPath: fileName(format), filters: [{ name: format.toUpperCase(), extensions: [format === 'markdown' ? 'md' : format] }] });
    if (target) { await api.writeExportFile(target, content); setMessage(`已导出到：${target}`); }
  };
  const confirmImport = async (format: string, content: string, mode: ImportMode, targetParentId: string | null) => {
    if (mode === 'replace' && !window.confirm('完整恢复会替换当前全部数据。应用会先创建保护备份，是否继续？')) return;
    const result = await api.runImport(format, content, mode, targetParentId);
    setMessage(`导入完成：新增 ${result.created}，更新 ${result.updated}。保护备份：${result.backupPath}`);
    setDialog(null); await refresh(false);
  };
  const keyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    if ((event.target as HTMLElement).matches('input, textarea, select')) return;
    const currentIndex = rows.findIndex((row) => row.node.id === selectedId);
    const current = rows[currentIndex]?.node;
    if (!current) return;
    if (event.key === 'ArrowDown' && rows[currentIndex + 1]) { event.preventDefault(); select(rows[currentIndex + 1].node.id); }
    if (event.key === 'ArrowUp' && rows[currentIndex - 1]) { event.preventDefault(); select(rows[currentIndex - 1].node.id); }
    if (event.key === 'ArrowRight') { event.preventDefault(); setExpanded((items) => new Set(items).add(current.id)); }
    if (event.key === 'ArrowLeft') { event.preventDefault(); if (expanded.has(current.id)) toggle(current.id); else if (current.parentId) select(current.parentId); }
    if (event.key === 'Enter') { event.preventDefault(); void run(() => createNode(current.parentId)); }
    if (event.key === 'Delete' || event.key === 'Backspace') { event.preventDefault(); void run(() => deleteNode(current.id)); }
    if (event.key === 'Tab') {
      event.preventDefault();
      const siblings = childrenByParent(data?.nodes ?? []).get(current.parentId) ?? [];
      const index = siblings.findIndex((node) => node.id === current.id);
      if (event.shiftKey && current.parentId) {
        const parent = data?.nodes.find((node) => node.id === current.parentId);
        if (parent) void run(async () => { await api.moveNode(current.id, parent.parentId, parent.sortOrder + 1); await refresh(); });
      } else if (!event.shiftKey && index > 0) void run(async () => { await api.moveNode(current.id, siblings[index - 1].id, 0); await refresh(); });
    }
  };

  if (!data) return <main className="loading">正在打开本地数据库…</main>;
  return <main className="app-shell" onKeyDown={keyDown} tabIndex={-1}>
    <header className="topbar"><div className="brand"><strong>ReviewTree</strong><span>本地复习计划</span></div>
      <div className="search-box"><input value={query} onChange={(event) => { setQuery(event.target.value); if (!event.target.value.trim()) setResults([]); }} placeholder="搜索标题或备注" aria-label="搜索标题或备注" />
        {results.length > 0 && <div className="search-results">{results.map((result) => <button key={result.node.id} onClick={() => select(result.node.id)}><strong>{result.node.title}</strong><span>{result.path} · {result.node.calculatedProgress}%</span></button>)}</div>}</div>
      <div className="toolbar"><button onClick={() => void run(() => createNode(null))}>新建根节点</button><button onClick={() => setDialog({ format: 'markdown', content: '' })}>粘贴大纲</button><button onClick={() => setDialog({ format: 'markdown' })}>导入</button><button onClick={() => void run(() => exportData('markdown'))}>导出 MD</button><button onClick={() => void run(() => exportData('csv'))}>导出 CSV</button><button onClick={() => void run(() => exportData('json'))}>完整备份</button></div>
    </header>
    {data.activeTimer && <div className="active-timer"><span>正在学习：{activeTimerNode?.title ?? '已删除节点'}</span><strong>{formatDuration(Math.max(0, Math.floor((now - new Date(data.activeTimer.startedAt).getTime()) / 1000) + data.activeTimer.accumulatedSeconds))}</strong><button onClick={() => void run(stopTimer)}>停止并保存</button><button onClick={() => void run(async () => { if (window.confirm('确定放弃这个未保存的活动计时器？')) { await api.discardTimer(); await refresh(); } })}>放弃</button></div>}
    {message && <div className="notice" role="status">{message}<button onClick={() => setMessage('')} aria-label="关闭提示">×</button></div>}
    <div className="workspace"><aside className="tree-panel"><div className="tree-panel-header"><h1>知识树</h1><label><input type="checkbox" checked={showCompleted} onChange={(event) => setShowCompleted(event.target.checked)} /> 显示已完成</label><span><button onClick={() => setExpanded(new Set(data.nodes.map((node) => node.id)))}>全部展开</button><button onClick={() => setExpanded(new Set())}>全部折叠</button></span></div>
      <TreePanel rows={rows} selectedId={selectedId} onSelect={select} onToggle={toggle} onCreateChild={(id) => void run(() => createNode(id || null))} onRename={(id, title) => run(() => updateNode(id, { title }))} onDropOn={(draggedId, targetId) => void run(() => moveInto(draggedId, targetId))} />
    </aside><NodeDetail key={selectedNode?.id ?? 'empty'} node={selectedNode} sessions={data.sessions} activeTimer={data.activeTimer} now={now} onUpdate={(id, patch) => run(() => updateNode(id, patch))} onStart={(id) => void run(() => startTimer(id))} onStop={() => void run(stopTimer)} onManualSession={(id, minutes, note) => run(() => addManual(id, minutes, note))} onDelete={(id) => void run(() => deleteNode(id))} /></div>
    <footer>数据：{data.appInfo.databasePath}{' · 备份：'}{data.appInfo.backupPath}</footer>
    {dialog && <ImportDialog initialFormat={dialog.format} initialContent={dialog.content} selectedNode={selectedNode} onPreview={async (format, content) => {
      try { return await api.previewImport(format, content); } catch (error) { setMessage(errorMessage(error)); throw error; }
    }} onConfirm={confirmImport} onClose={() => setDialog(null)} />}
  </main>;
}
