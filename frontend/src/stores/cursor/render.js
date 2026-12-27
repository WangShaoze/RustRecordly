import { zooms } from '../overlays'
import { cursorCfg } from './config.js'
import { activeCursorPresetIndex, getCursorSprite } from './sprites.js'
import { zoomStateAt } from './motion.js'
import { drawClickEffects } from './clickEffects.js'
import { drawCursor } from './cursorDrawing.js'

export function renderCursorOverlay(ctx, { width, height, time, clipList = [], cfg = cursorCfg }) {
  ctx.clearRect(0, 0, width, height)
  const frame = {
    width,
    height,
    time,
    clipList,
    cfg,
    zoomState: zoomStateAt(zooms.value, time, 30),
  }
  drawClickEffects(ctx, frame)
  drawCursor(ctx, frame)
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
