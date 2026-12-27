import { watch } from 'vue'
import {
  micOn, systemAudioOn, cameraOn, countdownSeconds, displayIndex,
  fps, quality, cameraPipPosition, systemAudioDevice, micDevice, cameraDevice,
  cameraPreviewVisible, cameraPipShape, cameraPipScale,
} from '../../stores/tray.js'
import { theme as appTheme } from '../../stores/theme.js'
import { invoke } from '../../api'

/**
 * 悬浮条跟随应用主题：把 light / dark / midnight 传给原生悬浮条，
 * 'system' 需要按系统偏好解析成实际明暗再传。
 */
export function resolveBarTheme() {
  const theme = appTheme.value
  if (theme === 'system') {
    return window.matchMedia?.('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'
  }
  return theme || 'light'
}

/** 显示器显示名：主屏叫「主显示器」，其余按序号命名（顺序与 list_displays 一致） */
function displayLabel(item, index) {
  return item?.primary ? '主显示器' : `显示器 ${index + 1}`
}

export function createBarSettings() {
  /** list_displays 结果缓存：悬浮条上切换录制源时用来生成显示名 */
  let displaysCache = []

  async function loadDisplays() {
    const list = await invoke('list_displays').catch(() => [])
    displaysCache = Array.isArray(list) ? list : []
  }

  /** 把主窗口的录制参数推给原生悬浮条（待机态直接在其上切换参数/开录） */
  async function pushBarSettings() {
    const labels = displaysCache.map((display, index) => displayLabel(display, index))
    const label = displayIndex.value == null
      ? (labels[0] || '主显示器')
      : (labels[displayIndex.value] || `显示器 ${displayIndex.value + 1}`)
    await invoke('set_bar_settings', {
      settings: {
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
      },
    }).catch(() => {})
  }

  return { loadDisplays, pushBarSettings }
}

export function watchBarSettings(pushBarSettings) {
  // 主窗口调整录制参数时实时同步给悬浮条（待机态显示的就是这些值）
  watch([
    micOn, countdownSeconds, displayIndex, fps, quality, systemAudioOn, cameraOn,
    cameraPipPosition, systemAudioDevice, micDevice, cameraDevice, cameraPreviewVisible,
    cameraPipShape, cameraPipScale,
  ], () => { void pushBarSettings() })
}
