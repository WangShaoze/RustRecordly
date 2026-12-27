<script setup>
/**
 * 独立悬浮录制条窗口的根组件。
 * 不再依赖主窗口事件来控制录制：所有录制动作直接调用 Rust 后端，
 * 主窗口通过轮询后端状态同步素材登记；跨窗口事件只用于倒计时等 UI 展示。
 */
import { ref, onMounted, onBeforeUnmount } from 'vue'
import FloatingRecorder from './components/FloatingRecorder.vue'
import { listen, invoke, emitTo } from './api'
import { initTheme } from './stores/theme.js'

const state = ref('idle')
const elapsed = ref(0)
const micOn = ref(true)
const systemAudioOn = ref(false)
const cameraOn = ref(false)
const sourceLabel = ref('Screen 1')
const countdownSeconds = ref(Number(localStorage.getItem('recordly:countdown')) || 3)
const countdownValue = ref(0)

const unsubs = []
let stateTimer = null

async function pollState() {
  const s = await invoke('get_recording_state').catch(() => null)
  if (!s) return
  if (s.recording) {
    if (s.countdown_ms > 0) {
      // 倒计时剩余由后端下发，悬浮条自身可见，定时器不会被节流
      countdownValue.value = Math.ceil(s.countdown_ms / 1000)
      if (state.value !== 'recording' && state.value !== 'paused') state.value = 'countdown'
      return
    }
    // 倒计时结束后必须能离开 countdown 态，否则悬浮条会一直停在倒计时画面
    const next = s.paused ? 'paused' : 'recording'
    if (state.value !== next) state.value = next
    elapsed.value = s.elapsed_ms || 0
  } else if (state.value === 'recording' || state.value === 'paused') {
    state.value = 'idle'
    elapsed.value = 0
  }
}

function onKeydown(e) {
  if (e.key === 'Escape' && state.value === 'countdown') cmd('cancel-countdown')
  else if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === 'r') {
    e.preventDefault()
    cmd('toggle-record')
  }
}

onMounted(async () => {
  initTheme()
  window.addEventListener('keydown', onKeydown)
  unsubs.push(await listen('recorder-bar:state', (e) => {
    // 录制状态一律以「后端轮询」为准，这里只接收主窗口传来的设置项。
    // 早前版本会连带接收 p.state，导致主窗口一次迟到的 idle 把悬浮条打回待机态。
    const p = e.payload || {}
    if (p.countdownSeconds !== undefined) countdownSeconds.value = p.countdownSeconds
    if (p.sourceLabel !== undefined) sourceLabel.value = p.sourceLabel
  }))
  await emitTo('main', 'recorder-bar:ready')
  await pollState()
  stateTimer = setInterval(pollState, 200)
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeydown)
  clearInterval(stateTimer)
  unsubs.forEach((fn) => fn && fn())
})

async function cancelCountdown() {
  await invoke('cancel_recording_start').catch(() => false)
  state.value = 'idle'
  countdownValue.value = 0
}

async function togglePause() {
  const current = await invoke('get_recording_state').catch(() => null)
  if (!current?.recording) return
  const command = current.paused ? 'resume_recording' : 'pause_recording'
  await invoke(command).catch(() => false)
  await pollState()
}

async function discardRecording() {
  // 先同步「正在收尾」，避免主窗口轮询在 ffmpeg 退出前恢复录制中心。
  localStorage.setItem('recordly:bar-stopping', '1')
  state.value = 'stopping'
  await emitTo('main', 'recorder-bar:command', { type: 'stopping' })
  await invoke('discard_recording').catch(() => false)
  localStorage.removeItem('recordly:bar-stopping')
  localStorage.setItem('recordly:bar-discard', '1')
  await emitTo('main', 'recorder-bar:finished', { discarded: true })
  await invoke('hide_recorder_bar').catch(() => false)
  state.value = 'idle'
  elapsed.value = 0
}

function idleStartParams() {
  return {
    fps: Number(localStorage.getItem('recordly:fps')) || 30,
    regionEnabled: false,
    region: null,
    mic: localStorage.getItem('recordly:mic') !== '0',
    micDevice: localStorage.getItem('recordly:mic-device') || null,
    systemAudio: false,
    systemAudioDevice: localStorage.getItem('recordly:system-audio-device') || null,
    camera: false,
    cameraDevice: localStorage.getItem('recordly:camera-device') || null,
    cameraPosition: localStorage.getItem('recordly:camera-position') || 'bottomRight',
    cameraShape: localStorage.getItem('recordly:camera-shape') || 'round',
    cameraScale: Number(localStorage.getItem('recordly:camera-scale')) || 1,
    display: null,
    window: null,
    quality: localStorage.getItem('recordly:quality') || 'standard',
    countdown: Number(localStorage.getItem('recordly:countdown')) || 0,
  }
}

async function startIdleRecording() {
  try {
    await invoke('start_recording', { params: idleStartParams() })
    state.value = 'recording'
  } catch (e) {
    const message = typeof e === 'string' ? e : (e?.message || '无法启动录制')
    localStorage.setItem('recordly:bar-error', message)
    await emitTo('main', 'recorder-bar:finished', { path: null, error: message, discarded: false })
    state.value = 'idle'
  }
}

async function stopCurrentRecording() {
  let path = null
  let error = ''
  state.value = 'stopping'
  // 后端退出前持续报告 recording=true，双保险防止录制中心被录进成片。
  localStorage.setItem('recordly:bar-stopping', '1')
  await emitTo('main', 'recorder-bar:command', { type: 'stopping' })
  try {
    path = await invoke('stop_recording')
  } catch (e) {
    error = typeof e === 'string' ? e : (e?.message || '录制封装失败')
    console.error('[bar] stop failed:', e)
  }
  localStorage.removeItem('recordly:bar-stopping')
  localStorage.setItem('recordly:bar-finished-path', path || '')
  if (error) localStorage.setItem('recordly:bar-error', error)
  // 主窗口轮询也会读取 localStorage，事件丢失不会丢失录制结果。
  await emitTo('main', 'recorder-bar:finished', { path, error, discarded: false })
  await invoke('hide_recorder_bar').catch(() => false)
  state.value = 'idle'
  elapsed.value = 0
}

async function toggleRecord() {
  if (state.value === 'countdown') {
    await cancelCountdown()
    return
  }
  if (state.value === 'idle') {
    await startIdleRecording()
    return
  }
  await stopCurrentRecording()
}

async function cmd(type) {
  // 保留给主窗口同步 UI；直接后端调用不依赖该事件是否送达。
  await emitTo('main', 'recorder-bar:command', { type })
  if (type === 'cancel-countdown') await cancelCountdown()
  else if (type === 'toggle-pause') await togglePause()
  else if (type === 'discard-recording') await discardRecording()
  else if (type === 'toggle-record') await toggleRecord()
}
</script>

<template>
  <FloatingRecorder
    window-mode
    :state="state"
    :elapsed="elapsed"
    :mic-on="micOn"
    :system-audio-on="systemAudioOn"
    :camera-on="cameraOn"
    :source-label="sourceLabel"
    :countdown-seconds="countdownSeconds"
    :countdown-value="countdownValue"
    @toggle-record="cmd('toggle-record')"
    @toggle-pause="cmd('toggle-pause')"
    @cancel-countdown="cmd('cancel-countdown')"
    @discard="cmd('discard-recording')"
    @open-main="cmd('open-main')"
    @close="cmd('close')"
  />
</template>

<style>
html, body, #app {
  margin: 0;
  padding: 0;
  width: 100%;
  height: 100%;
  overflow: hidden;
  /* 不透明底色：配合后端 SetWindowRgn 圆角裁切，且能被 WDA_EXCLUDEFROMCAPTURE 真正排除 */
  background: #12141a !important;
}
</style>
