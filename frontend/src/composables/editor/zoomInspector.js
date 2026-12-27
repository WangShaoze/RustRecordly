import { ref, computed } from 'vue'
import { clips } from '../../stores/editor.js'
import { zooms, addZoom, removeOverlay } from '../../stores/overlays.js'
import { telemetryMap, samplePos, sourceTimeAt, zoomStateAt } from '../../stores/cursor.js'

function fmtZoom(value) {
  return `${Number(value).toFixed(2).replace(/\.?0+$/, '')}x`
}

function findZoomFocus(start) {
  const focus = { focusX: 0.5, focusY: 0.5 }
  const info = sourceTimeAt(clips.value, start)
  const meta = info && telemetryMap[info.clip.path]
  if (meta?.points?.length) {
    const point = samplePos(meta.points, info.srcT, 0.1)
    if (point) { focus.focusX = point.x; focus.focusY = point.y }
  }
  return focus
}

export function useZoomInspector(options) {
  const { selectedZoom, currentTime, totalDuration, selectOverlay, inspectorVisible } = options
  const zoomAdvanced = ref(false)
  const zoomMagnitudes = [
    { label: '1.25×', value: 1.25 }, { label: '1.5×', value: 1.5 },
    { label: '1.8×', value: 1.8 }, { label: '2.2×', value: 2.2 },
    { label: '3.5×', value: 3.5 }, { label: '5×', value: 5 },
  ]

  function addZoomSegment() {
    const start = Math.min(Math.max(0, currentTime.value), Math.max(0, totalDuration.value - 0.1))
    const focus = findZoomFocus(start)
    const zoom = addZoom({
      start, end: Math.min(totalDuration.value || start + 2, start + 2),
      ...focus, amount: 1.8,
    })
    zoom.mode = '手动'
    selectOverlay(zoom.id)
    inspectorVisible.value = true
  }

  function applyZoomPreset(name) {
    if (!selectedZoom.value) return
    selectedZoom.value.amount = name === '专注' ? 1.25 : 2.2
    selectedZoom.value.preset = name
  }
  function resetZoomAnim() {
    if (!selectedZoom.value) return
    selectedZoom.value.amount = 1.25
    selectedZoom.value.preset = ''
  }
  function deleteZoomClip() { if (selectedZoom.value) removeOverlay(selectedZoom.value.id) }
  function deleteAllZoom() { for (const zoom of [...zooms.value]) removeOverlay(zoom.id) }

  const zoomPreviewStyle = computed(() => {
    const state = zoomStateAt(zooms.value, currentTime.value, 30)
    return {
      transformOrigin: '0 0',
      transform: `translate(${(state.tx * 100).toFixed(4)}%, ${(state.ty * 100).toFixed(4)}%) scale(${state.s.toFixed(5)})`,
    }
  })

  return {
    zoomAdvanced, zoomMagnitudes, zoomPreviewStyle, fmtZoom, addZoomSegment,
    applyZoomPreset, resetZoomAnim, deleteZoomClip, deleteAllZoom,
  }
}
