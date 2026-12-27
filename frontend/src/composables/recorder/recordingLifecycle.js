import {
  recState, trayMode, countdownValue, elapsed, lastError, resetRecording,
} from '../../stores/tray.js'
import { openRecordingProject } from '../../stores/project.js'
import { invoke } from '../../api'

export function createRecordingLifecycle(currentView, barOpen) {
  let finishedPathHandled = ''
  let lastEditorOpenedPath = ''

  /** 录制结束：path 是本次录制的项目目录（屏幕 + 摄像头 + 独立音轨 + 工程文件） */
  async function openRecordingProjectDir(dir) {
    if (!dir || lastEditorOpenedPath === dir) return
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
    if (!path || finishedPathHandled === path) return
    finishedPathHandled = path
    await openRecordingProjectDir(path)
  }

  return { onBarFinished, openFinishedRecordingInEditor }
}

function applyBackendRecordingState(state) {
  if (state.countdown_ms > 0) {
    countdownValue.value = Math.ceil(state.countdown_ms / 1000)
    if (recState.value !== 'countdown') recState.value = 'countdown'
    return
  }
  countdownValue.value = 0
  const next = state.paused ? 'paused' : 'recording'
  if (recState.value !== next && recState.value !== 'stopping') recState.value = next
  if (recState.value === 'recording' || recState.value === 'paused') {
    elapsed.value = state.elapsed_ms || 0
  }
}

async function finishRecordingFromStorage(onBarFinished) {
  const discard = localStorage.getItem('recordly:bar-discard')
  const path = localStorage.getItem('recordly:bar-finished-path')
  const error = localStorage.getItem('recordly:bar-error')
  localStorage.removeItem('recordly:bar-discard')
  localStorage.removeItem('recordly:bar-finished-path')
  localStorage.removeItem('recordly:bar-error')
  if (discard) {
    resetRecording()
    return
  }
  if (error) lastError.value = error
  await onBarFinished(path || null)
}

export function createBackendRecordingSync(onBarFinished) {
  let lastBackendRecording = false

  return async function syncBackendRecording() {
    const state = await invoke('get_recording_state').catch(() => null)
    if (!state) return
    if (state.recording) {
      applyBackendRecordingState(state)
    } else if (
      lastBackendRecording
      && (recState.value === 'recording' || recState.value === 'paused')
      && recState.value !== 'stopping'
      && !localStorage.getItem('recordly:bar-stopping')
    ) {
      await finishRecordingFromStorage(onBarFinished)
    }
    lastBackendRecording = state.recording
  }
}
