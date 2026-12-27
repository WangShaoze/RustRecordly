import { cursorCfg } from './config.js'
import { telemetryMap } from './telemetry.js'

export function outputDuration(c) {
  return Math.max(0, (c.trimEnd || 0) - (c.trimStart || 0)) / Math.max(0.05, c.speed || 1)
}

function smoothstep(u) {
  const x = Math.max(0, Math.min(1, u))
  return x * x * (3 - 2 * x)
}

function zoomWeightAt(z, t, fps) {
  const dur = (z.end ?? 0) - (z.start ?? 0)
  if (dur <= 0 || t < z.start - 1 / fps || t > z.end + 1 / fps) return 0
  const on = t * fps
  const startF = Math.round(z.start * fps)
  const endF = Math.round(z.end * fps)
  const rampF = Math.max(1, Math.min(0.35, Math.max(0.06, dur / 3)) * fps)
  const a = Math.max(0, Math.min(1, (on - startF) / rampF))
  const b = Math.max(0, Math.min(1, (endF - on) / rampF))
  return smoothstep(Math.min(a, b))
}

function scaledZoomState(z, w) {
  const amount = Math.max(1, Math.min(5, Number(z.amount) || 1.5))
  const lo = 0.5 / amount
  const hi = Math.max(lo, 1 - 0.5 / amount)
  const fx = Math.max(lo, Math.min(hi, Number(z.focusX ?? 0.5)))
  const fy = Math.max(lo, Math.min(hi, Number(z.focusY ?? 0.5)))
  const s = 1 + (amount - 1) * w
  const uEff = 0.5 + (amount * fx - 0.5) * w
  const vEff = 0.5 + (amount * fy - 0.5) * w
  return { s, tx: 0.5 - uEff, ty: 0.5 - vEff }
}

export function zoomStateAt(zoomList, t, fps = 30) {
  let best = null
  for (const z of zoomList || []) {
    const w = zoomWeightAt(z, t, fps)
    if (w <= 1e-5) continue
    const state = scaledZoomState(z, w)
    if (!best || w > best.w) best = { w, ...state }
  }
  return best ? { s: best.s, tx: best.tx, ty: best.ty } : { s: 1, tx: 0, ty: 0 }
}

export function sourceTimeAt(clips, t) {
  let acc = 0
  for (let i = 0; i < clips.length; i++) {
    const c = clips[i]
    const dur = outputDuration(c)
    if (t >= acc && t < acc + dur) {
      const local = t - acc
      return { index: i, clip: c, srcT: c.trimStart + local * (c.speed || 1), offset: acc }
    }
    acc += dur
  }
  if (clips.length) {
    const c = clips[clips.length - 1]
    const lastOffset = acc - outputDuration(c)
    return { index: clips.length - 1, clip: c, srcT: c.trimEnd, offset: lastOffset }
  }
  return null
}

function windowAverage(points, t, win) {
  const lo = t - win
  const hi = t + win
  let start = 0
  while (start < points.length && points[start].t < lo) start++
  let end = start
  while (end < points.length && points[end].t <= hi) end++
  if (end - start < 2) return null
  let sw = 0
  let sx = 0
  let sy = 0
  for (let i = start; i < end; i++) {
    const p = points[i]
    const w = Math.max(0, 1 - Math.abs(p.t - t) / win)
    sw += w
    sx += w * p.x
    sy += w * p.y
  }
  if (sw > 1e-6) return { x: sx / sw, y: sy / sw }
  return null
}

function interpolatePosition(points, t) {
  let left = 0
  let right = points.length
  while (left < right) {
    const middle = (left + right) >> 1
    if (points[middle].t <= t) left = middle + 1
    else right = middle
  }
  const idx = left
  if (idx === 0) return { x: points[0].x, y: points[0].y }
  if (idx >= points.length) return { x: points[points.length - 1].x, y: points[points.length - 1].y }
  const a = points[idx - 1]
  const b = points[idx]
  const u = Math.max(0, Math.min(1, (t - a.t) / Math.max(1e-6, b.t - a.t)))
  return { x: a.x + (b.x - a.x) * u, y: a.y + (b.y - a.y) * u }
}

export function samplePos(points, t, win) {
  if (!points || !points.length) return null
  if (points.length === 1) return { x: points[0].x, y: points[0].y }
  const averaged = windowAverage(points, t, Math.max(0.01, win))
  if (averaged) return averaged
  return interpolatePosition(points, t)
}

function sampleCursorPosition(points, t, cfg) {
  if (!points || !points.length) return null
  const first = points[0]
  const last = points[points.length - 1]
  if (t < first.t - 0.3 || t > last.t + 0.5) return null
  const win = 0.04 + (Math.max(0, Math.min(100, cfg.sway)) / 100) * 0.2
  return samplePos(points, t, win)
}

function idleAlphaAt(points, pos, t) {
  let j = points.length - 1
  while (j > 0 && points[j].t > t) j--
  while (j > 0) {
    const p = points[j - 1]
    if (t - p.t > 4.0) break
    const dx = p.x - pos.x
    const dy = p.y - pos.y
    if (Math.sqrt(dx * dx + dy * dy) > 0.004) break
    j--
  }
  const idle = Math.max(0, t - points[j].t)
  if (idle > 3.0) return Math.max(0, Math.min(1, 1 - (idle - 3.0) / 0.3))
  return 1
}

function clickBounceScaleAt(clicks, t, cfg) {
  const dur = 0.18 + (1 - Math.max(0, Math.min(100, cfg.bounceSpeed)) / 100) * 0.35
  const strength = (Math.max(0, Math.min(100, cfg.clickZoomStrength)) / 100) * 0.45
  let scale = 1
  for (let i = clicks.length - 1; i >= 0; i--) {
    const dt = t - clicks[i].t
    if (dt < -0.001) continue
    if (dt >= dur) break
    const u = Math.max(0, Math.min(1, dt / dur))
    const env = (1 - u) * (1 - u) * Math.cos(dt * 26)
    scale *= 1 - strength * env
    break
  }
  return scale
}

export function cursorPoseAt(points, clicks, t, cfg = cursorCfg) {
  const pos = sampleCursorPosition(points, t, cfg)
  if (!pos) return null
  let alpha = 1
  if (cfg.idleHide) alpha = idleAlphaAt(points, pos, t)
  let scale = 1
  if (cfg.clickZoom && clicks?.length) scale = clickBounceScaleAt(clicks, t, cfg)
  if (alpha <= 0.001) return null
  return { x: pos.x, y: pos.y, alpha, scale }
}

function createActiveClick(clip, click, offset, timing) {
  if (click.t < clip.trimStart || click.t > clip.trimEnd) return null
  const speed = clip.speed || 1
  const outputTime = offset + (click.t - clip.trimStart) / speed
  const elapsed = timing.time - outputTime
  if (elapsed < 0 || elapsed >= timing.duration) return null
  const progress = elapsed / timing.duration
  return { x: click.x, y: click.y, p: progress, fade: Math.pow(1 - progress, 1.2) }
}

export function activeClicksAt(clips, t, cfg = cursorCfg) {
  if (!cfg.clickPlay || cfg.clickEffect === 0) return []
  const dur = 0.15 + (Math.max(0, Math.min(100, cfg.effectDuration)) / 100) * 1.85
  const timing = { time: t, duration: dur }
  let offset = 0
  const out = []
  for (const clip of clips) {
    const meta = telemetryMap[clip.path]
    const clipClicks = meta?.clicks?.length ? meta.clicks : []
    for (const click of clipClicks) {
      const activeClick = createActiveClick(clip, click, offset, timing)
      if (activeClick) out.push(activeClick)
    }
    offset += outputDuration(clip)
  }
  return out
}
