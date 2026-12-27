import { ref, computed } from 'vue'
import { invoke, listen, assetUrl, isTauri } from '../api'
import { importAssetToProject, releaseAsset, fmtDuration } from './assets'
import { prepareOverlays, zoomItemsForExport } from './overlays'
import { cursorItemsForExport } from './cursor'

/**
 * 编辑器状态：时间轴片段 + 命令式编辑 + 历史栈 + 真实导出
 *
 * - clips 数组顺序即时间轴顺序，与后端 export_video 的 concat 顺序一致
 * - trimStart/trimEnd 是「源素材」区间（秒），speed 只影响输出时长，
 *   输出时长 = (trimEnd - trimStart) / speed
 * - 每次编辑走 commit()：先压历史快照，再执行，预览/导出共享同一份 clips
 */

export const clips = ref([])
export const selectedClipId = ref(null)
export const timelineDirty = ref(false)

// 摄像头和音频都是真正的多轨模型；录屏、缩放、字幕仍各保留一条固定轨。
export const mediaTracks = ref(defaultMediaTracks())
export const mediaClips = ref([])
export const selectedMediaClipId = ref(null)
export const selectedTrackId = ref('screen')

const MIN_SOURCE = 0.2 // 源区间最小时长（秒），保证 ffmpeg 可导出
const MAX_HISTORY = 200

export const selectedClip = computed(() => clips.value.find((c) => c.id === selectedClipId.value) || null)
export const selectedMediaClip = computed(() => mediaClips.value.find((c) => c.id === selectedMediaClipId.value) || null)

/** 单个片段输出时长（时间轴秒） */
export function outputDuration(c) {
  return Math.max(0, c.trimEnd - c.trimStart) / Math.max(0.05, c.speed || 1)
}

export const totalDuration = computed(() => clips.value.reduce((s, c) => s + outputDuration(c), 0))
export const totalDurationLabel = computed(() => fmtDuration(totalDuration.value))

function newId(prefix) {
  return `${prefix}_${Date.now()}_${Math.floor(Math.random() * 1e6)}`
}

function defaultMediaTracks() {
  return [
    { id: 'camera-1', kind: 'camera', name: '摄像头 1', visible: true, muted: false, locked: false },
    { id: 'audio-1', kind: 'audio', name: '音频 1', visible: true, muted: false, locked: false },
  ]
}

function screenClipStart(id) {
  let offset = 0
  for (const clip of clips.value) {
    if (clip.id === id) return offset
    offset += outputDuration(clip)
  }
  return 0
}

export function mediaClipStart(clip) {
  return clip.screenClipId ? screenClipStart(clip.screenClipId) : Math.max(0, Number(clip.timelineStart) || 0)
}

function syncLinkedMedia() {
  for (const screen of clips.value) {
    const start = screenClipStart(screen.id)
    for (const media of mediaClips.value) {
      if (media.screenClipId !== screen.id) continue
      media.timelineStart = start
      media.duration = screen.duration
      media.trimStart = screen.trimStart
      media.trimEnd = screen.trimEnd
      media.speed = screen.speed
    }
  }
}

function linkedMediaFor(screen) {
  const audioTrack = mediaTracks.value.find((t) => t.kind === 'audio')
  const cameraTrack = mediaTracks.value.find((t) => t.kind === 'camera')
  const common = {
    assetId: screen.assetId,
    path: screen.path,
    name: screen.name,
    duration: screen.duration,
    trimStart: screen.trimStart,
    trimEnd: screen.trimEnd,
    speed: screen.speed,
    timelineStart: screenClipStart(screen.id),
    muted: screen.muted,
    volume: screen.volume ?? 1,
    screenClipId: screen.id,
  }
  const result = []
  if (audioTrack) {
    result.push({ ...common, id: newId('audio'), kind: 'audio', trackId: audioTrack.id, videoUrl: assetUrl(screen.path) })
  }
  if (cameraTrack && screen.camera?.path) {
    result.push({
      ...common,
      id: newId('camera'),
      assetId: screen.camera.path,
      path: screen.camera.path,
      kind: 'camera',
      trackId: cameraTrack.id,
      videoUrl: assetUrl(screen.camera.path),
      position: screen.camera.position || 'bottomRight',
      shape: screen.camera.shape || 'round',
      scale: Number(screen.camera.scale) || 1,
      muted: true,
    })
  }
  return result
}

// ---------------- 历史栈 ----------------

const history = { past: [], future: [] }

function snapshot() {
  return {
    clips: JSON.parse(JSON.stringify(clips.value)),
    mediaTracks: JSON.parse(JSON.stringify(mediaTracks.value)),
    mediaClips: JSON.parse(JSON.stringify(mediaClips.value)),
    selectedClipId: selectedClipId.value,
    selectedMediaClipId: selectedMediaClipId.value,
    selectedTrackId: selectedTrackId.value,
  }
}

function restore(s) {
  clips.value = s.clips
  mediaTracks.value = s.mediaTracks || defaultMediaTracks()
  mediaClips.value = s.mediaClips || []
  selectedClipId.value = s.selectedClipId
  selectedMediaClipId.value = s.selectedMediaClipId || null
  selectedTrackId.value = s.selectedTrackId || 'screen'
  syncLinkedMedia()
}

function pushHistory(snap) {
  history.past.push(snap || snapshot())
  if (history.past.length > MAX_HISTORY) history.past.shift()
  history.future.length = 0
}

export const canUndo = computed(() => history.past.length > 0)
export const canRedo = computed(() => history.future.length > 0)

export function undo() {
  if (!history.past.length) return false
  history.future.push(snapshot())
  restore(history.past.pop())
  timelineDirty.value = true
  return true
}

export function redo() {
  if (!history.future.length) return false
  history.past.push(snapshot())
  restore(history.future.pop())
  timelineDirty.value = true
  return true
}

function clearHistory() {
  history.past.length = 0
  history.future.length = 0
}

function markDirty() {
  timelineDirty.value = true
}

/** 执行一个编辑命令：成功则记录历史并标脏 */
function commit(mutator) {
  const before = snapshot()
  const r = mutator()
  if (r === false) return false
  pushHistory(before)
  markDirty()
  return r
}

// ---------------- 片段增删 ----------------

/** 从素材添加录屏片段。recordHistory=false 用于打开项目时静默载入 */
export function addAssetClip(asset, recordHistory = true) {
  if (!asset || asset.kind === 'audio') return null
  const existing = clips.value.find((c) => c.assetId === asset.id)
  if (existing) {
    selectedClipId.value = existing.id
    selectedMediaClipId.value = null
    return existing
  }
  const duration = (asset.duration || 0) / 1000
  const clip = {
    id: newId('clip'),
    assetId: asset.id,
    path: asset.path,
    name: asset.name,
    duration,
    width: 0,
    height: 0,
    hasAudio: !!asset.hasAudio,
    camera: asset.camera || null,
    thumb: asset.thumb || '',
    kind: 'video',
    videoUrl: assetUrl(asset.path),
    trimStart: 0,
    trimEnd: duration,
    speed: 1,
    muted: false,
    volume: 1,
  }
  const doAdd = () => {
    clips.value.push(clip)
    mediaClips.value.push(...linkedMediaFor(clip))
    syncLinkedMedia()
    selectedClipId.value = clip.id
    selectedMediaClipId.value = null
    selectedTrackId.value = 'screen'
    importAssetToProject(asset.id)
  }
  if (recordHistory) commit(doAdd)
  else doAdd()
  fillClipMeta(clip)
  return clip
}

/** 素材库导入：选中摄像头/音频轨时加入该轨，否则加入录屏轨。 */
export function addAssetToTimeline(asset) {
  const track = mediaTracks.value.find((t) => t.id === selectedTrackId.value)
  if (!track) return addAssetClip(asset)
  if (track.kind === 'camera' && asset?.kind === 'audio') return null
  if (track.kind === 'audio' && asset && asset.kind !== 'audio' && !asset.hasAudio) return null
  const duration = (asset?.duration || 0) / 1000
  if (!asset || duration <= 0) return null
  const trackEnd = mediaClips.value
    .filter((c) => c.trackId === track.id)
    .reduce((end, c) => Math.max(end, mediaClipStart(c) + outputDuration(c)), 0)
  const clip = {
    id: newId(track.kind),
    assetId: asset.id,
    kind: track.kind,
    trackId: track.id,
    path: asset.path,
    name: asset.name,
    duration,
    videoUrl: assetUrl(asset.path),
    trimStart: 0,
    trimEnd: duration,
    speed: 1,
    timelineStart: Math.min(trackEnd, totalDuration.value),
    position: 'bottomRight',
    shape: 'round',
    scale: 1,
    muted: false,
    volume: 1,
    screenClipId: null,
  }
  commit(() => {
    mediaClips.value.push(clip)
    selectedMediaClipId.value = clip.id
    selectedClipId.value = null
    importAssetToProject(asset.id)
  })
  fillMediaMeta(clip)
  return clip
}

async function fillMediaMeta(clip) {
  const meta = await invoke('probe_video', { path: clip.path }).catch(() => null)
  if (!meta || !mediaClips.value.includes(clip)) return
  const duration = Number(meta.duration) || 0
  if (duration > 0 && !clip.screenClipId) {
    clip.duration = duration
    if (clip.trimEnd <= clip.trimStart) clip.trimEnd = duration
  }
}

async function fillClipMeta(clip) {
  const meta = (await invoke('probe_video', { path: clip.path }).catch(() => null)) || {
    duration: 0,
    width: 0,
    height: 0,
    has_audio: false,
  }
  clip.duration = Number(meta.duration) || clip.duration || 0
  clip.width = Number(meta.width) || 0
  clip.height = Number(meta.height) || 0
  clip.hasAudio = !!meta.has_audio
  // 用户未手动改过修剪范围时，跟随真实时长
  if (!clip.trimEnd || clip.trimEnd === clip.trimStart) clip.trimEnd = clip.duration
  syncLinkedMedia()
}

export function removeClip(id) {
  const i = clips.value.findIndex((c) => c.id === id)
  if (i < 0) return false
  return commit(() => {
    const clip = clips.value[i]
    const selectedLinked = selectedMediaClip.value?.screenClipId === id
    releaseAsset(clip.assetId)
    clips.value.splice(i, 1)
    mediaClips.value = mediaClips.value.filter((c) => c.screenClipId !== id)
    if (selectedLinked) selectedMediaClipId.value = null
    if (selectedClipId.value === id) {
      selectedClipId.value = clips.value[Math.min(i, clips.value.length - 1)]?.id || null
    }
    syncLinkedMedia()
  })
}

export function removeMediaClip(id) {
  const i = mediaClips.value.findIndex((c) => c.id === id)
  if (i < 0) return false
  return commit(() => {
    const clip = mediaClips.value[i]
    if (!clip.screenClipId) releaseAsset(clip.assetId)
    mediaClips.value.splice(i, 1)
    if (selectedMediaClipId.value === id) selectedMediaClipId.value = null
  })
}

export function selectTrack(id) {
  selectedTrackId.value = id
}

export function addMediaTrack(kind) {
  if (!['camera', 'audio'].includes(kind)) return null
  const number = mediaTracks.value
    .filter((t) => t.kind === kind)
    .reduce((max, t) => Math.max(max, Number(t.name.match(/(\d+)$/)?.[1]) || 0), 0) + 1
  const track = {
    id: newId(kind), kind, name: `${kind === 'camera' ? '摄像头' : '音频'} ${number}`,
    visible: true, muted: false, locked: false,
  }
  commit(() => {
    mediaTracks.value.push(track)
    selectedTrackId.value = track.id
  })
  return track
}

export function removeMediaTrack(id) {
  const track = mediaTracks.value.find((t) => t.id === id)
  if (!track) return false
  const sameKind = mediaTracks.value.filter((t) => t.kind === track.kind)
  if (sameKind.length <= 1) return false
  return commit(() => {
    for (const clip of mediaClips.value.filter((c) => c.trackId === id && !c.screenClipId)) {
      releaseAsset(clip.assetId)
    }
    mediaClips.value = mediaClips.value.filter((c) => c.trackId !== id)
    mediaTracks.value = mediaTracks.value.filter((t) => t.id !== id)
    if (selectedTrackId.value === id) selectedTrackId.value = sameKind.find((t) => t.id !== id)?.id || 'screen'
    if (!mediaClips.value.some((c) => c.id === selectedMediaClipId.value)) selectedMediaClipId.value = null
  })
}

export function toggleMediaTrackFlag(id, key) {
  const track = mediaTracks.value.find((t) => t.id === id)
  if (!track || !['visible', 'muted', 'locked'].includes(key)) return false
  return commit(() => { track[key] = !track[key] })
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

// ---------------- 编辑命令 ----------------

/** 裁剪片段头尾。edge: 'start' | 'end'，value 为源时间秒 */
export function trimClip(clipId, edge, value) {
  const clip = clips.value.find((c) => c.id === clipId)
  if (!clip || !Number.isFinite(value)) return false
  const v = Math.max(0, value)
  return commit(() => {
    if (edge === 'start') {
      const next = Math.min(v, clip.trimEnd - MIN_SOURCE)
      if (next < 0 || Math.abs(next - clip.trimStart) < 1e-4) return false
      clip.trimStart = next
    } else {
      const upper = clip.duration > 0 ? clip.duration : clip.trimEnd + 3600
      const next = Math.max(clip.trimStart + MIN_SOURCE, Math.min(v, upper))
      if (Math.abs(next - clip.trimEnd) < 1e-4) return false
      clip.trimEnd = next
    }
    syncLinkedMedia()
  })
}

/** 拖拽裁剪：拖动过程中实时改值（不记历史），结束后用 endTrim 提交 */
export function beginTrim() {
  return snapshot()
}
export function applyTrim(clipId, edge, value) {
  const clip = clips.value.find((c) => c.id === clipId) || mediaClips.value.find((c) => c.id === clipId)
  if (!clip || clip.screenClipId || !Number.isFinite(value)) return
  const v = Math.max(0, value)
  if (edge === 'start') clip.trimStart = Math.min(v, clip.trimEnd - MIN_SOURCE)
  else {
    const upper = clip.duration > 0 ? clip.duration : clip.trimEnd + 3600
    clip.trimEnd = Math.max(clip.trimStart + MIN_SOURCE, Math.min(v, upper))
  }
  if (clips.value.includes(clip)) syncLinkedMedia()
}
export function endTrim(before) {
  if (!before) return
  const now = snapshot()
  if (JSON.stringify(before.clips) !== JSON.stringify(now.clips)
    || JSON.stringify(before.mediaClips) !== JSON.stringify(now.mediaClips)) {
    pushHistory(before)
    markDirty()
  }
}

/** 变速：只改 speed，源区间不变，输出时长随之变化 */
export function changeSpeed(clipId, speed) {
  const clip = clips.value.find((c) => c.id === clipId)
  if (!clip || !Number.isFinite(speed)) return false
  const s = Math.max(0.25, Math.min(4, speed))
  if (Math.abs(s - clip.speed) < 1e-4) return false
  return commit(() => { clip.speed = s; syncLinkedMedia() })
}

/** 片段音量（0–2） */
export function changeVolume(clipId, volume) {
  const clip = clips.value.find((c) => c.id === clipId)
  if (!clip || !Number.isFinite(volume)) return false
  const v = Math.max(0, Math.min(2, volume))
  if (Math.abs(v - (clip.volume ?? 1)) < 1e-3) return false
  return commit(() => {
    clip.volume = v
    for (const media of mediaClips.value) {
      if (media.screenClipId === clipId && media.kind === 'audio') media.volume = v
    }
  })
}

/** 静音切换 */
export function toggleMute(clipId) {
  const clip = clips.value.find((c) => c.id === clipId)
  if (!clip) return false
  return commit(() => {
    clip.muted = !clip.muted
    for (const media of mediaClips.value) {
      if (media.screenClipId === clipId && media.kind === 'audio') media.muted = clip.muted
    }
  })
}

/**
 * 在时间轴输出时间 timelineTime 处分割片段。
 * 输出偏移 → 源时间切点：cut = trimStart + local * speed，
 * 左右两半共享源、切点无缝，speed / muted 一致（对齐原程序 clipSplit 语义）。
 */
export function splitClipAt(clipId, timelineTime) {
  const idx = clips.value.findIndex((c) => c.id === clipId)
  if (idx < 0 || !Number.isFinite(timelineTime)) return false
  const clip = clips.value[idx]
  let offset = 0
  for (let i = 0; i < idx; i++) offset += outputDuration(clips.value[i])
  const local = timelineTime - offset // 片段内的输出偏移
  const out = outputDuration(clip)
  if (local < MIN_SOURCE || local > out - MIN_SOURCE) return false
  const cutSource = clip.trimStart + local * clip.speed
  if (cutSource <= clip.trimStart || cutSource >= clip.trimEnd) return false
  return commit(() => {
    const linked = mediaClips.value.filter((c) => c.screenClipId === clip.id)
    const left = { ...clip, id: newId('clip'), trimEnd: cutSource }
    const right = { ...clip, id: newId('clip'), trimStart: cutSource }
    clips.value.splice(idx, 1, left, right)
    mediaClips.value = mediaClips.value.filter((c) => c.screenClipId !== clip.id)
    for (const part of [left, right]) {
      mediaClips.value.push(...linked.map((media) => ({
        ...media, id: newId(media.kind), screenClipId: part.id,
        trimStart: part.trimStart, trimEnd: part.trimEnd,
      })))
    }
    syncLinkedMedia()
    selectedClipId.value = right.id
    selectedMediaClipId.value = null
  })
}

/** 移动片段顺序：dir = -1 前移 / +1 后移 */
export function moveClip(clipId, dir) {
  const i = clips.value.findIndex((c) => c.id === clipId)
  const j = i + dir
  if (i < 0 || j < 0 || j >= clips.value.length) return false
  return commit(() => {
    const tmp = clips.value[i]
    clips.value[i] = clips.value[j]
    clips.value[j] = tmp
    syncLinkedMedia()
  })
}

/** 复制片段：紧随其后插入同素材副本 */
export function duplicateClip(clipId) {
  const i = clips.value.findIndex((c) => c.id === clipId)
  if (i < 0) return false
  return commit(() => {
    const source = clips.value[i]
    const linked = mediaClips.value.filter((c) => c.screenClipId === clipId)
    const copy = { ...source, id: newId('clip') }
    clips.value.splice(i + 1, 0, copy)
    mediaClips.value.push(...linked.map((media) => ({ ...media, id: newId(media.kind), screenClipId: copy.id })))
    syncLinkedMedia()
    selectedClipId.value = copy.id
    selectedMediaClipId.value = null
  })
}

export function splitMediaClipAt(id, timelineTime) {
  const clip = mediaClips.value.find((c) => c.id === id)
  if (!clip || clip.screenClipId || !Number.isFinite(timelineTime)) return false
  const start = mediaClipStart(clip)
  const local = timelineTime - start
  const out = outputDuration(clip)
  if (local < MIN_SOURCE || local > out - MIN_SOURCE) return false
  const cutSource = clip.trimStart + local * clip.speed
  return commit(() => {
    const index = mediaClips.value.indexOf(clip)
    const left = { ...clip, id: newId(clip.kind), trimEnd: cutSource }
    const right = {
      ...clip, id: newId(clip.kind), trimStart: cutSource,
      timelineStart: start + outputDuration(left),
    }
    mediaClips.value.splice(index, 1, left, right)
    selectedMediaClipId.value = right.id
  })
}

export function duplicateMediaClip(id) {
  const clip = mediaClips.value.find((c) => c.id === id)
  if (!clip) return false
  return commit(() => {
    const copy = {
      ...clip, id: newId(clip.kind), screenClipId: null,
      timelineStart: mediaClipStart(clip) + outputDuration(clip),
    }
    mediaClips.value.push(copy)
    selectedMediaClipId.value = copy.id
    importAssetToProject(copy.assetId)
  })
}

export function toggleMediaMute(id) {
  const clip = mediaClips.value.find((c) => c.id === id)
  if (!clip) return false
  return commit(() => { clip.muted = !clip.muted })
}

/** 更新媒体轨片段属性（摄像头位置/形状/大小、音频音量等） */
export function updateMediaClip(id, patch) {
  const clip = mediaClips.value.find((c) => c.id === id)
  if (!clip) return false
  return commit(() => { Object.assign(clip, patch) })
}

// ---------------- 时间轴序列化（项目持久化） ----------------

export function serializeTimeline() {
  return clips.value.map((c) => ({
    id: c.id, assetId: c.assetId, path: c.path, name: c.name,
    duration: c.duration, width: c.width, height: c.height,
    hasAudio: c.hasAudio, camera: c.camera || null, thumb: c.thumb, trimStart: c.trimStart,
    trimEnd: c.trimEnd, speed: c.speed, muted: c.muted, volume: c.volume ?? 1,
  }))
}

export function serializeMediaTimeline() {
  syncLinkedMedia()
  return {
    tracks: JSON.parse(JSON.stringify(mediaTracks.value)),
    clips: mediaClips.value.map((c) => ({
      id: c.id, assetId: c.assetId, kind: c.kind, trackId: c.trackId,
      path: c.path, name: c.name, duration: c.duration,
      trimStart: c.trimStart, trimEnd: c.trimEnd, speed: c.speed,
      timelineStart: mediaClipStart(c), position: c.position, shape: c.shape,
      scale: c.scale, muted: c.muted, volume: c.volume ?? 1,
      screenClipId: c.screenClipId || null,
    })),
  }
}

export function restoreMediaTimeline(data) {
  const tracks = Array.isArray(data?.tracks) ? data.tracks : []
  mediaTracks.value = ['camera', 'audio'].flatMap((kind) => {
    const existing = tracks.filter((t) => t.kind === kind)
    const fallback = defaultMediaTracks().find((t) => t.kind === kind)
    return existing.length ? existing : [fallback]
  }).map((t) => ({
    ...t, visible: t.visible !== false, muted: !!t.muted, locked: !!t.locked,
  }))
  mediaClips.value = (Array.isArray(data?.clips) ? data.clips : []).map((c) => ({
    ...c, videoUrl: assetUrl(c.path), screenClipId: c.screenClipId || null,
  }))
  syncLinkedMedia()
}

export function restoreTimeline(items, media = null) {
  if (!Array.isArray(items)) return
  clips.value = items.map((c) => ({ ...c, kind: 'video', videoUrl: assetUrl(c.path) }))
  selectedClipId.value = clips.value[0]?.id || null
  selectedMediaClipId.value = null
  selectedTrackId.value = 'screen'
  if (media && (Array.isArray(media.tracks) || Array.isArray(media.clips))) {
    restoreMediaTimeline(media)
  } else {
    mediaTracks.value = defaultMediaTracks()
    mediaClips.value = clips.value.flatMap((c) => linkedMediaFor(c))
    syncLinkedMedia()
  }
  // 用真实媒体时长兜底校正：工程文件缺 duration 时（旧工程），片段不会被渲染成 0 时长
  clips.value.forEach((c) => { void fillClipMeta(c) })
  mediaClips.value.forEach((c) => { void fillMediaMeta(c) })
  timelineDirty.value = false
  clearHistory()
}

// ---------------- 导出 ----------------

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
async function bindProgress() {
  if (progressBound || !isTauri) return
  progressBound = true
  await listen('export-progress', (e) => {
    exportProgress.value = e.payload
  })
}

/**
 * 真实导出：pick_save_mp4 选择落盘位置 → export_video 交给 ffmpeg 合成
 */
export async function startExport(cfg) {
  if (!clips.value.length) return { ok: false, error: '时间轴为空，请先添加素材' }
  if (exportState.value === 'running') return { ok: false, error: '导出进行中' }
  if (clips.value.some((c) => !c.duration)) return { ok: false, error: '正在读取视频信息，请稍候再导出' }
  await bindProgress()

  let out = await invoke('pick_save_mp4')
  if (!out) return { ok: false, cancelled: true }

  // GIF 导出修正扩展名（保存对话框默认给 mp4）
  const isGif = cfg.fmt === 'GIF'
  if (isGif && !/\.gif$/i.test(out)) out = out.replace(/\.[^.\\/]+$/, '') + '.gif'

  let width, height
  if (cfg.size && cfg.size.w && cfg.size.h) {
    width = Math.max(2, Math.round(cfg.size.w))
    height = Math.max(2, Math.round(cfg.size.h))
  } else if (cfg.advRes === 'custom') {
    width = Math.max(2, Number(cfg.customW) || 1920)
    height = Math.max(2, Number(cfg.customH) || 1080)
  } else if (cfg.resolutionId && RESOLUTIONS[cfg.resolutionId]) {
    ({ w: width, h: height } = RESOLUTIONS[cfg.resolutionId])
  } else {
    const c = clips.value[0]
    width = c.width || 1920
    height = c.height || 1080
  }

  exportState.value = 'running'
  exportProgress.value = 0
  exportedPath.value = ''

  // 渲染字幕/标注为 PNG，交给后端 overlay 合成
  let overlays = []
  try {
    overlays = await prepareOverlays(width, height, cfg.fps || 30)
  } catch (e) {
    console.warn('[export] overlay prepare failed', e)
  }
  const zooms = zoomItemsForExport()
  syncLinkedMedia()
  const media_clips = mediaClips.value.map((c) => {
    const track = mediaTracks.value.find((t) => t.id === c.trackId)
    return {
      id: c.id, path: c.path, kind: c.kind,
      trim_start: c.trimStart, trim_end: c.trimEnd, speed: c.speed,
      timeline_start: mediaClipStart(c), position: c.position || 'bottomRight',
      shape: c.shape || 'round', scale: c.scale || 1,
      muted: !!c.muted || !!track?.muted, volume: c.volume ?? 1,
      visible: track?.visible !== false,
    }
  })

  const result = await invoke('export_video', {
    clips: clips.value.map((c) => ({
      id: c.id, path: c.path, name: c.name, duration: c.duration,
      trim_start: c.trimStart, trim_end: c.trimEnd,
      speed: c.speed, muted: c.muted, volume: c.volume ?? 1,
    })),
    settings: {
      width, height, fps: cfg.fps || 30,
      format: isGif ? 'gif' : 'mp4',
      background: cfg.background || '#dbe7ff',
      padding: cfg.padding || 0,
      blur: cfg.blur || 0,
      shadow: !!cfg.shadow,
      shadow_depth: cfg.shadow ? 14 : 0,
      corner_radius: cfg.cornerRadius || 0,
      background_image: cfg.backgroundImage || null,
      overlays, zooms,
      cursor: cursorItemsForExport(),
      media_clips,
      output_path: out,
    },
  }).catch((e) => ({ ok: false, error: String(e) }))

  exportState.value = result && result.ok ? 'done' : 'idle'
  if (result && result.ok) {
    exportProgress.value = 100
    exportedPath.value = result.path || out
    timelineDirty.value = false
    return { ok: true, path: exportedPath.value }
  }
  return { ok: false, error: (result && result.error) || '未知错误' }
}
