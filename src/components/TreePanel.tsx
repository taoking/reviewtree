import { useEffect, useRef, useState } from 'react';
import { formatDuration } from '../domain/tree';
import type { VisibleNode } from '../domain/tree';
import { statusLabels } from '../types';

interface TreePanelProps {
  rows: VisibleNode[];
  selectedId: string | null;
  onSelect: (id: string) => void;
  onToggle: (id: string) => void;
  onCreateChild: (id: string) => void;
  onRename: (id: string, title: string) => Promise<void>;
  onDropOn: (draggedId: string, targetId: string) => void;
}

export function TreePanel({ rows, selectedId, onSelect, onToggle, onCreateChild, onRename, onDropOn }: TreePanelProps) {
  const [editingId, setEditingId] = useState<string | null>(null);
  const [draft, setDraft] = useState('');
  const inputRef = useRef<HTMLInputElement>(null);
  useEffect(() => { if (editingId) inputRef.current?.focus(); }, [editingId]);

  const saveRename = async () => {
    if (!editingId) return;
    const id = editingId;
    setEditingId(null);
    await onRename(id, draft);
  };

  if (rows.length === 0) {
    return <div className="empty-tree"><p>还没有知识节点</p><button onClick={() => onCreateChild('')}>创建第一个节点</button></div>;
  }
  return (
    <div className="tree-list" role="tree" aria-label="知识树">
      {rows.map(({ node, level, hasChildren }) => (
        <div
          className={`tree-row ${node.id === selectedId ? 'selected' : ''}`}
          style={{ paddingLeft: `${12 + level * 22}px` }}
          role="treeitem"
          aria-selected={node.id === selectedId}
          aria-expanded={hasChildren ? undefined : undefined}
          key={node.id}
          draggable
          onDragStart={(event) => event.dataTransfer.setData('text/plain', node.id)}
          onDragOver={(event) => event.preventDefault()}
          onDrop={(event) => {
            event.preventDefault();
            const draggedId = event.dataTransfer.getData('text/plain');
            if (draggedId && draggedId !== node.id) onDropOn(draggedId, node.id);
          }}
          onClick={() => onSelect(node.id)}
        >
          <button className="tree-toggle" aria-label={hasChildren ? '展开或折叠' : '没有子节点'} disabled={!hasChildren} onClick={(event) => { event.stopPropagation(); onToggle(node.id); }}>
            {hasChildren ? '›' : '·'}
          </button>
          {editingId === node.id ? (
            <input
              ref={inputRef}
              className="inline-title"
              value={draft}
              aria-label="节点标题"
              onClick={(event) => event.stopPropagation()}
              onChange={(event) => setDraft(event.target.value)}
              onBlur={() => void saveRename()}
              onKeyDown={(event) => { if (event.key === 'Enter') void saveRename(); if (event.key === 'Escape') setEditingId(null); }}
            />
          ) : (
            <span className="tree-title" title={node.title} onDoubleClick={() => { setEditingId(node.id); setDraft(node.title); }}>{node.title}</span>
          )}
          <span className={`status-dot ${node.status}`} title={statusLabels[node.status]} aria-label={statusLabels[node.status]} />
          <span className="tree-meta">{node.calculatedProgress}% · {formatDuration(node.totalSeconds)}</span>
          <button className="icon-button row-add" aria-label={`在 ${node.title} 下新建子节点`} title="新建子节点" onClick={(event) => { event.stopPropagation(); onCreateChild(node.id); }}>＋</button>
        </div>
      ))}
    </div>
  );
}
