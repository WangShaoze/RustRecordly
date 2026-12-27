import { ref, watch } from 'vue'
import {
  trayMode, recState, elapsed, micOn, systemAudioOn, cameraOn,
  countdownSeconds, countdownValue, sourceLabel, startRecording, stopRecording,
  cancelCountdown, addMark, openBarRequest, togglePause,
} from '../../stores/tray.js'
import { theme as appTheme } from '../../stores/theme.js'
import { listen, invoke, emitTo } from '../../api'
import { createBarSettings, resolveBarTheme, watchBarSettings } from './barSettings.js'
import { hideMainWindow, showMainWindow } from './mainWindow.js'
import { createBackendRecordingSync, createRecordingLifecycle } from './recordingLifecycle.js'
import { registerRecorderBarListeners } from './barEvents.js'

const activeRecordingStates = ['countdown', 'recording', 'paused', 'stopping']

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

function toggleRecordingFromTray() {
  if (recState.value === 'countdown') cancelCountdown()
  else if (recState.value === 'recording' || recState.value === 'paused') stopRecording()
  else if (recState.value === 'idle' || recState.value === 'done') startRecording()
}

function onGlobalKeydown(event) {
  const key = event.key.toLowerCase()
  if (event.ctrlKey && event.shiftKey && key === 'r') {
    event.preventDefault()
    toggleRecordingFromTray()
    return
  }
  // 与设置页文案保持一致：Ctrl+Shift+M 暂停/继续当前录制
  if (event.ctrlKey && event.shiftKey && key === 'm') {
    event.preventDefault()
    if (recState.value === 'recording' || recState.value === 'paused') void togglePause()
    return
  }
  if (trayMode.value && key === 'm') addMark()
}

/** 打开待机态悬浮条：主窗口让位，由悬浮条上的红色录制钮真正开始录制 */
async function openIdleBar(context) {
  context.barOpen.value = true
  await context.pushBarSettings()
  try { await invoke('show_recorder_bar', { theme: resolveBarTheme() }) } catch (error) { console.warn(error) }
  await hideMainWindow()
}

async function syncBarVisibility(context, value, oldValue) {
  const active = activeRecordingStates.includes(value)
  const wasActive = activeRecordingStates.includes(oldValue)
  if (active && !wasActive) {
    context.barOpen.value = true
    await context.pushBarSettings()
    try { await invoke('show_recorder_bar', { theme: resolveBarTheme() }) } catch (error) { console.warn(error) }
    pushBarState()
    await hideMainWindow()
  } else if (!active && wasActive && !context.barOpen.value) {
    try { await invoke('hide_recorder_bar') } catch (error) { console.warn(error) }
    await showMainWindow()
  }
  pushBarState()
}

function watchRecorderBar(context) {
  watch(recState, (value, oldValue) => syncBarVisibility(context, value, oldValue))
  watchBarSettings(context.pushBarSettings)
  // RecordView「开始录制」先打开待机态悬浮条，由条上的红色圆钮真正开始录制
  watch(openBarRequest, () => { void openIdleBar(context) })
  // 录制过程中切换主题：把新主题推给原生悬浮条
  watch(appTheme, () => {
    if (activeRecordingStates.includes(recState.value)) {
      invoke('set_bar_theme', { theme: resolveBarTheme() }).catch(() => {})
    }
  })
}

export function createRecorderBarIntegration({ currentView, closeDialog }) {
  const barOpen = ref(false)
  const settings = createBarSettings()
  const lifecycle = createRecordingLifecycle(currentView, barOpen)
  const context = {
    ...settings,
    ...lifecycle,
    barOpen,
    closeDialog,
    trayUnsubs: [],
    runtime: { barStateTimer: null },
    syncBackendRecording: createBackendRecordingSync(lifecycle.onBarFinished),
    pushBarState,
  }
  context.onRecordingReadyEvent = (event) => {
    context.openFinishedRecordingInEditor(event?.detail)
  }
  watchRecorderBar(context)
  return { ...context, onGlobalKeydown }
}

export async function mountRecorderBar(context) {
  await context.loadDisplays()
  await context.pushBarSettings()
  context.trayUnsubs.push(await listen('tray://toggle-recording', toggleRecordingFromTray))
  context.trayUnsubs.push(await listen('tray://show-window', showMainWindow))
  context.trayUnsubs.push(await listen('tray://hide-window', hideMainWindow))
  context.trayUnsubs.push(await listen('app://close-requested', () => { context.closeDialog.value = true }))
  await registerRecorderBarListeners(context)
  window.addEventListener('recordly:recording-ready', context.onRecordingReadyEvent)
  context.runtime.barStateTimer = setInterval(() => {
    void context.syncBackendRecording()
    if (activeRecordingStates.includes(recState.value)) pushBarState()
  }, 200)
}

export function unmountRecorderBar(context) {
  window.removeEventListener('recordly:recording-ready', context.onRecordingReadyEvent)
  clearInterval(context.runtime.barStateTimer)
  context.trayUnsubs.forEach((unsubscribe) => unsubscribe && unsubscribe())
}
