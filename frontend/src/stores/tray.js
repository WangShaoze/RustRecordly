import { ref, computed, watch } from 'vue'
import { invoke } from '../api'
import { fmtDuration } from './assets'

/**
 * 录制会话状态（应用级全局，真实后端版本）
 *
 * 录制由后端 ffmpeg（ddagrab / DXGI Desktop Duplication）执行：start_recording 启动分段录制，
 * pause_recording / resume_recording 通过「收尾当前分段 + 新开分段」实现无空帧暂停，
 * stop_recording 自动拼接所有分段并返回最终视频路径。
 * 前端负责倒计时、计时与悬浮控制条。
 */

// ---------------- 会话参数 ----------------
export const source = ref('screen') // 仅支持全屏；window/region 预留
export const micOn = ref(localStorage.getItem('recordly:mic') !== '0')
export const systemAudioOn = ref(false) // 系统声音：后端通过 dshow 回环设备（立体声混音 / What U Hear）采集
export const systemAudioDevice = ref(localStorage.getItem('recordly:system-audio-device') || null)
export const micDevice = ref(localStorage.getItem('recordly:mic-device') || null)
export const cameraDevice = ref(localStorage.getItem('recordly:camera-device') || null)
export const cameraPreviewVisible = ref(localStorage.getItem('recordly:camera-preview') !== '0')
export const cameraOn = ref(false) // 摄像头画中画：后端用第二个 dshow 视频输入叠加到画面
/** 摄像头画中画：是否显示与位置配置（为后续摄像头支持预留，先持久化） */
export const cameraPipEnabled = ref(localStorage.getItem('recordly:camera-pip') !== '0')
export const cameraPipPosition = ref(localStorage.getItem('recordly:camera-position') || 'bottomRight')
export const cameraPipShape = ref(localStorage.getItem('recordly:camera-shape') || 'round')
export const cameraPipScale = ref(Number(localStorage.getItem('recordly:camera-scale')) || 1)
export const CAMERA_POSITIONS = [
  { id: 'topLeft', label: '左上' },
  { id: 'topCenter', label: '上中' },
  { id: 'topRight', label: '右上' },
  { id: 'middleLeft', label: '左中' },
  { id: 'middleCenter', label: '居中' },
  { id: 'middleRight', label: '右中' },
  { id: 'bottomLeft', label: '左下' },
  { id: 'bottomCenter', label: '下中' },
  { id: 'bottomRight', label: '右下' },
]
export const countdownSeconds = ref(Number(localStorage.getItem('recordly:countdown')) || 3)
export const fps = ref(Number(localStorage.getItem('recordly:fps')) || 30)
export const quality = ref(localStorage.getItem('recordly:quality') || 'standard') // 画质预设
/** 悬浮条选中的显示器序号（null = 主显示器）；与原生悬浮条共享同一份参数 */
export const displayIndex = ref(null)

/** 请求打开待机态悬浮条（由 useRecorderIntegration 执行实际的显示/隐藏） */
export const openBarRequest = ref(0)
export function openRecorderBar() {
  openBarRequest.value += 1
}

// 这几项会被悬浮条直接读取来启动录制（悬浮条是独立窗口，拿不到主窗口的 store）
watch(cameraPipEnabled, (v) => localStorage.setItem('recordly:camera-pip', v ? '1' : '0'))
watch(cameraPipPosition, (v) => localStorage.setItem('recordly:camera-position', v))
watch(cameraPipShape, (v) => localStorage.setItem('recordly:camera-shape', v))
watch(cameraPipScale, (v) => localStorage.setItem('recordly:camera-scale', String(v)))
watch(micOn, (v) => localStorage.setItem('recordly:mic', v ? '1' : '0'))
watch(systemAudioDevice, (v) => localStorage.setItem('recordly:system-audio-device', v || ''))
watch(micDevice, (v) => localStorage.setItem('recordly:mic-device', v || ''))
watch(cameraDevice, (v) => localStorage.setItem('recordly:camera-device', v || ''))
watch(cameraPreviewVisible, (v) => localStorage.setItem('recordly:camera-preview', v ? '1' : '0'))
watch(countdownSeconds, (v) => localStorage.setItem('recordly:countdown', String(v)))
watch(fps, (v) => localStorage.setItem('recordly:fps', String(v)))
watch(quality, (v) => localStorage.setItem('recordly:quality', v))

export const targetCollectionId = ref('')

export const SOURCE_SHORT = {
  screen: 'Screen 1',
  window: 'demo-app.exe',
  region: '区域 (800,450)',
}
export const sourceLabel = computed(() => SOURCE_SHORT[source.value] || 'Screen 1')

// ---------------- 状态机 ----------------
// idle → countdown → recording ⇄ paused → stopping → done
export const recState = ref('idle')
export const elapsed = ref(0)
export const marks = ref([])

/** 托盘模式：主窗口让位，仅保留悬浮控制条 */
export const trayMode = ref(false)

/** 倒计时实时剩余秒数（悬浮条显示用；0 表示不在倒计时） */
export const countdownValue = ref(0)

/** 录制结束后登记的素材（放在全局，因为托盘模式下 RecordView 会被卸载） */
export const registeredAsset = ref(null)

/** 最近一次录制/启动的错误信息（空字符串表示无错误） */
export const lastError = ref('')

let timer = null
let countdownTimer = null
let startedAt = 0
let accumulatedMs = 0
let onFinished = null

export const timeDisplay = computed(() => {
  const total = Math.floor(elapsed.value / 1000)
  const h = String(Math.floor(total / 3600)).padStart(2, '0')
  const m = String(Math.floor((total % 3600) / 60)).padStart(2, '0')
  const s = String(total % 60).padStart(2, '0')
  return `${h}:${m}:${s}`
})

export function startRecording(finished) {
  if (recState.value !== 'idle' && recState.value !== 'done') return
  onFinished = finished || null
  lastError.value = ''
  // 倒计时由后端驱动：主窗口此时是隐藏的，WebView2 会节流隐藏页面的 setTimeout，
  // 前端自己跑倒计时有被冻住、导致录制永远启动不了的风险。
  recState.value = 'countdown'
  countdownValue.value = countdownSeconds.value
  void enterRecording()
}

/** 取消倒计时：原版录制按钮在倒计时期间点击即取消 */
export function cancelCountdown() {
  if (recState.value !== 'countdown') return
  // 通知后端取消倒计时，避免后端在倒计时结束后仍然启动录制
  void invoke('cancel_recording_start').catch(() => false)
  clearTimeout(countdownTimer)
  countdownTimer = null
  countdownValue.value = 0
  recState.value = 'idle'
  trayMode.value = false
  lastError.value = ''
}

/** 把后端返回的 Err 转成可读文案（Tauri v2 的 reject 值就是错误字符串） */
function errorText(e, fallback) {
  if (typeof e === 'string' && e.trim()) return e
  if (e && typeof e === 'object' && typeof e.message === 'string' && e.message.trim()) return e.message
  return fallback
}

async function enterRecording() {
  elapsed.value = 0
  accumulatedMs = 0
  startedAt = Date.now()

  // 后端完成倒计时并真正把 ffmpeg 拉起来后，这个 Promise 才会 resolve
  let path = null
  try {
    path = await invoke('start_recording', {
      params: {
        fps: Number(fps.value) || 30,
        regionEnabled: false,
        region: null,
        mic: micOn.value,
        micDevice: micDevice.value,
        systemAudio: systemAudioOn.value,
        systemAudioDevice: systemAudioDevice.value,
        camera: cameraOn.value,
        cameraDevice: cameraDevice.value,
        cameraPosition: cameraPipPosition.value,
        cameraShape: cameraPipShape.value,
        cameraScale: cameraPipScale.value,
        quality: quality.value,
        countdown: countdownSeconds.value,
        display: displayIndex.value,
        window: null,
      },
    })
  } catch (e) {
    const msg = errorText(e, '无法启动录制')
    if (!msg.includes('取消')) {
      lastError.value = msg
      console.error('[record] start failed:', e)
    }
    recState.value = 'idle'
    trayMode.value = false
    countdownValue.value = 0
    return
  }

  // 后端已确认录制启动成功
  countdownValue.value = 0
  recState.value = 'recording'
  trayMode.value = true
  console.info('[record] started:', path)
}

export async function stopRecording() {
  if (recState.value !== 'recording' && recState.value !== 'paused') return
  clearInterval(timer)
  timer = null
  const cb = onFinished
  onFinished = null
  recState.value = 'stopping'

  let path = null
  try {
    path = await invoke('stop_recording')
  } catch (e) {
    // 后端封装失败时把真实原因带出来，而不是笼统的「未生成视频文件」
    lastError.value = errorText(e, '录制已停止，但未生成视频文件')
    console.error('[record] stop failed:', e)
  }
  const durMs = elapsed.value || accumulatedMs
  recState.value = 'done'
  trayMode.value = false

  if (path) {
    // 停止后后端返回本次录制的项目目录：交给编辑器按工程载入屏幕/摄像头/音轨
    registeredAsset.value = null
    window.dispatchEvent(new CustomEvent('recordly:recording-ready', { detail: { dir: path } }))
  } else {
    registeredAsset.value = null
  }

  if (cb) cb(path, durMs)
}

/** 丢弃录制：停止并删除当前录制，不登记为素材（对齐原版垃圾桶按钮） */
export async function discardRecording() {
  if (recState.value !== 'recording' && recState.value !== 'paused' && recState.value !== 'countdown') return
  clearTimeout(countdownTimer)
  countdownTimer = null
  clearInterval(timer)
  timer = null
  countdownValue.value = 0
  const cb = onFinished
  onFinished = null
  recState.value = 'stopping'
  await invoke('discard_recording').catch(() => false)
  resetRecording()
  if (cb) cb(null, accumulatedMs)
}

/** 暂停：后端收尾当前分段，计时由主窗口轮询后端状态驱动 */
export async function pauseRecording() {
  if (recState.value !== 'recording') return
  const ok = await invoke('pause_recording').catch(() => false)
  if (!ok) {
    lastError.value = '暂停失败，录制仍在继续'
    return
  }
  recState.value = 'paused'
}

/** 恢复：后端新开分段，计时由主窗口轮询后端状态驱动 */
export async function resumeRecording() {
  if (recState.value !== 'paused') return
  const ok = await invoke('resume_recording').catch(() => false)
  if (!ok) {
    lastError.value = '恢复录制失败'
    return
  }
  recState.value = 'recording'
}

export async function togglePause() {
  if (recState.value === 'recording') await pauseRecording()
  else if (recState.value === 'paused') await resumeRecording()
}

export function resetRecording() {
  clearInterval(timer)
  clearTimeout(countdownTimer)
  timer = null
  countdownTimer = null
  recState.value = 'idle'
  elapsed.value = 0
  accumulatedMs = 0
  countdownValue.value = 0
  marks.value = []
  trayMode.value = false
  registeredAsset.value = null
  lastError.value = ''
}

/** 关闭全局完成通知 */
export function clearRegistered() {
  registeredAsset.value = null
}

export function addMark() {
  marks.value.push({ t: timeDisplay.value, at: elapsed.value })
}

export function cycleSource() {
  // 当前版本仅支持全屏录制；保留循环以便悬浮条交互一致
  source.value = source.value === 'screen' ? 'window' : source.value === 'window' ? 'region' : 'screen'
}

export function cycleCountdown() {
  countdownSeconds.value =
    countdownSeconds.value === 3 ? 5 : countdownSeconds.value === 5 ? 10 : countdownSeconds.value === 10 ? 0 : 3
}

// 导出真实时长格式化，供完成通知等处使用
export { fmtDuration as formatDuration }
