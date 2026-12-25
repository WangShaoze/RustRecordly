import { ref, watch, onMounted, onBeforeUnmount } from 'vue'
import {
  trayMode, recState, elapsed, micOn, systemAudioOn, cameraOn,
  countdownSeconds, countdownValue, sourceLabel, lastError,
  startRecording, stopRecording, resetRecording, cancelCountdown,
  addMark, cycleSource, cycleCountdown, registeredAsset, targetCollectionId,
} from '../stores/tray.js'
import { assets, refreshAssets, builtinCollectionId, registerRecording } from '../stores/assets.js'
import { createProjectFromRecording } from '../stores/project.js'
import { listen, invoke, emitTo } from '../api'

export function useRecorderIntegration(currentView) {
  const closeDialog = ref(false)
  const ffmpegStatus = ref(null)
  const trayUnsubs = []
  let barStateTimer = null
  let lastBackendRecording = false
  let finishedPathHandled = ''
  let lastEditorOpenedPath = ''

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
      try { await invoke('show_recorder_bar') } catch (e) { console.warn(e) }
      pushBarState()
      await hideMainWindow()
    } else if (!active && wasActive) {
      try { await invoke('hide_recorder_bar') } catch (e) { console.warn(e) }
      await showMainWindow()
    }
    pushBarState()
  })

  async function onBarCommands() {
    trayUnsubs.push(await listen('recorder-bar:ready', pushBarState))
    trayUnsubs.push(await listen('recorder-bar:finished', async (e) => {
      const p = e.payload || {}
      if (p.discarded) {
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

  function openFinishedRecordingInEditor(asset) {
    if (!asset || !asset.path || lastEditorOpenedPath === asset.path) return
    lastEditorOpenedPath = asset.path
    createProjectFromRecording(asset)
    currentView.value = 'editor'
  }

  async function onBarFinished(path) {
    recState.value = 'done'
    trayMode.value = false
    if (!path) return
    if (finishedPathHandled === path) return
    finishedPathHandled = path
    const asset = registerRecording(path, targetCollectionId.value)
    if (asset) {
      await refreshAssets()
      const real = assets.value.find((a) => a.path === path)
      registeredAsset.value = real || asset
      openFinishedRecordingInEditor(real || asset)
    }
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
