import { useMemo, useState } from 'react';
import { formatDuration } from '../domain/tree';
import { statusLabels, type ActiveTimer, type NodeItem, type StudySession } from '../types';

interface NodeDetailProps {
  node: NodeItem | null;
  sessions: StudySession[];
  activeTimer: ActiveTimer | null;
  now: number;
  onUpdate: (id: string, patch: Partial<NodeItem>) => Promise<void>;
  onStart: (id: string) => void;
  onStop: () => void;
  onManualSession: (id: string, minutes: number, note: string) => Promise<void>;
  onDelete: (id: string) => void;
}

export function NodeDetail({ node, sessions, activeTimer, now, onUpdate, onStart, onStop, onManualSession, onDelete }: NodeDetailProps) {
  const [note, setNote] = useState(node?.note ?? '');
  const [minutes, setMinutes] = useState('');
  const [sessionNote, setSessionNote] = useState('');
  const directSessions = useMemo(() => sessions.filter((session) => session.nodeId === node?.id), [sessions, node?.id]);
  if (!node) return <section className="detail-panel empty-detail"><h2>选择一个节点</h2><p>从左侧知识树选择节点，或创建你的第一个复习主题。</p></section>;
  const timerSeconds = activeTimer?.nodeId === node.id
    ? Math.max(0, Math.floor((now - new Date(activeTimer.startedAt).getTime()) / 1000) + activeTimer.accumulatedSeconds)
    : 0;
  const submitManual = async (event: React.FormEvent) => {
    event.preventDefault();
    const value = Number(minutes);
    if (!Number.isInteger(value) || value <= 0) return;
    await onManualSession(node.id, value, sessionNote);
  };
  return (
    <section className="detail-panel" key={node.id}>
      <div className="detail-heading">
        <div><label htmlFor="node-title">标题</label><input id="node-title" className="title-input" defaultValue={node.title} onBlur={(event) => void onUpdate(node.id, { title: event.target.value })} /></div>
        <button className="danger-button" onClick={() => onDelete(node.id)}>删除节点</button>
      </div>
      <div className="field-grid">
        <label>状态<select value={node.status} onChange={(event) => void onUpdate(node.id, { status: event.target.value as NodeItem['status'] })}>
          {Object.entries(statusLabels).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
        </select></label>
        <label>进度模式<select value={node.progressMode} onChange={(event) => void onUpdate(node.id, { progressMode: event.target.value as NodeItem['progressMode'] })}>
          <option value="manual">手动设置</option><option value="children">按子节点汇总</option>
        </select></label>
        <label>自身进度<input type="number" min="0" max="100" value={node.ownProgress} onChange={(event) => void onUpdate(node.id, { ownProgress: Number(event.target.value) })} /></label>
        <div className="read-field"><span>展示进度</span><strong>{node.calculatedProgress}%</strong></div>
      </div>
      <label className="full-field">备注（纯文本 / Markdown）
        <textarea value={note} placeholder="记录本次复习重点、易错点或下次计划…" onChange={(event) => setNote(event.target.value)} onBlur={() => { if (note !== node.note) void onUpdate(node.id, { note }); }} />
      </label>
      <section className="time-card">
        <div><span>当前节点</span><strong>{formatDuration(node.directSeconds)}</strong></div>
        <div><span>包含所有子节点</span><strong>{formatDuration(node.totalSeconds)}</strong></div>
        {activeTimer ? (
          activeTimer.nodeId === node.id ? <button className="primary-button" onClick={onStop}>停止计时（{formatDuration(timerSeconds)}）</button> : <p className="timer-notice">另一个节点正在计时；停止后才能开始新的计时。</p>
        ) : <button className="primary-button" onClick={() => onStart(node.id)}>开始学习</button>}
      </section>
      <form className="manual-form" onSubmit={(event) => void submitManual(event)}>
        <h3>手动补录</h3>
        <input aria-label="补录分钟数" type="number" min="1" step="1" value={minutes} onChange={(event) => setMinutes(event.target.value)} placeholder="分钟数" required />
        <input aria-label="补录说明" value={sessionNote} onChange={(event) => setSessionNote(event.target.value)} placeholder="简短说明（可选）" />
        <button type="submit">保存时长</button>
      </form>
      <section className="session-list"><h3>最近学习记录</h3>
        {directSessions.length === 0 ? <p className="muted">暂无直接关联的学习记录。</p> : directSessions.slice(0, 8).map((session) => <div className="session-row" key={session.id}><span>{new Date(session.endedAt).toLocaleString('zh-CN')}</span><strong>{formatDuration(session.durationSeconds)}</strong><em>{session.note || '无说明'}</em></div>)}
      </section>
    </section>
  );
}
