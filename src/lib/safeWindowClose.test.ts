import { describe, expect, it, vi } from 'vitest';
import { registerSafeWindowClose, type CloseRequestEvent, type DesktopWindow } from './safeWindowClose';

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((next) => { resolve = next; });
  return { promise, resolve };
}

describe('registerSafeWindowClose', () => {
  it('同步阻止原生关闭，保存成功后显式关闭窗口', async () => {
    let handler!: (event: CloseRequestEvent) => void;
    const nestedEvent = { preventDefault: vi.fn() };
    const window: DesktopWindow = {
      onCloseRequested: vi.fn(async (next) => { handler = next; return vi.fn(); }),
      close: vi.fn(async () => { handler(nestedEvent); }),
    };
    const event = { preventDefault: vi.fn() };
    await registerSafeWindowClose(window, vi.fn().mockResolvedValue(true), vi.fn());

    handler(event);
    await Promise.resolve();
    await Promise.resolve();

    expect(event.preventDefault).toHaveBeenCalledOnce();
    expect(window.close).toHaveBeenCalledOnce();
    expect(nestedEvent.preventDefault).not.toHaveBeenCalled();
  });

  it('保存失败时保持窗口打开，并提示用户', async () => {
    let handler!: (event: CloseRequestEvent) => void;
    const window: DesktopWindow = {
      onCloseRequested: vi.fn(async (next) => { handler = next; return vi.fn(); }),
      close: vi.fn(),
    };
    const blocked = vi.fn();
    await registerSafeWindowClose(window, vi.fn().mockResolvedValue(false), blocked);

    handler({ preventDefault: vi.fn() });
    await Promise.resolve();
    await Promise.resolve();

    expect(window.close).not.toHaveBeenCalled();
    expect(blocked).toHaveBeenCalledWith(expect.stringContaining('备注尚未保存'));
  });

  it('关闭进行中仍阻止重复的红色按钮请求', async () => {
    let handler!: (event: CloseRequestEvent) => void;
    const saved = deferred<boolean>();
    const window: DesktopWindow = {
      onCloseRequested: vi.fn(async (next) => { handler = next; return vi.fn(); }),
      close: vi.fn(),
    };
    const flush = vi.fn(() => saved.promise);
    await registerSafeWindowClose(window, flush, vi.fn());

    const firstEvent = { preventDefault: vi.fn() };
    const duplicateEvent = { preventDefault: vi.fn() };
    handler(firstEvent);
    handler(duplicateEvent);
    expect(flush).toHaveBeenCalledOnce();
    expect(firstEvent.preventDefault).toHaveBeenCalledOnce();
    expect(duplicateEvent.preventDefault).toHaveBeenCalledOnce();
    saved.resolve(true);
    await Promise.resolve();
    await Promise.resolve();

    expect(window.close).toHaveBeenCalledOnce();
  });
});
