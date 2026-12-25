import { cursorCfg, cursorPresets } from './config.js'

const SPRITE_SIZE = 128

function arrowPolygon(ctx) {
  const pts = [
    [16, 12], [16, 105.5], [43.5, 83.5], [60, 122], [76.5, 116.5], [60, 78], [93, 78],
  ]
  ctx.beginPath()
  pts.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y)))
  ctx.closePath()
}

function drawCursorShape(ctx, preset) {
  ctx.clearRect(0, 0, 128, 128)
  ctx.save()
  switch (preset) {
    case 1:
      ctx.shadowColor = 'rgba(0,0,0,0.5)'
      ctx.shadowBlur = 10
      ctx.shadowOffsetX = 3
      ctx.shadowOffsetY = 5
      arrowPolygon(ctx)
      ctx.fillStyle = '#1f2633'
      ctx.fill()
      ctx.shadowColor = 'transparent'
      ctx.lineWidth = 5
      ctx.lineJoin = 'round'
      ctx.strokeStyle = '#ffffff'
      ctx.stroke()
      break
    case 2:
      arrowPolygon(ctx)
      ctx.fillStyle = 'rgba(255,255,255,0.22)'
      ctx.fill()
      ctx.lineWidth = 9
      ctx.lineJoin = 'round'
      ctx.strokeStyle = '#1a202c'
      ctx.stroke()
      ctx.lineWidth = 3
      ctx.strokeStyle = '#ffffff'
      ctx.stroke()
      break
    case 3:
      ctx.shadowColor = 'rgba(0,0,0,0.35)'
      ctx.shadowBlur = 8
      ctx.beginPath()
      ctx.arc(64, 64, 30, 0, Math.PI * 2)
      ctx.fillStyle = '#3363b6'
      ctx.fill()
      ctx.shadowColor = 'transparent'
      ctx.lineWidth = 7
      ctx.strokeStyle = '#ffffff'
      ctx.stroke()
      break
    case 4:
      ctx.shadowColor = 'rgba(0,0,0,0.55)'
      ctx.shadowBlur = 10
      ctx.shadowOffsetX = 0
      ctx.shadowOffsetY = 3
      arrowPolygon(ctx)
      ctx.fillStyle = '#ffffff'
      ctx.fill()
      break
    case 5:
      arrowPolygon(ctx)
      ctx.lineJoin = 'round'
      ctx.lineWidth = 18
      ctx.strokeStyle = '#111111'
      ctx.stroke()
      ctx.fillStyle = '#ffd84a'
      ctx.fill()
      break
    case 6:
      ctx.shadowColor = 'rgba(0,0,0,0.4)'
      ctx.shadowBlur = 8
      ctx.fillStyle = '#ffffff'
      ctx.strokeStyle = '#1c2330'
      ctx.lineWidth = 5
      ctx.lineJoin = 'round'
      ctx.beginPath()
      ctx.moveTo(42, 68)
      ctx.lineTo(42, 34)
      ctx.quadraticCurveTo(42, 24, 51, 24)
      ctx.quadraticCurveTo(60, 24, 60, 34)
      ctx.lineTo(60, 56)
      ctx.lineTo(66, 48)
      ctx.quadraticCurveTo(72, 40, 80, 45)
      ctx.quadraticCurveTo(88, 38, 95, 46)
      ctx.quadraticCurveTo(104, 44, 106, 56)
      ctx.lineTo(106, 86)
      ctx.quadraticCurveTo(106, 112, 76, 114)
      ctx.lineTo(58, 114)
      ctx.quadraticCurveTo(42, 114, 34, 96)
      ctx.lineTo(26, 78)
      ctx.quadraticCurveTo(22, 68, 30, 65)
      ctx.quadraticCurveTo(37, 62, 42, 68)
      ctx.closePath()
      ctx.fill()
      ctx.shadowColor = 'transparent'
      ctx.stroke()
      break
    case 7:
      ctx.shadowColor = 'rgba(0,0,0,0.4)'
      ctx.shadowBlur = 8
      ctx.fillStyle = '#ffffff'
      ctx.strokeStyle = '#1c2330'
      ctx.lineWidth = 5
      ctx.lineJoin = 'round'
      ctx.beginPath()
      ctx.moveTo(48, 68)
      ctx.lineTo(48, 26)
      ctx.quadraticCurveTo(48, 14, 59, 14)
      ctx.quadraticCurveTo(70, 14, 70, 26)
      ctx.lineTo(70, 58)
      ctx.lineTo(79, 52)
      ctx.quadraticCurveTo(89, 47, 94, 57)
      ctx.quadraticCurveTo(104, 54, 105, 66)
      ctx.lineTo(105, 88)
      ctx.quadraticCurveTo(105, 114, 76, 115)
      ctx.lineTo(58, 115)
      ctx.quadraticCurveTo(40, 115, 32, 96)
      ctx.lineTo(26, 82)
      ctx.quadraticCurveTo(23, 72, 32, 70)
      ctx.closePath()
      ctx.fill()
      ctx.shadowColor = 'transparent'
      ctx.stroke()
      break
    default:
      ctx.shadowColor = 'rgba(0,0,0,0.4)'
      ctx.shadowBlur = 8
      ctx.shadowOffsetX = 2
      ctx.shadowOffsetY = 4
      arrowPolygon(ctx)
      ctx.fillStyle = '#ffffff'
      ctx.fill()
      ctx.shadowColor = 'transparent'
      ctx.lineWidth = 6
      ctx.lineJoin = 'round'
      ctx.strokeStyle = '#141a24'
      ctx.stroke()
      break
  }
  ctx.restore()
}

const spriteCache = new Map()

function bytesToBase64(bytes) {
  let binary = ''
  const chunk = 0x8000
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode.apply(null, bytes.subarray(i, i + chunk))
  }
  return btoa(binary)
}

export function getCursorSprite(presetIdx) {
  const idx = presetIdx === 3 ? 3 : Math.max(0, Math.min(cursorPresets.length - 1, presetIdx))
  if (spriteCache.has(idx)) return spriteCache.get(idx)
  const canvas = document.createElement('canvas')
  canvas.width = SPRITE_SIZE
  canvas.height = SPRITE_SIZE
  const ctx = canvas.getContext('2d')
  drawCursorShape(ctx, idx)
  const data = ctx.getImageData(0, 0, SPRITE_SIZE, SPRITE_SIZE).data
  let hx = 16 / 128
  let hy = 12 / 128
  if (idx === 3) { hx = 0.5; hy = 0.5 }
  if (idx === 6) { hx = 52 / 128; hy = 26 / 128 }
  if (idx === 7) { hx = 59 / 128; hy = 18 / 128 }
  const sprite = {
    canvas,
    w: SPRITE_SIZE,
    h: SPRITE_SIZE,
    hotspotX: hx,
    hotspotY: hy,
    rgbaB64: bytesToBase64(data),
  }
  spriteCache.set(idx, sprite)
  return sprite
}

export function activeCursorPresetIndex(cfg = cursorCfg) {
  return cfg.defaultOnly ? 0 : cfg.preset
}
