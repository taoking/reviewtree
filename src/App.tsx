import { save } from '@tauri-apps/plugin-dialog';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api } from './api';
import { NodeDetail, type NodeDetailHandle } from './components/NodeDetail';
import { TreePanel, type CreateRequest } from './components/TreePanel';
import { ImportDialog } from './components/ImportDialog';
import { ancestorIds, childrenByParent, formatDuration, visibleNodes } from './domain/tree';
import { registerSafeWindowClose } from './lib/safeWindowClose';
import type { BootstrapData, ImportMode, NodeItem } from './types';

type DialogState = { format: 'json' | 'markdown' | 'csv'; content?: string } | null;

function errorMessage(error: unknown): string {
  return typeof error === 'string' ? error : error instanceof Error ? error.message : '操作失败，请重试；若持续发生，请先导出备份。';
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
  const [createRequest, setCreateRequest] = useState<CreateRequest | null>(null);
  const detailRef = useRef<NodeDetailHandle>(null);
  const createRequestId = useRef(0);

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
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    void (async () => {
      try {
        const listener = await registerSafeWindowClose(
          getCurrentWindow(),
          async () => (await detailRef.current?.flushNote()) ?? true,
          setMessage,
        );
        if (disposed) listener(); else unlisten = listener;
      } catch {
        // 浏览器测试环境没有 Tauri 窗口，忽略即可。
      }
    })();
    return () => { disposed = true; unlisten?.(); };
  }, []);

  const selectedNode = data?.nodes.find((node) => node.id === selectedId) ?? null;
  const rows = useMemo(() => visibleNodes(data?.nodes ?? [], expanded, showCompleted), [data?.nodes, expanded, showCompleted]);
  const activeTimerNode = data?.activeTimer ? data.nodes.find((node) => node.id === data.activeTimer?.nodeId) : null;

  const select = async (id: string) => {
    const saved = (await detailRef.current?.flushNote()) ?? true;
    if (!saved) { setMessage('备注保存失败，已保留当前编辑内容；请重试后再切换节点。'); return; }
    setSelectedId(id);
    setExpanded((current) => new Set([...current, ...ancestorIds(data?.nodes ?? [], id)]));
    setQuery('');
    setResults([]);
  };
  const toggle = (id: string) => setExpanded((current) => { const next = new Set(current); if (next.has(id)) next.delete(id); else next.add(id); return next; });
  const startCreate = (parentId: string | null) => {
    if (parentId) setExpanded((current) => new Set(current).add(parentId));
    setCreateRequest({ id: ++createRequestId.current, parentId });
  };
  const createNode = async (parentId: string | null, title: string) => {
    const saved = (await detailRef.current?.flushNote()) ?? true;
    if (!saved) throw new Error('当前备注尚未保存，请重试后再创建节点。');
    const node = await api.createNode(parentId, title);
    if (parentId) setExpanded((current) => new Set(current).add(parentId));
    await refresh();
    await select(node.id);
  };
  const updateNode = async (id: string, patch: Partial<NodeItem>) => {
    const updated = await api.updateNode({ id, ...patch });
    setData((current) => current ? { ...current, nodes: current.nodes.map((node) => node.id === id ? { ...node, ...updated } : node) } : current);
    if (patch.status !== undefined || patch.ownProgress !== undefined || patch.progressMode !== undefined) await refresh();
    return updated;
  };
  const deleteNode = async (id: string) => {
    const saved = (await detailRef.current?.flushNote()) ?? true;
    if (!saved) throw new Error('当前备注尚未保存，请重试后再删除。');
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
    if (format === 'json' && !window.confirm('JSON 完整恢复将替换当前全部节点、学习记录和设置。恢复前会创建保护备份，是否继续？')) return;
    const result = await api.runImport(format, content, mode, targetParentId);
    setMessage(`导入完成：新增 ${result.created}，更新 ${result.updated}。保护备份：${result.backupPath}`);
    setDialog(null); await refresh(false);
  };
  const indentNode = async (id: string, promote: boolean) => {
    const current = data?.nodes.find((node) => node.id === id);
    if (!current) return;
    const siblings = childrenByParent(data?.nodes ?? []).get(current.parentId) ?? [];
    const index = siblings.findIndex((node) => node.id === current.id);
    if (promote && current.parentId) {
      const parent = data?.nodes.find((node) => node.id === current.parentId);
      if (parent) { await api.moveNode(current.id, parent.parentId, parent.sortOrder + 1); await refresh(); }
    } else if (!promote && index > 0) { await api.moveNode(current.id, siblings[index - 1].id, 0); await refresh(); }
  };

  if (!data) return <main className="loading">正在打开本地数据库…</main>;
  return <main className="app-shell">
    <header className="topbar"><div className="brand"><strong>ReviewTree</strong><span>本地复习计划</span></div>
      <div className="search-box"><input value={query} onChange={(event) => { setQuery(event.target.value); if (!event.target.value.trim()) setResults([]); }} placeholder="搜索标题或备注" aria-label="搜索标题或备注" />
        {results.length > 0 && <div className="search-results">{results.map((result) => <button key={result.id} onClick={() => void select(result.id)}><strong>{result.title}</strong><span>{result.path} · {result.calculatedProgress}%</span></button>)}</div>}</div>
      <div className="toolbar"><button onClick={() => startCreate(null)}>新建根节点</button><button onClick={() => setDialog({ format: 'markdown', content: '' })}>粘贴大纲</button><button onClick={() => setDialog({ format: 'markdown' })}>导入</button><button onClick={() => void run(() => exportData('markdown'))}>导出 MD</button><button onClick={() => void run(() => exportData('csv'))}>导出 CSV</button><button onClick={() => void run(() => exportData('json'))}>完整备份</button></div>
    </header>
    {data.activeTimer && <div className="active-timer"><span>正在学习：{activeTimerNode?.title ?? '已删除节点'}</span><strong>{formatDuration(Math.max(0, Math.floor((now - new Date(data.activeTimer.startedAt).getTime()) / 1000) + data.activeTimer.accumulatedSeconds))}</strong><button onClick={() => void run(stopTimer)}>停止并保存</button><button onClick={() => void run(async () => { if (window.confirm('确定放弃这个未保存的活动计时器？')) { await api.discardTimer(); await refresh(); } })}>放弃</button></div>}
    {message && <div className="notice" role="status">{message}<button onClick={() => setMessage('')} aria-label="关闭提示">×</button></div>}
    <div className="workspace"><aside className="tree-panel"><div className="tree-panel-header"><h1>知识树</h1><label><input type="checkbox" checked={showCompleted} onChange={(event) => setShowCompleted(event.target.checked)} /> 显示已完成</label><span><button onClick={() => setExpanded(new Set(data.nodes.map((node) => node.id)))}>全部展开</button><button onClick={() => setExpanded(new Set())}>全部折叠</button></span></div>
      <TreePanel rows={rows} selectedId={selectedId} expanded={expanded} createRequest={createRequest} onSelect={(id) => void select(id)} onToggle={toggle} onStartCreate={startCreate} onCancelCreate={() => setCreateRequest(null)} onCreate={createNode} onRename={async (id, title) => { await updateNode(id, { title }); }} onDropOn={(draggedId, targetId) => void run(() => moveInto(draggedId, targetId))} onIndent={(id, promote) => void run(() => indentNode(id, promote))} onDelete={(id) => void run(() => deleteNode(id))} />
    </aside><NodeDetail ref={detailRef} key={selectedNode?.id ?? 'empty'} node={selectedNode} activeTimer={data.activeTimer} now={now} onUpdate={updateNode} onStart={(id) => void run(() => startTimer(id))} onStop={() => void run(stopTimer)} onManualSession={addManual} onSessionChanged={() => refresh()} onDelete={(id) => void run(() => deleteNode(id))} /></div>
    <footer>数据：{data.appInfo.databasePath}{' · 备份：'}{data.appInfo.backupPath}</footer>
    {dialog && <ImportDialog initialFormat={dialog.format} initialContent={dialog.content} selectedNode={selectedNode} onPreview={async (format, content, mode, targetParentId) => {
      try { return await api.previewImport(format, content, mode, targetParentId); } catch (error) { setMessage(errorMessage(error)); throw error; }
    }} onConfirm={confirmImport} onClose={() => setDialog(null)} />}
  </main>;
}
