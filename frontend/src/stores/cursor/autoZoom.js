import { zooms, selectedOverlayId } from '../overlays'
import { cursorCfg } from './config.js'
import { telemetryMap } from './telemetry.js'
import { outputDuration } from './motion.js'
import { buildAutoZoomSegments } from './autoZoomSegments.js'

const autoZoomInitKeys = new Set()

export function autoZoomInitKey(clips, projectId) {
  return `${projectId || ''}::${clips.map((c) => `${c.path}:${c.trimStart.toFixed(2)}:${c.trimEnd.toFixed(2)}`).join('|')}`
}

export function shouldAutoInitZoom(clips, projectId) {
  if (!cursorCfg.autoZoomEnabled) return false
  return !autoZoomInitKeys.has(autoZoomInitKey(clips, projectId))
}

export function markAutoZoomInitialized(clips, projectId) {
  autoZoomInitKeys.add(autoZoomInitKey(clips, projectId))
}

export function countTimelineClicks(clips) {
  let offset = 0
  let n = 0
  for (const c of clips) {
    const meta = telemetryMap[c.path]
    const clipClicks = meta?.clicks?.length ? meta.clicks : []
    for (const cl of clipClicks) {
      if (cl.t >= c.trimStart && cl.t <= c.trimEnd) n++
    }
    offset += outputDuration(c)
  }
  return n
}

export function generateAutoZooms(clips, amount = cursorCfg.autoZoomAmount || 1.8) {
  const totalDur = clips.reduce((s, c) => s + outputDuration(c), 0)
  if (totalDur <= 0.2) return 0
  const segments = buildAutoZoomSegments(clips, amount, totalDur)
  if (!segments.length) return 0
  const created = segments.map((segment, i) => ({
    id: `zoom_auto_${Date.now().toString(36)}_${i}`,
    mode: '自动',
    preset: '',
    ...segment,
  }))
  zooms.value = created
  selectedOverlayId.value = null
  return created.length
}
