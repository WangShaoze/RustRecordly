import { zooms, selectedOverlayId } from '../overlays'
import { cursorCfg } from './config.js'
import { telemetryMap } from './telemetry.js'
import { outputDuration } from './motion.js'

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
    if (meta?.clicks?.length) {
      for (const cl of meta.clicks) {
        if (cl.t >= c.trimStart && cl.t <= c.trimEnd) n++
      }
    }
    offset += outputDuration(c)
  }
  return n
}

export function generateAutoZooms(clips, amount = cursorCfg.autoZoomAmount || 1.8) {
  const totalDur = clips.reduce((s, c) => s + outputDuration(c), 0)
  if (totalDur <= 0.2) return 0
  const clicks = []
  let offset = 0
  for (const c of clips) {
    const meta = telemetryMap[c.path]
    const speed = c.speed || 1
    if (meta?.clicks?.length) {
      for (const cl of meta.clicks) {
        if (cl.t < c.trimStart || cl.t > c.trimEnd) continue
        clicks.push({
          t: offset + (cl.t - c.trimStart) / speed,
          x: Math.max(0, Math.min(1, cl.x)),
          y: Math.max(0, Math.min(1, cl.y)),
        })
      }
    }
    offset += outputDuration(c)
  }
  if (!clicks.length) return 0
  clicks.sort((a, b) => a.t - b.t)

  const clusters = []
  for (const c of clicks) {
    const cur = clusters[clusters.length - 1]
    if (cur) {
      const prev = cur.items[cur.items.length - 1]
      const meanX = cur.sx / cur.items.length
      const meanY = cur.sy / cur.items.length
      const dist = Math.hypot(c.x - meanX, c.y - meanY)
      const lastDist = Math.hypot(c.x - prev.x, c.y - prev.y)
      if (c.t - prev.t <= 1.6 && (dist <= 0.32 || lastDist <= 0.18)) {
        cur.items.push(c)
        cur.sx += c.x
        cur.sy += c.y
        continue
      }
    }
    clusters.push({ items: [c], sx: c.x, sy: c.y })
  }

  const PRE = 0.35, POST = 1.8, MIN_LEN = 2.0
  const raw = []
  for (const cl of clusters) {
    const tFirst = cl.items[0].t
    const tLast = cl.items[cl.items.length - 1].t
    let start = Math.max(0, tFirst - PRE)
    let end = Math.min(totalDur, Math.max(tLast + POST, start + MIN_LEN))
    if (end - start < MIN_LEN) start = Math.max(0, end - MIN_LEN)
    const lo = 0.5 / amount
    const hi = Math.max(lo, 1 - 0.5 / amount)
    raw.push({
      start,
      end,
      focusX: Math.max(lo, Math.min(hi, cl.sx / cl.items.length)),
      focusY: Math.max(lo, Math.min(hi, cl.sy / cl.items.length)),
      amount,
    })
  }

  const merged = []
  for (const seg of raw) {
    const prev = merged[merged.length - 1]
    if (prev && seg.start < prev.end + 0.4) {
      const dist = Math.hypot(seg.focusX - prev.focusX, seg.focusY - prev.focusY)
      if (seg.start < prev.end || dist < 0.22) {
        prev.end = Math.min(totalDur, Math.max(prev.end, seg.end))
        const w = prev.weight + 1
        prev.focusX = (prev.focusX * prev.weight + seg.focusX) / w
        prev.focusY = (prev.focusY * prev.weight + seg.focusY) / w
        prev.weight = w
        continue
      }
    }
    merged.push({ ...seg, weight: 1 })
  }
  for (const z of merged) delete z.weight

  const created = merged.map((z, i) => ({
    id: `zoom_auto_${Date.now().toString(36)}_${i}`,
    mode: '自动',
    preset: '',
    ...z,
  }))
  zooms.value = created
  selectedOverlayId.value = null
  return created.length
}
