// Tauri 桥接层：所有后端调用集中在这里；在浏览器 dev 模式下降级为 mock
// 注意：仅靠 import 成功判断是不够的——@tauri-apps/api 已安装时浏览器里也能 import，
// 但 IPC 通道并不存在，调用 invoke 会抛 transformCallback 错误。
// Tauri v2 在注入 IPC 时会设置 window.__TAURI_INTERNALS__，以此作为真实运行环境标志。
const inTauri = typeof window !== "undefined" && !!(window.__TAURI_INTERNALS__ || window.__TAURI__)

let invokeFn = null;
let listenFn = null;
let emitFn = null;
let emitToFn = null;
let convertSrcFn = null;
if (inTauri) {
  try {
    const core = await import("@tauri-apps/api/core");
    invokeFn = core.invoke;
    convertSrcFn = core.convertFileSrc;
  } catch {
    invokeFn = null;
  }
  try {
    const ev = await import("@tauri-apps/api/event");
    listenFn = ev.listen;
    emitFn = ev.emit;
    emitToFn = ev.emitTo;
  } catch {
    listenFn = null;
    emitFn = null;
    emitToFn = null;
  }
}

export const isTauri = !!invokeFn;

export async function invoke(cmd, args = {}) {
  if (!invokeFn) {
    console.warn(`[mock] invoke(${cmd})`, args);
    return null;
  }
  return invokeFn(cmd, args);
}

export async function listen(event, handler) {
  if (!listenFn) return () => {};
  return listenFn(event, handler);
}

export async function emit(event, payload) {
  if (!emitFn) return;
  return emitFn(event, payload);
}

/** 定向发送给指定 WebView 窗口，避免广播在隐藏窗口间丢失 */
export async function emitTo(windowLabel, event, payload) {
  if (emitToFn) return emitToFn(windowLabel, event, payload);
  if (emitFn) return emitFn(event, payload);
}

/** 本地文件 → WebView 可访问的 URL */
export function assetUrl(path) {
  if (!path) return "";
  if (convertSrcFn) return convertSrcFn(path);
  return `file://${path.replace(/\\/g, "/")}`;
}
