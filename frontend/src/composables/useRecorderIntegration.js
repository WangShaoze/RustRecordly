import { ref, watch, onMounted, onBeforeUnmount } from 'vue'
import {
  trayMode, recState, elapsed, micOn, systemAudioOn, cameraOn,
  countdownSeconds, countdownValue, sourceLabel, lastError,
  startRecording, stopRecording, resetRecording, cancelCountdown,
  addMark, cycleSource, cycleCountdown, registeredAsset, targetCollectionId,
  displayIndex, openBarRequest, fps, quality, cameraPipPosition,
  systemAudioDevice, micDevice, cameraDevice, cameraPreviewVisible,
  cameraPipShape, cameraPipScale,
} from '../stores/tray.js'
import { assets, refreshAssets, builtinCollectionId } from '../stores/assets.js'
import { openRecordingProject } from '../stores/project.js'
import { theme as appTheme } from '../stores/theme.js'
import { listen, invoke, emitTo } from '../api'

/**
 * 悬浮条跟随应用主题：把 light / dark / midnight 传给原生悬浮条，
 * 'system' 需要按系统偏好解析成实际明暗再传。
 */
function resolveBarTheme() {
  const t = appTheme.value
  if (t === 'system') {
    return window.matchMedia?.('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'
  }
  return t || 'light'
}


export function useRecorderIntegration(currentView) {
  const closeDialog = ref(false)
  const ffmpegStatus = ref(null)
  const trayUnsubs = []
  let barStateTimer = null
  let lastBackendRecording = false
  let finishedPathHandled = ''
  let lastEditorOpenedPath = ''
  /** 悬浮条是否作为独立入口显示（待机态由悬浮条自己控制，回到 idle 时不自动收起） */
  const barOpen = ref(false)
  /** list_displays 结果缓存：悬浮条上切换录制源时用来生成显示名 */
  let displaysCache = []

  function onGlobalKeydown(e) {
    const key = e.key.toLowerCase()
    if (e.ctrlKey && e.shiftKey && key === 'r') {
      e.preventDefault()
      if (recState.value === 'countdown') cancelCountdown()
      else if (recState.value === 'recording' || recState.value === 'paused') stopRecording()
      else if (recState.value === 'idle' || recState.value === 'done') startRecording()
      return
    }
    if (trayMode.value && key === 'm') addMark()
  }

  async function nativeWindow() {
    try {
      const { getCurrentWindow } = await import('@tauri-apps/api/window')
      return getCurrentWindow()
    } catch { return null }
  }

  async function showMainWindow() {
    const w = await nativeWindow()
    if (!w) return
    try { await w.show(); await w.setFocus() } catch (e) { console.warn(e) }
  }

  async function hideMainWindow() {
    const w = await nativeWindow()
    if (w) { try { await w.hide() } catch (e) { console.warn(e) } }
  }

  /** 显示器显示名：主屏叫「主显示器」，其余按序号命名（顺序与 list_displays 一致） */
  function displayLabel(item, i) {
    return item?.primary ? '主显示器' : `显示器 ${i + 1}`
  }

  async function loadDisplays() {
    const list = await invoke('list_displays').catch(() => [])
    displaysCache = Array.isArray(list) ? list : []
  }

  /** 把主窗口的录制参数推给原生悬浮条（待机态直接在其上切换参数/开录） */
  async function pushBarSettings() {
    const labels = displaysCache.map((d, i) => displayLabel(d, i))
    const label = displayIndex.value == null
      ? (labels[0] || '主显示器')
      : (labels[displayIndex.value] || `显示器 ${displayIndex.value + 1}`)
    await invoke('set_bar_settings', {
      fps: Number(fps.value) || 30,
      quality: quality.value,
      mic: micOn.value,
      countdown: countdownSeconds.value,
      display: displayIndex.value,
      sourceLabel: label,
      displays: labels,
      systemAudio: systemAudioOn.value,
      systemAudioDevice: systemAudioDevice.value,
      camera: cameraOn.value,
      cameraPosition: cameraPipPosition.value,
      cameraShape: cameraPipShape.value,
      cameraScale: cameraPipScale.value,
      cameraPreviewVisible: cameraPreviewVisible.value,
      micDevice: micDevice.value,
      cameraDevice: cameraDevice.value,
    }).catch(() => {})
  }

  /** 打开待机态悬浮条：主窗口让位，由悬浮条上的红色录制钮真正开始录制 */
  async function openIdleBar() {
    barOpen.value = true
    await pushBarSettings()
    try { await invoke('show_recorder_bar', { theme: resolveBarTheme() }) } catch (e) { console.warn(e) }
    await hideMainWindow()
  }

  function pushBarState() {
    emitTo('recorder-bar', 'recorder-bar:state', {
      state: recState.value,
      elapsed: elapsed.value,
      micOn: micOn.value,
      systemAudioOn: systemAudioOn.value,
      cameraOn: cameraOn.value,
      sourceLabel: sourceLabel.value,
      countdownSeconds: countdownSeconds.value,
      countdownValue: countdownValue.value,
    })
  }

  watch(recState, async (v, old) => {
    const active = v === 'countdown' || v === 'recording' || v === 'paused' || v === 'stopping'
    const wasActive = old === 'countdown' || old === 'recording' || old === 'paused' || old === 'stopping'
    if (active && !wasActive) {
      barOpen.value = true
      await pushBarSettings()
      try { await invoke('show_recorder_bar', { theme: resolveBarTheme() }) } catch (e) { console.warn(e) }
      pushBarState()
      await hideMainWindow()
    } else if (!active && wasActive && !barOpen.value) {
      try { await invoke('hide_recorder_bar') } catch (e) { console.warn(e) }
      await showMainWindow()
    }
    pushBarState()
  })

  // 主窗口调整录制参数时实时同步给悬浮条（待机态显示的就是这些值）
  watch([micOn, countdownSeconds, displayIndex, fps, quality, systemAudioOn, cameraOn, cameraPipPosition, systemAudioDevice, micDevice, cameraDevice, cameraPreviewVisible, cameraPipShape, cameraPipScale], () => { void pushBarSettings() })

  // RecordView「开始录制」→ 先打开待机态悬浮条，由条上的红色圆钮真正开始录制
  watch(openBarRequest, () => { void openIdleBar() })

  // 录制过程中切换主题：把新主题推给原生悬浮条
  watch(appTheme, () => {
    if (['countdown', 'recording', 'paused', 'stopping'].includes(recState.value)) {
      invoke('set_bar_theme', { theme: resolveBarTheme() }).catch(() => {})
    }
  })

  async function onBarCommands() {
    trayUnsubs.push(await listen('recorder-bar:ready', pushBarState))
    // 悬浮条待机态改参数（麦克风/系统声音/摄像头/倒计时/录制源）：回写到主窗口 store
    trayUnsubs.push(await listen('recorder-bar:settings', (e) => {
      const p = e.payload || {}
      if (typeof p.mic === 'boolean') micOn.value = p.mic
      if (typeof p.countdown === 'number') countdownSeconds.value = p.countdown
      if (typeof p.displayIndex === 'number' || p.displayIndex === null) displayIndex.value = p.displayIndex
      if (typeof p.systemAudio === 'boolean') systemAudioOn.value = p.systemAudio
      if (typeof p.camera === 'boolean') cameraOn.value = p.camera
      if (typeof p.systemAudioDevice === 'string' || p.systemAudioDevice === null) systemAudioDevice.value = p.systemAudioDevice
      if (typeof p.micDevice === 'string' || p.micDevice === null) micDevice.value = p.micDevice
      if (typeof p.cameraDevice === 'string' || p.cameraDevice === null) cameraDevice.value = p.cameraDevice
      if (typeof p.cameraPosition === 'string') cameraPipPosition.value = p.cameraPosition
      if (typeof p.cameraShape === 'string') cameraPipShape.value = p.cameraShape
      if (typeof p.cameraScale === 'number') cameraPipScale.value = p.cameraScale
      if (typeof p.cameraPreviewVisible === 'boolean') cameraPreviewVisible.value = p.cameraPreviewVisible
    }))
    // 悬浮条红色录制钮已启动录制：后端状态轮询会接管倒计时/计时
    trayUnsubs.push(await listen('recorder-bar:started', () => {
      trayMode.value = true
    }))
    trayUnsubs.push(await listen('recorder-bar:start-failed', (e) => {
      const msg = e.payload?.error || ''
      if (msg && !msg.includes('取消')) lastError.value = msg
    }))
    // 倒计时被取消：回到待机态，悬浮条保持显示
    trayUnsubs.push(await listen('recorder-bar:cancel', () => {
      resetRecording()
    }))
    // 悬浮条被收起（主界面/关闭按钮）：恢复主窗口，悬浮条入口标记复位
    trayUnsubs.push(await listen('recorder-bar:close', () => {
      barOpen.value = false
      if (recState.value === 'idle' || recState.value === 'done') resetRecording()
    }))
    trayUnsubs.push(await listen('recorder-bar:finished', async (e) => {
      const p = e.payload || {}
      if (p.discarded) {
        barOpen.value = false
        resetRecording()
        return
      }
      if (p.error) lastError.value = p.error
      await onBarFinished(p.path || null)
    }))
    trayUnsubs.push(await listen('recorder-bar:command', (e) => {
      const type = e.payload?.type
      if (type === 'stopping') {
        recState.value = 'stopping'
        return
      }
      if (type === 'cancel-countdown') {
        cancelCountdown()
      } else if (type === 'toggle-mic') micOn.value = !micOn.value
      else if (type === 'toggle-system-audio') systemAudioOn.value = !systemAudioOn.value
      else if (type === 'toggle-camera') cameraOn.value = !cameraOn.value
      else if (type === 'pick-source') cycleSource()
      else if (type === 'pick-countdown') cycleCountdown()
      else if (type === 'mark') addMark()
      else if (type === 'open-main') showMainWindow()
      else if (type === 'close') {
        if (recState.value === 'countdown') cancelCountdown()
        else if (recState.value === 'recording' || recState.value === 'paused') stopRecording()
        else resetRecording()
      }
      pushBarState()
    }))
  }

  /** 录制结束：path 是本次录制的项目目录（屏幕 + 摄像头 + 独立音轨 + 工程文件） */
  async function openRecordingProjectDir(dir) {
    if (!dir) return
    if (lastEditorOpenedPath === dir) return
    lastEditorOpenedPath = dir
    const project = await openRecordingProject(dir)
    if (project) currentView.value = 'editor'
  }

  function openFinishedRecordingInEditor(target) {
    void openRecordingProjectDir(typeof target === 'string' ? target : target?.dir)
  }

  async function onBarFinished(path) {
    barOpen.value = false
    recState.value = 'done'
    trayMode.value = false
    if (!path) return
    if (finishedPathHandled === path) return
    finishedPathHandled = path
    await openRecordingProjectDir(path)
  }

  function toggleRecordingFromTray() {
    if (recState.value === 'countdown') cancelCountdown()
    else if (recState.value === 'recording' || recState.value === 'paused') stopRecording()
    else if (recState.value === 'idle' || recState.value === 'done') startRecording()
  }

  async function keepInTray() {
    closeDialog.value = false
    await hideMainWindow()
  }

  async function exitApplication() {
    closeDialog.value = false
    try { await invoke('exit_app') } catch (e) { console.warn(e) }
  }

  async function refreshFfmpegStatus() {
    const s = await invoke('ffmpeg_status').catch(() => null)
    ffmpegStatus.value = s
    return s
  }

  async function syncBackendRecording() {
    const s = await invoke('get_recording_state').catch(() => null)
    if (!s) return
    if (s.recording) {
      if (s.countdown_ms > 0) {
        countdownValue.value = Math.ceil(s.countdown_ms / 1000)
        if (recState.value !== 'countdown') recState.value = 'countdown'
      } else {
        countdownValue.value = 0
        const next = s.paused ? 'paused' : 'recording'
        if (recState.value !== next && recState.value !== 'stopping') {
          recState.value = next
        }
        if (recState.value === 'recording' || recState.value === 'paused') {
          elapsed.value = s.elapsed_ms || 0
        }
      }
    } else if (
      lastBackendRecording
      && (recState.value === 'recording' || recState.value === 'paused')
      && recState.value !== 'stopping'
      && !localStorage.getItem('recordly:bar-stopping')
    ) {
      const discard = localStorage.getItem('recordly:bar-discard')
      const path = localStorage.getItem('recordly:bar-finished-path')
      const error = localStorage.getItem('recordly:bar-error')
      localStorage.removeItem('recordly:bar-discard')
      localStorage.removeItem('recordly:bar-finished-path')
      localStorage.removeItem('recordly:bar-error')
      if (discard) {
        resetRecording()
      } else {
        if (error) lastError.value = error
        await onBarFinished(path || null)
      }
    }
    lastBackendRecording = s.recording
  }

  onMounted(async () => {
    window.addEventListener('keydown', onGlobalKeydown)
    refreshAssets()
    await refreshFfmpegStatus()
    if (!targetCollectionId.value) targetCollectionId.value = builtinCollectionId()
    await loadDisplays()
    await pushBarSettings()
    trayUnsubs.push(await listen('tray://toggle-recording', toggleRecordingFromTray))
    trayUnsubs.push(await listen('tray://show-window', showMainWindow))
    trayUnsubs.push(await listen('tray://hide-window', hideMainWindow))
    trayUnsubs.push(await listen('app://close-requested', () => { closeDialog.value = true }))
    await onBarCommands()
    window.addEventListener('recordly:recording-ready', onRecordingReadyEvent)
    barStateTimer = setInterval(() => {
      void syncBackendRecording()
      if (['countdown', 'recording', 'paused', 'stopping'].includes(recState.value)) pushBarState()
    }, 200)
  })
  function onRecordingReadyEvent(e) {
    openFinishedRecordingInEditor(e?.detail)
  }

  onBeforeUnmount(() => {
    window.removeEventListener('keydown', onGlobalKeydown)
    window.removeEventListener('recordly:recording-ready', onRecordingReadyEvent)
    clearInterval(barStateTimer)
    trayUnsubs.forEach((fn) => fn && fn())
  })

  return { closeDialog, ffmpegStatus, keepInTray, exitApplication }
}
