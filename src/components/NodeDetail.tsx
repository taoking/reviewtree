import { forwardRef, useCallback, useEffect, useImperativeHandle, useRef, useState } from 'react';
import { api } from '../api';
import { formatDuration } from '../domain/tree';
import { statusLabels, type ActiveTimer, type NodeItem, type StudySession } from '../types';

export interface NodeDetailHandle {
  flushNote: () => Promise<boolean>;
}

interface NodeDetailProps {
  node: NodeItem | null;
  activeTimer: ActiveTimer | null;
  now: number;
  onUpdate: (id: string, patch: Partial<NodeItem>) => Promise<NodeItem>;
  onStart: (id: string) => void;
  onStop: () => void;
  onManualSession: (id: string, minutes: number, note: string) => Promise<void>;
  onSessionChanged: () => Promise<void>;
  onDelete: (id: string) => void;
}

type SaveState = 'clean' | 'dirty' | 'saving' | 'saved' | 'error';

function failureMessage(error: unknown) {
  return error instanceof Error ? error.message : String(error);
}

export const NodeDetail = forwardRef<NodeDetailHandle, NodeDetailProps>(function NodeDetail({ node, activeTimer, now, onUpdate, onStart, onStop, onManualSession, onSessionChanged, onDelete }, ref) {
  const [note, setNote] = useState(node?.note ?? '');
  const [noteState, setNoteState] = useState<SaveState>('clean');
  const [noteError, setNoteError] = useState('');
  const [title, setTitle] = useState(node?.title ?? '');
  const [titleState, setTitleState] = useState<SaveState>('clean');
  const [titleError, setTitleError] = useState('');
  const [nodeError, setNodeError] = useState('');
  const [progressDraft, setProgressDraft] = useState(String(node?.ownProgress ?? 0));
  const [progressDirty, setProgressDirty] = useState(false);
  const [minutes, setMinutes] = useState('');
  const [sessionNote, setSessionNote] = useState('');
  const [sessions, setSessions] = useState<StudySession[]>([]);
  const [nextOffset, setNextOffset] = useState<number | null>(null);
  const [sessionsLoading, setSessionsLoading] = useState(false);
  const [sessionsError, setSessionsError] = useState('');
  const [editingSessionId, setEditingSessionId] = useState<string | null>(null);
  const [editingMinutes, setEditingMinutes] = useState('');
  const [editingNote, setEditingNote] = useState('');
  const [sessionActionError, setSessionActionError] = useState('');
  const noteRef = useRef(note);
  const savedNoteRef = useRef(note);
  const queuedNoteRef = useRef<string | null>(null);
  const saveQueueRef = useRef<Promise<void>>(Promise.resolve());
  const noteTimerRef = useRef<number | null>(null);
  const noteGenerationRef = useRef(0);
  const sessionRequestRef = useRef(0);
  const titleSavingRef = useRef(false);
  const nodeId = node?.id ?? null;
  const nodeTitle = node?.title ?? '';
  const nodeNote = node?.note ?? '';
  const nodeOwnProgress = node?.ownProgress ?? 0;
  const nodeSnapshotRef = useRef({ title: nodeTitle, note: nodeNote, ownProgress: nodeOwnProgress });
  const observedNodeTitleRef = useRef(nodeTitle);
  const observedNodeNoteRef = useRef(nodeNote);
  nodeSnapshotRef.current = { title: nodeTitle, note: nodeNote, ownProgress: nodeOwnProgress };

  const clearNoteTimer = useCallback(() => {
    if (noteTimerRef.current !== null) {
      window.clearTimeout(noteTimerRef.current);
      noteTimerRef.current = null;
    }
  }, []);

  const persistNote = useCallback((): Promise<void> => {
    if (!node || noteRef.current === savedNoteRef.current || queuedNoteRef.current === noteRef.current) return saveQueueRef.current;
    const text = noteRef.current;
    const generation = noteGenerationRef.current;
    queuedNoteRef.current = text;
    setNoteState('saving');
    const save = async () => {
      try {
        const updated = await onUpdate(node.id, { note: text });
        if (generation !== noteGenerationRef.current) return;
        savedNoteRef.current = updated.note;
        if (noteRef.current === text) {
          noteRef.current = updated.note;
          queuedNoteRef.current = updated.note;
          setNote(updated.note);
          setNoteState('saved');
          setNoteError('');
        }
      } catch (error) {
        if (queuedNoteRef.current === text) queuedNoteRef.current = null;
        if (noteRef.current === text) {
          setNoteState('error');
          setNoteError(failureMessage(error));
        }
        throw error;
      }
    };
    const queued = saveQueueRef.current.then(save, save);
    saveQueueRef.current = queued.catch(() => undefined);
    return queued;
  }, [node, onUpdate]);

  const flushNote = useCallback(async () => {
    clearNoteTimer();
    try {
      await persistNote();
      await saveQueueRef.current;
      return savedNoteRef.current === noteRef.current;
    } catch {
      return false;
    }
  }, [clearNoteTimer, persistNote]);

  useImperativeHandle(ref, () => ({ flushNote }), [flushNote]);
  useEffect(() => clearNoteTimer, [clearNoteTimer]);

  useEffect(() => {
    const snapshot = nodeSnapshotRef.current;
    clearNoteTimer();
    noteGenerationRef.current += 1;
    noteRef.current = snapshot.note;
    savedNoteRef.current = snapshot.note;
    observedNodeNoteRef.current = snapshot.note;
    observedNodeTitleRef.current = snapshot.title;
    queuedNoteRef.current = null;
    saveQueueRef.current = Promise.resolve();
    titleSavingRef.current = false;
    sessionRequestRef.current += 1;
    setNote(snapshot.note);
    setNoteState('clean');
    setNoteError('');
    setTitle(snapshot.title);
    setTitleState('clean');
    setTitleError('');
    setNodeError('');
    setProgressDraft(String(snapshot.ownProgress));
    setProgressDirty(false);
    setSessions([]);
    setNextOffset(null);
    setSessionsLoading(false);
    setSessionsError('');
    setEditingSessionId(null);
    setSessionActionError('');
  }, [clearNoteTimer, nodeId]);

  useEffect(() => {
    if (!nodeId || nodeNote === observedNodeNoteRef.current) return;
    observedNodeNoteRef.current = nodeNote;
    if (['dirty', 'saving', 'error'].includes(noteState)) return;
    noteRef.current = nodeNote;
    savedNoteRef.current = nodeNote;
    queuedNoteRef.current = null;
    setNote(nodeNote);
  }, [nodeId, nodeNote, noteState]);

  useEffect(() => {
    if (!nodeId || nodeTitle === observedNodeTitleRef.current) return;
    observedNodeTitleRef.current = nodeTitle;
    if (['dirty', 'saving', 'error'].includes(titleState)) return;
    setTitle(nodeTitle);
  }, [nodeId, nodeTitle, titleState]);

  useEffect(() => {
    if (!progressDirty) setProgressDraft(String(nodeOwnProgress));
  }, [nodeId, nodeOwnProgress, progressDirty]);

  const loadSessions = useCallback(async (offset: number, append: boolean) => {
    if (!nodeId) return;
    const request = ++sessionRequestRef.current;
    setSessionsLoading(true);
    setSessionsError('');
    try {
      const page = await api.listNodeSessions(nodeId, offset);
      if (request !== sessionRequestRef.current) return;
      setSessions((current) => append ? [...current, ...page.sessions] : page.sessions);
      setNextOffset(page.nextOffset);
    } catch (error) {
      if (request === sessionRequestRef.current) setSessionsError(failureMessage(error));
    } finally {
      if (request === sessionRequestRef.current) setSessionsLoading(false);
    }
  }, [nodeId]);
  useEffect(() => { void loadSessions(0, false); }, [loadSessions]);

  if (!node) return <section className="detail-panel empty-detail"><h2>选择一个节点</h2><p>从左侧知识树选择节点，或创建你的第一个复习主题。</p></section>;
  const timerSeconds = activeTimer?.nodeId === node.id
    ? Math.max(0, Math.floor((now - new Date(activeTimer.startedAt).getTime()) / 1000) + activeTimer.accumulatedSeconds)
    : 0;
  const submitManual = async (event: React.FormEvent) => {
    event.preventDefault();
    const value = Number(minutes);
    if (!Number.isInteger(value) || value <= 0) return;
    try {
      await onManualSession(node.id, value, sessionNote);
      setMinutes('');
      setSessionNote('');
      await loadSessions(0, false);
    } catch (error) { setSessionActionError(failureMessage(error)); }
  };
  const saveTitle = async () => {
    const next = title.trim();
    if (titleSavingRef.current || next === node.title) return;
    if (!next) { setTitleState('error'); setTitleError('标题不能为空。'); return; }
    titleSavingRef.current = true;
    setTitleState('saving');
    try {
      const updated = await onUpdate(node.id, { title: next });
      setTitle(updated.title);
      setTitleState('saved');
      setTitleError('');
    } catch (error) {
      setTitleState('error');
      setTitleError(failureMessage(error));
    } finally {
      titleSavingRef.current = false;
    }
  };
  const saveProgress = async () => {
    const value = Number(progressDraft);
    if (!progressDirty || !Number.isInteger(value) || value < 0 || value > 100) return;
    if (value === node.ownProgress) {
      setProgressDraft(String(node.ownProgress));
      setProgressDirty(false);
      return;
    }
    try {
      const updated = await onUpdate(node.id, { ownProgress: value });
      setProgressDraft(String(updated.ownProgress));
      setProgressDirty(false);
      setNodeError('');
    } catch (error) { setProgressDraft(String(node.ownProgress)); setProgressDirty(false); setNodeError(failureMessage(error)); }
  };
  const updateNodeField = async (patch: Partial<NodeItem>) => {
    try {
      const updated = await onUpdate(node.id, patch);
      setProgressDraft(String(updated.ownProgress));
      setProgressDirty(false);
      setNodeError('');
    }
    catch (error) { setNodeError(failureMessage(error)); }
  };
  const startSessionEdit = (session: StudySession) => {
    setEditingSessionId(session.id);
    setEditingMinutes(String(Math.max(1, Math.round(session.durationSeconds / 60))));
    setEditingNote(session.note);
    setSessionActionError('');
  };
  const saveSession = async () => {
    if (!editingSessionId) return;
    const durationMinutes = Number(editingMinutes);
    if (!Number.isInteger(durationMinutes) || durationMinutes <= 0) {
      setSessionActionError('时长必须是大于 0 的整数分钟。');
      return;
    }
    try {
      const updated = await api.updateStudySession(editingSessionId, durationMinutes, editingNote);
      setSessions((current) => current.map((session) => session.id === updated.id ? updated : session));
      setEditingSessionId(null);
      await onSessionChanged();
    } catch (error) { setSessionActionError(failureMessage(error)); }
  };
  const removeSession = async (session: StudySession) => {
    if (!window.confirm(`删除 ${formatDuration(session.durationSeconds)} 的学习记录？此操作不可直接撤销。`)) return;
    try {
      await api.deleteStudySession(session.id);
      setSessions((current) => current.filter((item) => item.id !== session.id));
      await onSessionChanged();
    } catch (error) { setSessionActionError(failureMessage(error)); }
  };
  const noteStateLabel = { clean: '', dirty: '未保存', saving: '正在保存…', saved: '已保存', error: '保存失败' }[noteState];
  const titleStateLabel = { clean: '', dirty: '未保存', saving: '正在保存…', saved: '已保存', error: '保存失败' }[titleState];
  return (
    <section className="detail-panel" key={node.id}>
      <div className="detail-heading">
        <div><label htmlFor="node-title">标题</label><input id="node-title" className="title-input" value={title} onChange={(event) => { setTitle(event.target.value); setTitleState('dirty'); setTitleError(''); }} onBlur={() => void saveTitle()} onKeyDown={(event) => { if (event.key === 'Enter') { event.preventDefault(); void saveTitle(); } }} />
          {(titleStateLabel || titleError) && <p className={`field-save-state ${titleState === 'error' ? 'error' : ''}`} role={titleState === 'error' ? 'alert' : 'status'}>{titleError || titleStateLabel}</p>}</div>
        <button className="danger-button" onClick={() => onDelete(node.id)}>删除节点</button>
      </div>
      <div className="field-grid">
        <label>状态<select value={node.status} onChange={(event) => void updateNodeField({ status: event.target.value as NodeItem['status'] })}>
          {Object.entries(statusLabels).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
        </select></label>
        <label>进度模式<select value={node.progressMode} onChange={(event) => void updateNodeField({ progressMode: event.target.value as NodeItem['progressMode'] })}>
          <option value="manual">手动设置</option><option value="children">按子节点汇总</option>
        </select></label>
        <label>自身进度<input type="number" min="0" max="100" value={progressDraft} onChange={(event) => { setProgressDraft(event.target.value); setProgressDirty(true); }} onBlur={() => void saveProgress()} /></label>
        <div className="read-field"><span>展示进度</span><strong>{node.calculatedProgress}%</strong></div>
      </div>
      {nodeError && <p className="form-error" role="alert">{nodeError}</p>}
      <label className="full-field">备注（纯文本 / Markdown）
        <textarea value={note} placeholder="记录本次复习重点、易错点或下次计划…" onChange={(event) => {
          const next = event.target.value;
          noteRef.current = next;
          queuedNoteRef.current = null;
          setNote(next);
          setNoteState('dirty');
          setNoteError('');
          clearNoteTimer();
          noteTimerRef.current = window.setTimeout(() => void flushNote(), 700);
        }} onBlur={() => void flushNote()} />
        {(noteStateLabel || noteError) && <span className={`field-save-state ${noteState === 'error' ? 'error' : ''}`} role={noteState === 'error' ? 'alert' : 'status'}>{noteError || noteStateLabel}{noteState === 'error' && <button type="button" onClick={() => void flushNote()}>重试</button>}</span>}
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
        {sessionActionError && <p className="form-error" role="alert">{sessionActionError}</p>}
        {sessionsError && <p className="form-error" role="alert">{sessionsError} <button type="button" onClick={() => void loadSessions(0, false)}>重试</button></p>}
        {!sessionsLoading && sessions.length === 0 && !sessionsError ? <p className="muted">暂无直接关联的学习记录。</p> : sessions.map((session) => editingSessionId === session.id ? <form className="session-editor" key={session.id} onSubmit={(event) => { event.preventDefault(); void saveSession(); }}><span>{new Date(session.endedAt).toLocaleString('zh-CN')}</span><input aria-label="编辑学习分钟数" type="number" min="1" step="1" value={editingMinutes} onChange={(event) => setEditingMinutes(event.target.value)} /><input aria-label="编辑学习说明" value={editingNote} onChange={(event) => setEditingNote(event.target.value)} /><button type="submit">保存</button><button type="button" onClick={() => setEditingSessionId(null)}>取消</button></form> : <div className="session-row" key={session.id}><span>{new Date(session.endedAt).toLocaleString('zh-CN')}</span><strong>{formatDuration(session.durationSeconds)}</strong><em>{session.note || '无说明'}</em><span className="session-actions"><button type="button" onClick={() => startSessionEdit(session)}>编辑</button><button type="button" className="danger-button" onClick={() => void removeSession(session)}>删除</button></span></div>)}
        {sessionsLoading && <p className="muted">正在加载学习记录…</p>}
        {nextOffset !== null && <button type="button" onClick={() => void loadSessions(nextOffset, true)} disabled={sessionsLoading}>加载更多</button>}
      </section>
    </section>
  );
});
