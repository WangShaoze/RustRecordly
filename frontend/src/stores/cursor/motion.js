import { cursorCfg } from './config.js'
import { telemetryMap } from './telemetry.js'

export function outputDuration(c) {
  return Math.max(0, (c.trimEnd || 0) - (c.trimStart || 0)) / Math.max(0.05, c.speed || 1)
}

function smoothstep(u) {
  const x = Math.max(0, Math.min(1, u))
  return x * x * (3 - 2 * x)
}

export function zoomStateAt(zoomList, t, fps = 30) {
  let best = null
  for (const z of zoomList || []) {
    const dur = (z.end ?? 0) - (z.start ?? 0)
    if (dur <= 0 || t < z.start - 1 / fps || t > z.end + 1 / fps) continue
    const on = t * fps
    const startF = Math.round(z.start * fps)
    const endF = Math.round(z.end * fps)
    const rampF = Math.max(1, Math.min(0.35, Math.max(0.06, dur / 3)) * fps)
    const a = Math.max(0, Math.min(1, (on - startF) / rampF))
    const b = Math.max(0, Math.min(1, (endF - on) / rampF))
    const lin = Math.min(a, b)
    const w = smoothstep(lin)
    if (w <= 1e-5) continue
    const amount = Math.max(1, Math.min(5, Number(z.amount) || 1.5))
    const lo = 0.5 / amount
    const hi = Math.max(lo, 1 - 0.5 / amount)
    const fx = Math.max(lo, Math.min(hi, Number(z.focusX ?? 0.5)))
    const fy = Math.max(lo, Math.min(hi, Number(z.focusY ?? 0.5)))
    const s = 1 + (amount - 1) * w
    const uEff = 0.5 + (amount * fx - 0.5) * w
    const vEff = 0.5 + (amount * fy - 0.5) * w
    if (!best || w > best.w) best = { w, s, tx: 0.5 - uEff, ty: 0.5 - vEff }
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

export function samplePos(points, t, win) {
  if (!points || !points.length) return null
  if (points.length === 1) return { x: points[0].x, y: points[0].y }
  win = Math.max(0.01, win)
  const lo = t - win
  const hi = t + win
  let start = 0
  while (start < points.length && points[start].t < lo) start++
  let end = start
  while (end < points.length && points[end].t <= hi) end++
  if (end - start >= 2) {
    let sw = 0, sx = 0, sy = 0
    for (let i = start; i < end; i++) {
      const p = points[i]
      const w = Math.max(0, 1 - Math.abs(p.t - t) / win)
      sw += w; sx += w * p.x; sy += w * p.y
    }
    if (sw > 1e-6) return { x: sx / sw, y: sy / sw }
  }
  let l = 0, r = points.length
  while (l < r) {
    const m = (l + r) >> 1
    if (points[m].t <= t) l = m + 1
    else r = m
  }
  const idx = l
  if (idx === 0) return { x: points[0].x, y: points[0].y }
  if (idx >= points.length) return { x: points[points.length - 1].x, y: points[points.length - 1].y }
  const a = points[idx - 1], b = points[idx]
  const u = Math.max(0, Math.min(1, (t - a.t) / Math.max(1e-6, b.t - a.t)))
  return { x: a.x + (b.x - a.x) * u, y: a.y + (b.y - a.y) * u }
}

export function cursorPoseAt(points, clicks, t, cfg = cursorCfg) {
  if (!points || !points.length) return null
  const first = points[0], last = points[points.length - 1]
  if (t < first.t - 0.3 || t > last.t + 0.5) return null
  const win = 0.04 + (Math.max(0, Math.min(100, cfg.sway)) / 100) * 0.2
  const pos = samplePos(points, t, win)
  if (!pos) return null
  let alpha = 1
  if (cfg.idleHide) {
    let j = points.length - 1
    while (j > 0 && points[j].t > t) j--
    while (j > 0) {
      const p = points[j - 1]
      if (t - p.t > 4.0) break
      const dx = p.x - pos.x, dy = p.y - pos.y
      if (Math.sqrt(dx * dx + dy * dy) > 0.004) break
      j--
    }
    const idle = Math.max(0, t - points[j].t)
    if (idle > 3.0) alpha = Math.max(0, Math.min(1, 1 - (idle - 3.0) / 0.3))
  }
  let scale = 1
  if (cfg.clickZoom && clicks?.length) {
    const dur = 0.18 + (1 - Math.max(0, Math.min(100, cfg.bounceSpeed)) / 100) * 0.35
    const strength = (Math.max(0, Math.min(100, cfg.clickZoomStrength)) / 100) * 0.45
    for (let i = clicks.length - 1; i >= 0; i--) {
      const dt = t - clicks[i].t
      if (dt < -0.001) continue
      if (dt >= dur) break
      const u = Math.max(0, Math.min(1, dt / dur))
      const env = (1 - u) * (1 - u) * Math.cos(dt * 26)
      scale *= 1 - strength * env
      break
    }
  }
  if (alpha <= 0.001) return null
  return { x: pos.x, y: pos.y, alpha, scale }
}

export function activeClicksAt(clips, t, cfg = cursorCfg) {
  if (!cfg.clickPlay || cfg.clickEffect === 0) return []
  const dur = 0.15 + (Math.max(0, Math.min(100, cfg.effectDuration)) / 100) * 1.85
  let offset = 0
  const out = []
  for (const c of clips) {
    const meta = telemetryMap[c.path]
    const speed = c.speed || 1
    if (meta?.clicks?.length) {
      for (const cl of meta.clicks) {
        if (cl.t < c.trimStart || cl.t > c.trimEnd) continue
        const tClickOut = offset + (cl.t - c.trimStart) / speed
        const dt = t - tClickOut
        if (dt < 0 || dt >= dur) continue
        const p = dt / dur
        out.push({ x: cl.x, y: cl.y, p, fade: Math.pow(1 - p, 1.2) })
      }
    }
    offset += outputDuration(c)
  }
  return out
}
