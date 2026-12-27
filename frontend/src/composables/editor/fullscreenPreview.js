import { ref, computed } from 'vue'

const CONTROLS_HOTZONE = 104

export function useFullscreenPreview(previewScale, videoAspect) {
  const previewFullscreen = ref(false)
  const controlsVisible = ref(true)

  function onMouseMove(event) {
    if (!previewFullscreen.value) {
      controlsVisible.value = true
      return
    }
    const stage = document.querySelector('.center-stage')
    if (!stage) return
    const rect = stage.getBoundingClientRect()
    controlsVisible.value = event.clientY >= rect.bottom - CONTROLS_HOTZONE
  }

  function syncFullscreenState() {
    previewFullscreen.value = !!document.fullscreenElement
    controlsVisible.value = true
  }

  // 全屏时底图铺满屏幕；普通模式仍按预览缩放并保持画面比例
  const canvasStyle = computed(() => {
    const ratio = videoAspect.value || 16 / 9
    if (previewFullscreen.value) {
      return { width: '100%', height: '100%', aspectRatio: 'auto' }
    }
    return {
      width: `calc(min(100%, 720px) * ${previewScale.value / 100})`,
      aspectRatio: String(ratio),
    }
  })

  function toggleFullscreen() {
    // 全屏整个预览区（含底部播放控制行），只全屏画布会导致播放/暂停按钮不可用
    const stage = document.querySelector('.center-stage')
    if (!stage) return
    if (document.fullscreenElement) document.exitFullscreen?.()
    else stage.requestFullscreen?.().catch(() => {})
  }

  return {
    previewFullscreen, controlsVisible, canvasStyle,
    onMouseMove, syncFullscreenState, toggleFullscreen,
  }
}
