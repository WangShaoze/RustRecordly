import { activeClicksAt } from './motion.js'

function hexToRgba(hex, alpha) {
  const h = String(hex || '#3363b6').replace('#', '')
  const full = h.length === 3 ? h.split('').map((c) => c + c).join('') : h.padEnd(6, '0')
  const r = parseInt(full.slice(0, 2), 16) || 0
  const g = parseInt(full.slice(2, 4), 16) || 0
  const b = parseInt(full.slice(4, 6), 16) || 0
  return `rgba(${r},${g},${b},${Math.max(0, Math.min(1, alpha))})`
}

function drawDot(ctx, click, style) {
  ctx.fillStyle = hexToRgba(style.color, style.alpha * click.fade)
  ctx.beginPath()
  ctx.arc(style.x, style.y, Math.max(1, style.baseR * 0.42 * (1 - 0.25 * click.p)), 0, Math.PI * 2)
  ctx.fill()
}

function drawRing(ctx, click, style) {
  ctx.strokeStyle = hexToRgba(style.color, style.alpha * click.fade)
  ctx.lineWidth = Math.max(1.5, style.baseR * 0.2 * (1 - 0.6 * click.p))
  ctx.beginPath()
  ctx.arc(style.x, style.y, Math.max(1, style.baseR * (0.35 + 0.85 * click.p)), 0, Math.PI * 2)
  ctx.stroke()
}

function drawRipple(ctx, click, style) {
  for (let i = 0; i < 3; i++) {
    const pk = Math.max(0, click.p - i * 0.16) / (1 - 0.16 * i)
    if (pk <= 0) continue
    ctx.strokeStyle = hexToRgba(style.color, style.alpha * 0.9 * Math.pow(1 - pk, 1.2))
    ctx.lineWidth = Math.max(1, style.baseR * 0.13 * (1 - 0.5 * pk))
    ctx.beginPath()
    ctx.arc(style.x, style.y, Math.max(1, style.baseR * (0.2 + pk)), 0, Math.PI * 2)
    ctx.stroke()
  }
}

function drawSpotlight(ctx, click, style) {
  const rad = style.baseR * 1.8
  const grad = ctx.createRadialGradient(style.x, style.y, 0, style.x, style.y, rad)
  grad.addColorStop(0, hexToRgba(style.color, style.alpha * click.fade * 0.65))
  grad.addColorStop(1, hexToRgba(style.color, 0))
  ctx.fillStyle = grad
  ctx.beginPath()
  ctx.arc(style.x, style.y, rad, 0, Math.PI * 2)
  ctx.fill()
  ctx.strokeStyle = hexToRgba(style.color, style.alpha * click.fade * 0.7)
  ctx.lineWidth = Math.max(1.5, 2 * style.scale)
  ctx.beginPath()
  ctx.arc(style.x, style.y, rad * 0.75, 0, Math.PI * 2)
  ctx.stroke()
}

function drawBurst(ctx, click, style) {
  const rIn = style.baseR * (0.25 + 0.55 * click.p)
  const rOut = style.baseR * (0.6 + 0.75 * click.p)
  ctx.strokeStyle = hexToRgba(style.color, style.alpha * click.fade)
  ctx.lineWidth = Math.max(1.5, style.baseR * 0.13 * (1 - 0.5 * click.p))
  for (let i = 0; i < 8; i++) {
    const ang = (i * Math.PI) / 4 + 0.2
    ctx.beginPath()
    ctx.moveTo(style.x + rIn * Math.cos(ang), style.y + rIn * Math.sin(ang))
    ctx.lineTo(style.x + rOut * Math.cos(ang), style.y + rOut * Math.sin(ang))
    ctx.stroke()
  }
}

function drawDoubleRing(ctx, click, style) {
  ctx.strokeStyle = hexToRgba(style.color, style.alpha * click.fade * 0.9)
  ctx.lineWidth = Math.max(1.5, style.baseR * 0.12)
  ctx.beginPath()
  ctx.arc(style.x, style.y, Math.max(1, style.baseR * (0.3 + 0.8 * click.p)), 0, Math.PI * 2)
  ctx.stroke()
  ctx.lineWidth = Math.max(1, style.baseR * 0.08)
  ctx.strokeStyle = hexToRgba(style.color, style.alpha * click.fade * 0.7)
  ctx.beginPath()
  ctx.arc(style.x, style.y, Math.max(1, style.baseR * (0.15 + 0.55 * click.p)), 0, Math.PI * 2)
  ctx.stroke()
}

const CLICK_EFFECT_DRAWERS = new Map([
  [1, drawDot],
  [2, drawRing],
  [3, drawRipple],
  [4, drawSpotlight],
  [5, drawBurst],
  [6, drawDoubleRing],
])

function drawClickEffect(ctx, click, style) {
  const draw = CLICK_EFFECT_DRAWERS.get(style.kind)
  ctx.save()
  ctx.lineCap = 'round'
  draw?.(ctx, click, style)
  ctx.restore()
}

export function drawClickEffects(ctx, frame) {
  const { cfg, clipList, time, zoomState, width, height } = frame
  const kind = cfg.clickEffect
  if (!cfg.clickPlay || kind <= 0) return
  const scale = height / 1080
  const baseR = (8 + Math.max(0, Math.min(100, cfg.effectSize)) * 0.9) * scale
  const alpha = (Math.max(0, Math.min(100, cfg.effectOpacity)) / 100) * 0.85
  const clicks = activeClicksAt(clipList, time, cfg)
  for (const click of clicks) {
    const x = (zoomState.s * click.x + zoomState.tx) * width
    const y = (zoomState.s * click.y + zoomState.ty) * height
    drawClickEffect(ctx, click, { x, y, baseR, alpha, scale, kind, color: cfg.effectColor })
  }
}
