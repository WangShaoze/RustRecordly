import {
  trayMode, recState, micOn, systemAudioOn, cameraOn, countdownSeconds,
  lastError, resetRecording, cancelCountdown, stopRecording, addMark,
  cycleSource, cycleCountdown, displayIndex, cameraPipPosition,
  systemAudioDevice, micDevice, cameraDevice, cameraPreviewVisible,
  cameraPipShape, cameraPipScale,
} from '../../stores/tray.js'
import { listen } from '../../api'
import { showMainWindow } from './mainWindow.js'

function applyBarSettings(event) {
  const payload = event.payload || {}
  if (typeof payload.mic === 'boolean') micOn.value = payload.mic
  if (typeof payload.countdown === 'number') countdownSeconds.value = payload.countdown
  if (typeof payload.displayIndex === 'number' || payload.displayIndex === null) displayIndex.value = payload.displayIndex
  if (typeof payload.systemAudio === 'boolean') systemAudioOn.value = payload.systemAudio
  if (typeof payload.camera === 'boolean') cameraOn.value = payload.camera
  if (typeof payload.systemAudioDevice === 'string' || payload.systemAudioDevice === null) systemAudioDevice.value = payload.systemAudioDevice
  if (typeof payload.micDevice === 'string' || payload.micDevice === null) micDevice.value = payload.micDevice
  if (typeof payload.cameraDevice === 'string' || payload.cameraDevice === null) cameraDevice.value = payload.cameraDevice
  if (typeof payload.cameraPosition === 'string') cameraPipPosition.value = payload.cameraPosition
  if (typeof payload.cameraShape === 'string') cameraPipShape.value = payload.cameraShape
  if (typeof payload.cameraScale === 'number') cameraPipScale.value = payload.cameraScale
  if (typeof payload.cameraPreviewVisible === 'boolean') cameraPreviewVisible.value = payload.cameraPreviewVisible
}

function handleCloseCommand() {
  if (recState.value === 'countdown') cancelCountdown()
  else if (recState.value === 'recording' || recState.value === 'paused') stopRecording()
  else resetRecording()
}

const commandHandlers = {
  'cancel-countdown': cancelCountdown,
  'toggle-mic': () => { micOn.value = !micOn.value },
  'toggle-system-audio': () => { systemAudioOn.value = !systemAudioOn.value },
  'toggle-camera': () => { cameraOn.value = !cameraOn.value },
  'pick-source': cycleSource,
  'pick-countdown': cycleCountdown,
  mark: addMark,
  'open-main': showMainWindow,
}

function handleBarCommand(event, pushBarState) {
  const type = event.payload?.type
  if (type === 'stopping') {
    recState.value = 'stopping'
    return
  }
  if (type === 'close') handleCloseCommand()
  else commandHandlers[type]?.()
  pushBarState()
}

export async function registerRecorderBarListeners(context) {
  const { trayUnsubs, barOpen, pushBarState, onBarFinished } = context
  trayUnsubs.push(await listen('recorder-bar:ready', pushBarState))
  // 悬浮条待机态改参数：回写到主窗口 store
  trayUnsubs.push(await listen('recorder-bar:settings', applyBarSettings))
  // 悬浮条红色录制钮已启动录制：后端状态轮询会接管倒计时/计时
  trayUnsubs.push(await listen('recorder-bar:started', () => { trayMode.value = true }))
  trayUnsubs.push(await listen('recorder-bar:start-failed', (event) => {
    const message = event.payload?.error || ''
    if (message && !message.includes('取消')) lastError.value = message
  }))
  // 倒计时被取消：回到待机态，悬浮条保持显示
  trayUnsubs.push(await listen('recorder-bar:cancel', resetRecording))
  // 悬浮条被收起：恢复主窗口，悬浮条入口标记复位
  trayUnsubs.push(await listen('recorder-bar:close', () => {
    barOpen.value = false
    if (recState.value === 'idle' || recState.value === 'done') resetRecording()
  }))
  trayUnsubs.push(await listen('recorder-bar:finished', async (event) => {
    const payload = event.payload || {}
    if (payload.discarded) {
      barOpen.value = false
      resetRecording()
      return
    }
    if (payload.error) lastError.value = payload.error
    await onBarFinished(payload.path || null)
  }))
  trayUnsubs.push(await listen('recorder-bar:command', (event) => {
    handleBarCommand(event, pushBarState)
  }))
}
