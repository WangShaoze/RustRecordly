import { ref, computed, watch, nextTick } from 'vue'
import { clips } from '../../stores/editor.js'
import { captions, annotations, zooms, renderPreview } from '../../stores/overlays.js'
import { cursorCfg, renderCursorOverlay } from '../../stores/cursor.js'

export function usePreviewRendering(currentTime, videoAspect) {
  const previewCanvas = ref(null)
  const cursorCanvas = ref(null)
  const canvasW = 1280
  const canvasH = computed(() => Math.round(1280 / (videoAspect.value || 16 / 9)))

  function redrawOverlays() {
    const canvas = previewCanvas.value
    if (canvas) renderPreview(canvas.getContext('2d'), canvas.width, canvas.height, currentTime.value)
    const cursor = cursorCanvas.value
    if (cursor) {
      renderCursorOverlay(cursor.getContext('2d'), {
        width: cursor.width,
        height: cursor.height,
        time: currentTime.value,
        clipList: clips.value,
      })
    }
  }

  watch(currentTime, () => { nextTick(redrawOverlays) })
  watch([captions, annotations], () => { nextTick(redrawOverlays) }, { deep: true })
  watch([zooms, cursorCfg], () => { nextTick(redrawOverlays) }, { deep: true })
  watch(canvasH, () => { nextTick(redrawOverlays) })

  return { previewCanvas, cursorCanvas, canvasW, canvasH, redrawOverlays }
}
