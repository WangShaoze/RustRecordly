import { ref, computed } from 'vue'
import { assetUrl } from '../../api'
import { fmtDuration } from '../assets'

export const MIN_SOURCE = 0.2 // 源区间最小时长（秒），保证 ffmpeg 可导出
const MAX_HISTORY = 200

export const clips = ref([])
export const selectedClipId = ref(null)
export const timelineDirty = ref(false)

// 摄像头和音频都是真正的多轨模型；录屏、缩放、字幕仍各保留一条固定轨。
export const mediaTracks = ref(defaultMediaTracks())
export const mediaClips = ref([])
export const selectedMediaClipId = ref(null)
export const selectedTrackId = ref('screen')

export const selectedClip = computed(() => (
  clips.value.find((clip) => clip.id === selectedClipId.value) || null
))
export const selectedMediaClip = computed(() => (
  mediaClips.value.find((clip) => clip.id === selectedMediaClipId.value) || null
))

/** 单个片段输出时长（时间轴秒） */
export function outputDuration(clip) {
  return Math.max(0, clip.trimEnd - clip.trimStart) / Math.max(0.05, clip.speed || 1)
}

export const totalDuration = computed(() => (
  clips.value.reduce((total, clip) => total + outputDuration(clip), 0)
))
export const totalDurationLabel = computed(() => fmtDuration(totalDuration.value))

export function newId(prefix) {
  return `${prefix}_${Date.now()}_${Math.floor(Math.random() * 1e6)}`
}

function defaultMediaTracks() {
  return [
    { id: 'camera-1', kind: 'camera', name: '摄像头 1', visible: true, muted: false, locked: false },
    { id: 'audio-1', kind: 'audio', name: '音频 1', visible: true, muted: false, locked: false },
  ]
}

export function screenClipStart(id) {
  let offset = 0
  for (const clip of clips.value) {
    if (clip.id === id) return offset
    offset += outputDuration(clip)
  }
  return 0
}

export function mediaClipStart(clip) {
  if (clip.screenClipId) return screenClipStart(clip.screenClipId)
  return Math.max(0, Number(clip.timelineStart) || 0)
}

const history = { past: [], future: [] }

export function snapshot() {
  return {
    clips: JSON.parse(JSON.stringify(clips.value)),
    mediaTracks: JSON.parse(JSON.stringify(mediaTracks.value)),
    mediaClips: JSON.parse(JSON.stringify(mediaClips.value)),
    selectedClipId: selectedClipId.value,
    selectedMediaClipId: selectedMediaClipId.value,
    selectedTrackId: selectedTrackId.value,
  }
}

function restore(saved, syncMedia) {
  clips.value = saved.clips
  mediaTracks.value = saved.mediaTracks || defaultMediaTracks()
  mediaClips.value = saved.mediaClips || []
  selectedClipId.value = saved.selectedClipId
  selectedMediaClipId.value = saved.selectedMediaClipId || null
  selectedTrackId.value = saved.selectedTrackId || 'screen'
  syncMedia()
}

export function pushHistory(saved) {
  history.past.push(saved || snapshot())
  if (history.past.length > MAX_HISTORY) history.past.shift()
  history.future.length = 0
}

export const canUndo = computed(() => history.past.length > 0)
export const canRedo = computed(() => history.future.length > 0)

export function undo(syncMedia) {
  if (!history.past.length) return false
  history.future.push(snapshot())
  restore(history.past.pop(), syncMedia)
  timelineDirty.value = true
  return true
}

export function redo(syncMedia) {
  if (!history.future.length) return false
  history.past.push(snapshot())
  restore(history.future.pop(), syncMedia)
  timelineDirty.value = true
  return true
}

function clearHistory() {
  history.past.length = 0
  history.future.length = 0
}

export function markDirty() {
  timelineDirty.value = true
}

/** 执行一个编辑命令：成功则记录历史并标脏 */
export function commit(mutator) {
  const before = snapshot()
  const result = mutator()
  if (result === false) return false
  pushHistory(before)
  markDirty()
  return result
}

/** 清空时间轴（切换项目时），同时清空历史 */
export function resetClips() {
  clips.value = []
  mediaTracks.value = defaultMediaTracks()
  mediaClips.value = []
  selectedClipId.value = null
  selectedMediaClipId.value = null
  selectedTrackId.value = 'screen'
  timelineDirty.value = false
  clearHistory()
}

export function serializeTimeline() {
  return clips.value.map((clip) => ({
    id: clip.id, assetId: clip.assetId, path: clip.path, name: clip.name,
    duration: clip.duration, width: clip.width, height: clip.height,
    hasAudio: clip.hasAudio, camera: clip.camera || null, thumb: clip.thumb,
    trimStart: clip.trimStart, trimEnd: clip.trimEnd, speed: clip.speed,
    muted: clip.muted, volume: clip.volume ?? 1,
  }))
}

/** 摄像头阴影强度 0–1；旧工程把它存成布尔开关，true 按原版默认强度处理 */
export function cameraShadowStrength(value) {
  if (typeof value === 'boolean') return value ? 0.5 : 0
  const level = Number(value)
  return Number.isFinite(level) ? Math.min(1, Math.max(0, level)) : 0
}

/** 摄像头柔和模糊强度 0–1，缺省 0.5 与原版默认观感一致 */
export function cameraSoftBlur(value) {
  const level = Number(value ?? 0.5)
  return Number.isFinite(level) ? Math.min(1, Math.max(0, level)) : 0.5
}

export function serializeMediaTimeline(syncMedia) {
  syncMedia()
  return {
    tracks: JSON.parse(JSON.stringify(mediaTracks.value)),
    clips: mediaClips.value.map((clip) => ({
      id: clip.id, assetId: clip.assetId, kind: clip.kind, trackId: clip.trackId,
      path: clip.path, name: clip.name, duration: clip.duration,
      trimStart: clip.trimStart, trimEnd: clip.trimEnd, speed: clip.speed,
      timelineStart: mediaClipStart(clip), position: clip.position, shape: clip.shape,
      scale: clip.scale, muted: clip.muted, volume: clip.volume ?? 1,
      x: clip.x ?? null, y: clip.y ?? null,
      boxWidth: clip.boxWidth ?? null, boxHeight: clip.boxHeight ?? null,
      cornerRadius: clip.cornerRadius ?? 0.14, margin: clip.margin ?? 0.04,
      frameStyle: clip.frameStyle || 'standard',
      shadow: cameraShadowStrength(clip.shadow), softBlur: cameraSoftBlur(clip.softBlur),
      mirror: !!clip.mirror, followZoom: !!clip.followZoom,
      screenClipId: clip.screenClipId || null,
    })),
  }
}

export function restoreMediaTimeline(data, syncMedia) {
  const tracks = Array.isArray(data?.tracks) ? data.tracks : []
  mediaTracks.value = ['camera', 'audio'].flatMap((kind) => {
    const existing = tracks.filter((track) => track.kind === kind)
    const fallback = defaultMediaTracks().find((track) => track.kind === kind)
    return existing.length ? existing : [fallback]
  }).map((track) => ({
    ...track,
    visible: track.visible !== false,
    muted: !!track.muted,
    locked: !!track.locked,
  }))
  mediaClips.value = (Array.isArray(data?.clips) ? data.clips : []).map((clip) => ({
    ...clip,
    videoUrl: assetUrl(clip.path),
    screenClipId: clip.screenClipId || null,
  }))
  syncMedia()
}

export function restoreTimeline(items, media = null, mediaOperations) {
  if (!Array.isArray(items)) return
  clips.value = items.map((clip) => ({
    ...clip,
    kind: 'video',
    videoUrl: assetUrl(clip.path),
  }))
  selectedClipId.value = clips.value[0]?.id || null
  selectedMediaClipId.value = null
  selectedTrackId.value = 'screen'
  if (media && (Array.isArray(media.tracks) || Array.isArray(media.clips))) {
    restoreMediaTimeline(media, mediaOperations.syncLinkedMedia)
  } else {
    mediaTracks.value = defaultMediaTracks()
    mediaClips.value = clips.value.flatMap((clip) => mediaOperations.linkedMediaFor(clip))
    mediaOperations.syncLinkedMedia()
  }
  // 旧工程可能缺少时长，用真实媒体信息兜底，避免片段渲染成零时长。
  clips.value.forEach((clip) => { void mediaOperations.fillClipMeta(clip) })
  mediaClips.value.forEach((clip) => { void mediaOperations.fillMediaMeta(clip) })
  timelineDirty.value = false
  clearHistory()
}
