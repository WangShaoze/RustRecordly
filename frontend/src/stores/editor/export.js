import { ref } from 'vue'
import { invoke, listen, isTauri } from '../../api'
import { prepareOverlays, zoomItemsForExport, blurRegionsForExport } from '../overlays'
import { cursorItemsForExport } from '../cursor'
import {
  clips, mediaTracks, mediaClips, timelineDirty, mediaClipStart,
  cameraShadowStrength, cameraSoftBlur,
} from './timeline.js'
import { syncLinkedMedia } from './media.js'

const RESOLUTIONS = {
  HD: { w: 1280, h: 720 },
  FHD: { w: 1920, h: 1080 },
  QHD: { w: 2560, h: 1440 },
  '4K': { w: 3840, h: 2160 },
}

export const exportState = ref('idle') // idle | running | done
export const exportProgress = ref(0)
export const exportedPath = ref('')

let progressBound = false
/** 用户点了取消：后端返回错误时按“已取消”处理，不弹失败提示 */
let cancelRequested = false
/** 选择保存路径期间也算忙碌，防止连点触发两个导出写同一文件 */
let exportBusy = false

async function bindProgress() {
  if (progressBound || !isTauri) return
  progressBound = true
  await listen('export-progress', (event) => {
    // 后端发的是 0–1 的完成比例，界面按百分比显示
    const percent = Number(event.payload) * 100
    exportProgress.value = Math.min(100, Math.max(0, percent))
  })
}

function validateExportReady() {
  if (!clips.value.length) return { ok: false, error: '时间轴为空，请先添加素材' }
  if (exportState.value === 'running') return { ok: false, error: '导出进行中' }
  if (clips.value.some((clip) => !clip.duration)) {
    return { ok: false, error: '正在读取视频信息，请稍候再导出' }
  }
  return null
}

async function chooseExportOutput(cfg) {
  let outputPath = await invoke('pick_save_mp4')
  if (!outputPath) return null
  // GIF 导出修正扩展名（保存对话框默认给 mp4）。
  const isGif = cfg.fmt === 'GIF'
  if (isGif && !/\.gif$/i.test(outputPath)) {
    outputPath = outputPath.replace(/\.[^.\\/]+$/, '') + '.gif'
  }
  return { outputPath, isGif }
}

/** H.264 的 yuv420p 要求宽高为偶数，奇数会被编码器直接拒绝 */
function evenDimension(value, fallback) {
  const size = Math.max(2, Math.round(Number(value) || fallback))
  return size % 2 === 0 ? size : size - 1
}

function resolveExportDimensions(cfg) {
  if (cfg.size && cfg.size.w && cfg.size.h) {
    return {
      width: evenDimension(cfg.size.w, 1920),
      height: evenDimension(cfg.size.h, 1080),
    }
  }
  if (cfg.advRes === 'custom') {
    return {
      width: evenDimension(cfg.customW, 1920),
      height: evenDimension(cfg.customH, 1080),
    }
  }
  if (cfg.resolutionId && RESOLUTIONS[cfg.resolutionId]) {
    const preset = RESOLUTIONS[cfg.resolutionId]
    return { width: preset.w, height: preset.h }
  }
  const firstClip = clips.value[0]
  return {
    width: evenDimension(firstClip.width, 1920),
    height: evenDimension(firstClip.height, 1080),
  }
}

function beginExport() {
  cancelRequested = false
  exportState.value = 'running'
  exportProgress.value = 0
  exportedPath.value = ''
}

async function prepareOverlayItems(width, height, fps) {
  try {
    return await prepareOverlays(width, height, fps)
  } catch (error) {
    console.warn('[export] overlay prepare failed', error)
    return []
  }
}

function mediaClipsForExport() {
  return mediaClips.value.map((clip) => {
    const track = mediaTracks.value.find((item) => item.id === clip.trackId)
    return {
      id: clip.id, path: clip.path, kind: clip.kind,
      trim_start: clip.trimStart, trim_end: clip.trimEnd, speed: clip.speed,
      timeline_start: mediaClipStart(clip), position: clip.position || 'bottomRight',
      shape: clip.shape || 'round', scale: clip.scale || 1,
      x: Number.isFinite(clip.x) ? clip.x : null,
      y: Number.isFinite(clip.y) ? clip.y : null,
      box_width: Number(clip.boxWidth) > 0 ? Number(clip.boxWidth) : null,
      box_height: Number(clip.boxHeight) > 0 ? Number(clip.boxHeight) : null,
      corner_radius: Number(clip.cornerRadius ?? 0.14),
      margin: Number(clip.margin ?? 0.04),
      frame_style: clip.frameStyle || 'standard',
      shadow: cameraShadowStrength(clip.shadow),
      soft_blur: cameraSoftBlur(clip.softBlur),
      mirror: !!clip.mirror, follow_zoom: !!clip.followZoom,
      muted: !!clip.muted || !!track?.muted, volume: clip.volume ?? 1,
      visible: track?.visible !== false,
    }
  })
}

function screenClipsForExport() {
  return clips.value.map((clip) => ({
    id: clip.id, path: clip.path, name: clip.name, duration: clip.duration,
    trim_start: clip.trimStart, trim_end: clip.trimEnd,
    speed: clip.speed, muted: clip.muted, volume: clip.volume ?? 1,
  }))
}

async function prepareExportPayload(cfg, dimensions, output) {
  const { width, height } = dimensions
  const fps = cfg.fps || 30
  // 字幕和标注先渲染为 PNG，再交给后端合成；准备失败不阻断视频导出。
  const overlays = await prepareOverlayItems(width, height, fps)
  const zooms = zoomItemsForExport()
  syncLinkedMedia()
  const media_clips = mediaClipsForExport()
  return {
    clips: screenClipsForExport(),
    settings: {
      width, height, fps,
      format: output.isGif ? 'gif' : 'mp4',
      encoder: cfg.encoder || 'balanced',
      background: cfg.background || '#dbe7ff',
      padding: cfg.padding || 0,
      blur: cfg.blur || 0,
      shadow: !!cfg.shadow,
      shadow_depth: cfg.shadow ? 14 : 0,
      corner_radius: cfg.cornerRadius || 0,
      background_image: cfg.backgroundImage || null,
      overlays, zooms,
      blur_regions: blurRegionsForExport(),
      cursor: cursorItemsForExport(),
      media_clips,
      output_path: output.outputPath,
    },
  }
}

async function invokeExport(payload) {
  return invoke('export_video', payload).catch((error) => ({
    ok: false,
    error: String(error),
  }))
}

function completeExport(result, outputPath) {
  if (cancelRequested || (result && result.error === '导出已取消')) {
    cancelRequested = false
    exportState.value = 'idle'
    exportProgress.value = 0
    return { ok: false, cancelled: true }
  }
  exportState.value = result && result.ok ? 'done' : 'idle'
  if (result && result.ok) {
    exportProgress.value = 100
    exportedPath.value = result.path || outputPath
    timelineDirty.value = false
    return { ok: true, path: exportedPath.value }
  }
  return { ok: false, error: (result && result.error) || '未知错误' }
}

/** 取消导出：通知后端结束 FFmpeg 进程并清理半成品 */
export async function cancelExport() {
  if (exportState.value !== 'running') return
  cancelRequested = true
  await invoke('cancel_export').catch(() => {})
}

/** 真实导出：选择落盘位置后，交给后端 ffmpeg 合成。 */
export async function startExport(cfg) {
  if (exportBusy) return { ok: false, error: '导出进行中' }
  const validationError = validateExportReady()
  if (validationError) return validationError
  exportBusy = true
  try {
    await bindProgress()
    const output = await chooseExportOutput(cfg)
    if (!output) return { ok: false, cancelled: true }
    const dimensions = resolveExportDimensions(cfg)
    beginExport()
    const payload = await prepareExportPayload(cfg, dimensions, output)
    const result = await invokeExport(payload)
    return completeExport(result, output.outputPath)
  } finally {
    exportBusy = false
  }
}
