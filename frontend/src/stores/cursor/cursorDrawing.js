import { activeCursorPresetIndex, getCursorSprite } from './sprites.js'
import { telemetryMap } from './telemetry.js'
import { cursorPoseAt, sourceTimeAt } from './motion.js'

export function drawCursor(ctx, frame) {
  const { cfg, clipList, time, zoomState, width, height } = frame
  if (!cfg.showCursor) return
  const info = sourceTimeAt(clipList, time)
  if (!info) return
  const meta = telemetryMap[info.clip.path]
  if (!meta?.points?.length) return
  const pose = cursorPoseAt(meta.points, meta.clicks, info.srcT, cfg)
  if (!pose) return
  const sprite = getCursorSprite(activeCursorPresetIndex(cfg))
  const side = (8 + Math.max(0, Math.min(100, cfg.size)) * 0.7) * (height / 1080) * pose.scale
  const px = (zoomState.s * pose.x + zoomState.tx) * width
  const py = (zoomState.s * pose.y + zoomState.ty) * height
  ctx.save()
  ctx.globalAlpha = pose.alpha
  ctx.drawImage(sprite.canvas, px - sprite.hotspotX * side, py - sprite.hotspotY * side, side, side)
  ctx.restore()
}
