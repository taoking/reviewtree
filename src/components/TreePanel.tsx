import { useEffect, useRef, useState } from 'react';
import { formatDuration } from '../domain/tree';
import type { VisibleNode } from '../domain/tree';
import { statusLabels } from '../types';

const ROW_HEIGHT = 34;
const OVERSCAN = 8;

export interface CreateRequest {
  id: number;
  parentId: string | null;
}

interface TreePanelProps {
  rows: VisibleNode[];
  selectedId: string | null;
  expanded: Set<string>;
  createRequest: CreateRequest | null;
  onSelect: (id: string) => void;
  onToggle: (id: string) => void;
  onStartCreate: (parentId: string | null) => void;
  onCancelCreate: () => void;
  onCreate: (parentId: string | null, title: string) => Promise<void>;
  onRename: (id: string, title: string) => Promise<void>;
  onDropOn: (draggedId: string, targetId: string) => void;
  onIndent: (id: string, promote: boolean) => void;
  onDelete: (id: string) => void;
}

interface DraftNodeInputProps {
  parentId: string | null;
  level: number;
  onCommit: (title: string, continueCreating: boolean) => Promise<void>;
  onCancel: () => void;
}

function DraftNodeInput({ parentId, level, onCommit, onCancel }: DraftNodeInputProps) {
  const [title, setTitle] = useState('');
  const [errorText, setErrorText] = useState('');
  const [saving, setSaving] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);
  const committingRef = useRef(false);
  const keepDraftOnBlurRef = useRef(false);
  useEffect(() => { inputRef.current?.focus(); inputRef.current?.select(); }, []);
  const commit = async (continueCreating: boolean) => {
    if (committingRef.current) return;
    const trimmed = title.trim();
    if (!trimmed) {
      if (continueCreating) setErrorText('标题不能为空。');
      else onCancel();
      return;
    }
    committingRef.current = true;
    setSaving(true);
    try { await onCommit(trimmed, continueCreating); }
    catch (error) {
      keepDraftOnBlurRef.current = true;
      setErrorText(error instanceof Error ? error.message : String(error));
    }
    finally {
      committingRef.current = false;
      setSaving(false);
    }
  };
  return <div className="tree-row draft-row" style={{ paddingLeft: `${12 + level * 22}px` }}>
    <span className="tree-toggle">·</span>
    <input
      ref={inputRef}
      className="inline-title"
      value={title}
      aria-label="新节点标题"
      placeholder={parentId ? '输入子节点标题' : '输入根节点标题'}
      onChange={(event) => { keepDraftOnBlurRef.current = false; setTitle(event.target.value); setErrorText(''); }}
      onBlur={() => { if (!keepDraftOnBlurRef.current) void commit(false); }}
      onKeyDown={(event) => {
        if (event.key === 'Enter') { event.preventDefault(); void commit(true); }
        if (event.key === 'Escape' && !saving) { event.preventDefault(); onCancel(); }
      }}
      disabled={saving}
    />
    {errorText && <span className="inline-error" role="alert">{errorText}</span>}
  </div>;
}

export function TreePanel({ rows, selectedId, expanded, createRequest, onSelect, onToggle, onStartCreate, onCancelCreate, onCreate, onRename, onDropOn, onIndent, onDelete }: TreePanelProps) {
  const [editingId, setEditingId] = useState<string | null>(null);
  const [draft, setDraft] = useState('');
  const [renameError, setRenameError] = useState('');
  const inputRef = useRef<HTMLInputElement>(null);
  const rowRefs = useRef(new Map<string, HTMLDivElement>());
  const listRef = useRef<HTMLDivElement>(null);
  const rowsRef = useRef(rows);
  const [scrollTop, setScrollTop] = useState(0);
  const [viewportHeight, setViewportHeight] = useState(480);
  useEffect(() => { rowsRef.current = rows; }, [rows]);
  useEffect(() => {
    if (editingId) { inputRef.current?.focus(); inputRef.current?.select(); return; }
    if (!selectedId) return;
    const index = rowsRef.current.findIndex(({ node }) => node.id === selectedId);
    if (index >= 0 && listRef.current) {
      const top = index * ROW_HEIGHT;
      const bottom = top + ROW_HEIGHT;
      if (top < listRef.current.scrollTop || bottom > listRef.current.scrollTop + listRef.current.clientHeight) {
        listRef.current.scrollTop = Math.max(0, top - Math.floor(listRef.current.clientHeight / 2));
      }
    }
    const frame = window.requestAnimationFrame(() => rowRefs.current.get(selectedId)?.focus());
    return () => window.cancelAnimationFrame(frame);
  }, [editingId, selectedId]);
  useEffect(() => {
    const element = listRef.current;
    if (!element) return;
    const resize = () => setViewportHeight(element.clientHeight || 480);
    resize();
    if (typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(resize);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const saveRename = async () => {
    if (!editingId) return;
    const title = draft.trim();
    if (!title) { setRenameError('标题不能为空。'); return; }
    try { await onRename(editingId, title); setEditingId(null); setRenameError(''); }
    catch (error) { setRenameError(error instanceof Error ? error.message : String(error)); }
  };
  const startRename = (id: string, title: string) => { setEditingId(id); setDraft(title); setRenameError(''); };
  const insertAfter = createRequest?.parentId ? rows.findIndex(({ node }) => node.id === createRequest.parentId) : rows.length - 1;
  const draftLevel = createRequest?.parentId ? (rows.find(({ node }) => node.id === createRequest.parentId)?.level ?? 0) + 1 : 0;
  useEffect(() => {
    if (!createRequest || !listRef.current) return;
    const index = createRequest.parentId ? rows.findIndex(({ node }) => node.id === createRequest.parentId) + 1 : rows.length;
    listRef.current.scrollTop = Math.max(0, index * ROW_HEIGHT - Math.floor(listRef.current.clientHeight / 2));
  }, [createRequest, rows]);
  const draftRow = createRequest && <DraftNodeInput key={createRequest.id} parentId={createRequest.parentId} level={draftLevel} onCancel={onCancelCreate} onCommit={async (title, continueCreating) => {
    await onCreate(createRequest.parentId, title);
    if (continueCreating) onStartCreate(createRequest.parentId);
    else onCancelCreate();
  }} />;
  const items: Array<{ kind: 'node'; row: VisibleNode; index: number } | { kind: 'draft'; key: number }> = [];
  rows.forEach((row, index) => {
    items.push({ kind: 'node', row, index });
    if (index === insertAfter && createRequest) items.push({ kind: 'draft', key: createRequest.id });
  });
  if (insertAfter < 0 && createRequest) items.push({ kind: 'draft', key: createRequest.id });
  const start = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN);
  const end = Math.min(items.length, Math.ceil((scrollTop + viewportHeight) / ROW_HEIGHT) + OVERSCAN);

  const onRowKeyDown = (event: React.KeyboardEvent<HTMLDivElement>, index: number) => {
    const { node, hasChildren } = rows[index];
    if (event.key === 'ArrowDown' && rows[index + 1]) { event.preventDefault(); onSelect(rows[index + 1].node.id); }
    else if (event.key === 'ArrowUp' && rows[index - 1]) { event.preventDefault(); onSelect(rows[index - 1].node.id); }
    else if (event.key === 'ArrowRight') {
      event.preventDefault();
      if (hasChildren && !expanded.has(node.id)) onToggle(node.id);
      else if (hasChildren && rows[index + 1]) onSelect(rows[index + 1].node.id);
    } else if (event.key === 'ArrowLeft') {
      event.preventDefault();
      if (hasChildren && expanded.has(node.id)) onToggle(node.id);
      else if (node.parentId) onSelect(node.parentId);
    } else if (event.key === 'Enter') { event.preventDefault(); onStartCreate(node.parentId); }
    else if (event.key === 'Tab') { event.preventDefault(); onIndent(node.id, event.shiftKey); }
    else if (event.key === 'F2') { event.preventDefault(); startRename(node.id, node.title); }
    else if (event.key === 'Delete') { event.preventDefault(); onDelete(node.id); }
    else if (event.key === ' ') { event.preventDefault(); onSelect(node.id); }
  };

  if (rows.length === 0 && !draftRow) {
    return <div className="empty-tree"><p>还没有知识节点</p><button onClick={() => onStartCreate(null)}>创建第一个节点</button></div>;
  }
  return <div ref={listRef} className="tree-list" role="tree" aria-label="知识树" onScroll={(event) => setScrollTop(event.currentTarget.scrollTop)}>
    <div className="tree-virtual-content" style={{ height: `${items.length * ROW_HEIGHT}px` }}>
      <div style={{ transform: `translateY(${start * ROW_HEIGHT}px)` }}>
        {items.slice(start, end).map((item) => {
          if (item.kind === 'draft') return <div key={`draft-${item.key}`}>{draftRow}</div>;
          const { node, level, hasChildren } = item.row;
          const index = item.index;
          return <div key={node.id}>
            <div
        ref={(element) => { if (element) rowRefs.current.set(node.id, element); else rowRefs.current.delete(node.id); }}
        className={`tree-row ${node.id === selectedId ? 'selected' : ''}`}
        style={{ paddingLeft: `${12 + level * 22}px` }}
        role="treeitem"
        aria-level={level + 1}
        aria-selected={node.id === selectedId}
        aria-expanded={hasChildren ? expanded.has(node.id) : undefined}
        tabIndex={node.id === selectedId ? 0 : -1}
        key={node.id}
        draggable
        onKeyDown={(event) => onRowKeyDown(event, index)}
        onDragStart={(event) => event.dataTransfer.setData('text/plain', node.id)}
        onDragOver={(event) => event.preventDefault()}
        onDrop={(event) => { event.preventDefault(); const draggedId = event.dataTransfer.getData('text/plain'); if (draggedId && draggedId !== node.id) onDropOn(draggedId, node.id); }}
        onClick={(event) => { event.currentTarget.focus(); onSelect(node.id); }}
      >
        <button className="tree-toggle" aria-label={hasChildren ? '展开或折叠' : '没有子节点'} disabled={!hasChildren} onClick={(event) => { event.stopPropagation(); onToggle(node.id); }}>{hasChildren ? (expanded.has(node.id) ? '⌄' : '›') : '·'}</button>
        {editingId === node.id ? <span className="inline-editor"><input ref={inputRef} className="inline-title" value={draft} aria-label="节点标题" onClick={(event) => event.stopPropagation()} onChange={(event) => { setDraft(event.target.value); setRenameError(''); }} onBlur={() => void saveRename()} onKeyDown={(event) => { if (event.key === 'Enter') { event.preventDefault(); void saveRename(); } if (event.key === 'Escape') { event.preventDefault(); setEditingId(null); } }} />{renameError && <span className="inline-error" role="alert">{renameError}</span>}</span> : <span className="tree-title" title={node.title} onDoubleClick={() => startRename(node.id, node.title)}>{node.title}</span>}
        <span className={`status-dot ${node.status}`} title={statusLabels[node.status]} aria-label={statusLabels[node.status]} />
        <span className="tree-meta">{node.calculatedProgress}% · {formatDuration(node.totalSeconds)}</span>
        <button className="icon-button row-add" aria-label={`在 ${node.title} 下新建子节点`} title="新建子节点" onClick={(event) => { event.stopPropagation(); onStartCreate(node.id); }}>＋</button>
            </div>
          </div>;
        })}
      </div>
    </div>
  </div>;
}
