export interface CloseRequestEvent {
  preventDefault: () => void;
}

export interface DesktopWindow {
  onCloseRequested: (handler: (event: CloseRequestEvent) => void) => Promise<() => void>;
  close: () => Promise<void>;
}

export async function registerSafeWindowClose(
  window: DesktopWindow,
  flush: () => Promise<boolean>,
  onBlocked: (message: string) => void,
) {
  let closing = false;
  let allowNativeClose = false;
  return window.onCloseRequested((event) => {
    // `window.close()` 会再次触发这个事件。仅放行该次由代码发起的关闭；
    // 用户在保存期间重复点击红色按钮时仍必须保持窗口，避免绕过 flush。
    if (allowNativeClose) return;
    event.preventDefault();
    if (closing) return;
    closing = true;
    void (async () => {
      try {
        if (!await flush()) {
          closing = false;
          onBlocked('备注尚未保存，已阻止关闭。请检查网络或重试保存。');
          return;
        }
        allowNativeClose = true;
        await window.close();
      } catch {
        allowNativeClose = false;
        closing = false;
        onBlocked('关闭窗口时发生错误，请先确认备注已保存后重试。');
      }
    })();
  });
}
