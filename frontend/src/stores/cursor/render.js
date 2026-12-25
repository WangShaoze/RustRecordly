import { zooms } from '../overlays'
import { cursorCfg } from './config.js'
import { activeCursorPresetIndex, getCursorSprite } from './sprites.js'
import { telemetryMap } from './telemetry.js'
import { activeClicksAt, cursorPoseAt, sourceTimeAt, zoomStateAt } from './motion.js'

function hexToRgba(hex, a) {
  const h = String(hex || '#3363b6').replace('#', '')
  const full = h.length === 3 ? h.split('').map((c) => c + c).join('') : h.padEnd(6, '0')
  const r = parseInt(full.slice(0, 2), 16) || 0
  const g = parseInt(full.slice(2, 4), 16) || 0
  const b = parseInt(full.slice(4, 6), 16) || 0
  return `rgba(${r},${g},${b},${Math.max(0, Math.min(1, a))})`
}

export function renderCursorOverlay(ctx, W, H, t, clipList = [], cfg = cursorCfg) {
  ctx.clearRect(0, 0, W, H)
  const zs = zoomStateAt(zooms.value, t, 30)
  const k = H / 1080
  const baseR = (8 + Math.max(0, Math.min(100, cfg.effectSize)) * 0.9) * k
  const fxAlpha = (Math.max(0, Math.min(100, cfg.effectOpacity)) / 100) * 0.85
  const kind = cfg.clickEffect

  if (cfg.clickPlay && kind > 0) {
    const clicks = activeClicksAt(clipList, t, cfg)
    for (const cl of clicks) {
      const cx = (zs.s * cl.x + zs.tx) * W
      const cy = (zs.s * cl.y + zs.ty) * H
      const p = cl.p
      ctx.save()
      ctx.lineCap = 'round'
      if (kind === 1) {
        ctx.fillStyle = hexToRgba(cfg.effectColor, fxAlpha * cl.fade)
        ctx.beginPath()
        ctx.arc(cx, cy, Math.max(1, baseR * 0.42 * (1 - 0.25 * p)), 0, Math.PI * 2)
        ctx.fill()
      } else if (kind === 2) {
        ctx.strokeStyle = hexToRgba(cfg.effectColor, fxAlpha * cl.fade)
        ctx.lineWidth = Math.max(1.5, baseR * 0.2 * (1 - 0.6 * p))
        ctx.beginPath()
        ctx.arc(cx, cy, Math.max(1, baseR * (0.35 + 0.85 * p)), 0, Math.PI * 2)
        ctx.stroke()
      } else if (kind === 3) {
        for (let i = 0; i < 3; i++) {
          const pk = Math.max(0, p - i * 0.16) / (1 - 0.16 * i)
          if (pk <= 0) continue
          ctx.strokeStyle = hexToRgba(cfg.effectColor, fxAlpha * 0.9 * Math.pow(1 - pk, 1.2))
          ctx.lineWidth = Math.max(1, baseR * 0.13 * (1 - 0.5 * pk))
          ctx.beginPath()
          ctx.arc(cx, cy, Math.max(1, baseR * (0.2 + pk)), 0, Math.PI * 2)
          ctx.stroke()
        }
      } else if (kind === 4) {
        const rad = baseR * 1.8
        const grad = ctx.createRadialGradient(cx, cy, 0, cx, cy, rad)
        grad.addColorStop(0, hexToRgba(cfg.effectColor, fxAlpha * cl.fade * 0.65))
        grad.addColorStop(1, hexToRgba(cfg.effectColor, 0))
        ctx.fillStyle = grad
        ctx.beginPath()
        ctx.arc(cx, cy, rad, 0, Math.PI * 2)
        ctx.fill()
        ctx.strokeStyle = hexToRgba(cfg.effectColor, fxAlpha * cl.fade * 0.7)
        ctx.lineWidth = Math.max(1.5, 2 * k)
        ctx.beginPath()
        ctx.arc(cx, cy, rad * 0.75, 0, Math.PI * 2)
        ctx.stroke()
      } else if (kind === 5) {
        const rIn = baseR * (0.25 + 0.55 * p)
        const rOut = baseR * (0.6 + 0.75 * p)
        ctx.strokeStyle = hexToRgba(cfg.effectColor, fxAlpha * cl.fade)
        ctx.lineWidth = Math.max(1.5, baseR * 0.13 * (1 - 0.5 * p))
        for (let i = 0; i < 8; i++) {
          const ang = (i * Math.PI) / 4 + 0.2
          ctx.beginPath()
          ctx.moveTo(cx + rIn * Math.cos(ang), cy + rIn * Math.sin(ang))
          ctx.lineTo(cx + rOut * Math.cos(ang), cy + rOut * Math.sin(ang))
          ctx.stroke()
        }
      } else if (kind === 6) {
        ctx.strokeStyle = hexToRgba(cfg.effectColor, fxAlpha * cl.fade * 0.9)
        ctx.lineWidth = Math.max(1.5, baseR * 0.12)
        ctx.beginPath()
        ctx.arc(cx, cy, Math.max(1, baseR * (0.3 + 0.8 * p)), 0, Math.PI * 2)
        ctx.stroke()
        ctx.lineWidth = Math.max(1, baseR * 0.08)
        ctx.strokeStyle = hexToRgba(cfg.effectColor, fxAlpha * cl.fade * 0.7)
        ctx.beginPath()
        ctx.arc(cx, cy, Math.max(1, baseR * (0.15 + 0.55 * p)), 0, Math.PI * 2)
        ctx.stroke()
      }
      ctx.restore()
    }
  }

  if (!cfg.showCursor) return
  const info = sourceTimeAt(clipList, t)
  if (!info) return
  const meta = telemetryMap[info.clip.path]
  if (!meta?.points?.length) return
  const pose = cursorPoseAt(meta.points, meta.clicks, info.srcT, cfg)
  if (!pose) return
  const sprite = getCursorSprite(activeCursorPresetIndex(cfg))
  const side = (8 + Math.max(0, Math.min(100, cfg.size)) * 0.7) * k * pose.scale
  const px = (zs.s * pose.x + zs.tx) * W
  const py = (zs.s * pose.y + zs.ty) * H
  ctx.save()
  ctx.globalAlpha = pose.alpha
  ctx.drawImage(sprite.canvas, px - sprite.hotspotX * side, py - sprite.hotspotY * side, side, side)
  ctx.restore()
}

export function cursorItemsForExport() {
  const idx = activeCursorPresetIndex(cursorCfg)
  const sprite = getCursorSprite(idx)
  return {
    enabled: true,
    show_cursor: cursorCfg.showCursor,
    size: cursorCfg.size,
    sway: cursorCfg.sway,
    idle_hide: cursorCfg.idleHide,
    click_play: cursorCfg.clickPlay,
    click_effect: cursorCfg.clickEffect,
    effect_color: cursorCfg.effectColor,
    effect_size: cursorCfg.effectSize,
    effect_opacity: cursorCfg.effectOpacity,
    effect_duration: cursorCfg.effectDuration,
    click_zoom: cursorCfg.clickZoom,
    click_zoom_strength: cursorCfg.clickZoomStrength,
    bounce_speed: cursorCfg.bounceSpeed,
    sprite_w: sprite.w,
    sprite_h: sprite.h,
    hotspot_x: sprite.hotspotX,
    hotspot_y: sprite.hotspotY,
    sprite_b64: sprite.rgbaB64,
  }
}
