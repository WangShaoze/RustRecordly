export { cursorCfg, cursorPresets, clickEffects, effectColors } from './cursor/config.js'
export { getCursorSprite, activeCursorPresetIndex } from './cursor/sprites.js'
export {
  telemetryMap, hasTelemetryFor, loadTelemetryFor, ensureCursorTelemetry,
} from './cursor/telemetry.js'
export {
  zoomStateAt, sourceTimeAt, samplePos, cursorPoseAt, activeClicksAt,
} from './cursor/motion.js'
export {
  autoZoomInitKey, shouldAutoInitZoom, markAutoZoomInitialized,
  countTimelineClicks, generateAutoZooms,
} from './cursor/autoZoom.js'
export { renderCursorOverlay, cursorItemsForExport } from './cursor/render.js'
