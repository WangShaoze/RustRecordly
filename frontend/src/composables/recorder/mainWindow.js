async function nativeWindow() {
  try {
    const { getCurrentWindow } = await import('@tauri-apps/api/window')
    return getCurrentWindow()
  } catch { return null }
}

export async function showMainWindow() {
  const window = await nativeWindow()
  if (!window) return
  try { await window.show(); await window.setFocus() } catch (error) { console.warn(error) }
}

export async function hideMainWindow() {
  const window = await nativeWindow()
  if (window) {
    try { await window.hide() } catch (error) { console.warn(error) }
  }
}
