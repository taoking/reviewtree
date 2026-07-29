import { useRef, useState } from 'react';
import type { ImportMode, ImportPreview, NodeItem } from '../types';

interface ImportDialogProps {
  initialFormat: 'json' | 'markdown' | 'csv';
  initialContent?: string;
  selectedNode: NodeItem | null;
  onPreview: (format: string, content: string, mode: ImportMode, targetParentId: string | null) => Promise<ImportPreview>;
  onConfirm: (format: string, content: string, mode: ImportMode, targetParentId: string | null) => Promise<void>;
  onClose: () => void;
}

export function ImportDialog({ initialFormat, initialContent = '', selectedNode, onPreview, onConfirm, onClose }: ImportDialogProps) {
  const [format, setFormat] = useState(initialFormat);
  const [content, setContent] = useState(initialContent);
  const [mode, setMode] = useState<ImportMode>(initialFormat === 'json' ? 'replace' : 'append');
  const [preview, setPreview] = useState<ImportPreview | null>(null);
  const [loading, setLoading] = useState(false);
  const [errorText, setErrorText] = useState('');
  const fileInput = useRef<HTMLInputElement>(null);
  const isJson = format === 'json';
  const changeFormat = (nextFormat: typeof format) => {
    setFormat(nextFormat);
    setMode(nextFormat === 'json' ? 'replace' : 'append');
    setPreview(null);
    setErrorText('');
  };
  const loadFile = async (file: File) => {
    const text = await file.text();
    setContent(text);
    const extension = file.name.split('.').pop()?.toLowerCase();
    if (extension === 'json' || extension === 'csv') changeFormat(extension);
    if (extension === 'md' || extension === 'markdown' || extension === 'txt') changeFormat('markdown');
  };
  const previewImport = async () => {
    setLoading(true);
    try { setPreview(await onPreview(format, content, mode, isJson ? null : selectedNode?.id ?? null)); setErrorText(''); }
    catch (error) { setErrorText(error instanceof Error ? error.message : String(error)); }
    finally { setLoading(false); }
  };
  const confirm = async () => {
    setLoading(true);
    try { await onConfirm(format, content, mode, isJson ? null : selectedNode?.id ?? null); setErrorText(''); }
    catch (error) { setErrorText(error instanceof Error ? error.message : String(error)); }
    finally { setLoading(false); }
  };
  return <div className="modal-backdrop" role="presentation"><section className="modal" role="dialog" aria-modal="true" aria-labelledby="import-title">
    <div className="modal-heading"><h2 id="import-title">{initialContent ? '粘贴大纲' : '导入数据'}</h2><button className="icon-button" onClick={onClose} aria-label="关闭">×</button></div>
    {!initialContent && <><input ref={fileInput} type="file" accept=".json,.md,.markdown,.csv,.txt" hidden onChange={(event) => { const file = event.target.files?.[0]; if (file) void loadFile(file); }} />
      <button onClick={() => fileInput.current?.click()}>选择文件</button></>}
    <label>格式<select value={format} onChange={(event) => changeFormat(event.target.value as typeof format)}><option value="markdown">Markdown 大纲</option><option value="json">JSON 完整备份</option><option value="csv">CSV 节点表</option></select></label>
    {isJson ? <div className="restore-notice"><strong>JSON 是完整备份格式</strong><span>将恢复节点、学习记录和设置。恢复前会自动创建保护备份。</span></div> : <label>导入策略<select value={mode} onChange={(event) => setMode(event.target.value as ImportMode)}><option value="append">仅新增到{selectedNode ? `“${selectedNode.title}”下` : '根目录'}</option>{format === 'csv' && <option value="upsert">按稳定 ID 更新并新增</option>}</select></label>}
    <textarea className="import-text" value={content} onChange={(event) => { setContent(event.target.value); setPreview(null); }} placeholder="粘贴 Markdown 列表、JSON 备份或 CSV 内容" />
    {preview && <div className="import-preview">{isJson ? <><strong>将恢复 {preview.nodeCount} 个节点、{preview.sessionCount} 条学习记录和 {preview.settingsCount} 项设置</strong><span>将替换当前 {preview.replaceExistingNodeCount} 个节点、{preview.replaceExistingSessionCount} 条学习记录和 {preview.replaceExistingSettingsCount} 项设置。</span></> : <><strong>预览：{preview.nodeCount} 个节点，最大 {preview.maxDepth} 层</strong><span>将新增 {preview.createCount}，更新 {preview.updateCount}。学习记录不在此格式中导入。</span></>}{preview.warnings.map((warning) => <p key={warning}>{warning}</p>)}</div>}
    {errorText && <p className="form-error" role="alert">{errorText}</p>}
    <p className="muted">确认前会自动创建完整保护备份；批量写入在一个数据库事务中完成。</p>
    <div className="modal-actions"><button onClick={onClose}>取消</button><button disabled={!content.trim() || loading} onClick={() => void previewImport()}>解析预览</button><button className="primary-button" disabled={!preview || loading} onClick={() => void confirm()}>{isJson ? '确认完整恢复' : '确认导入'}</button></div>
  </section></div>;
}
