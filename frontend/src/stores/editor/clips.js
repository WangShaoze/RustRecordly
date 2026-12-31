import { assetUrl } from '../../api'
import { importAssetToProject, releaseAsset } from '../assets'
import {
  clips, mediaTracks, mediaClips, selectedClipId, selectedMediaClip,
  selectedMediaClipId, selectedTrackId, totalDuration, MIN_SOURCE, newId,
  outputDuration, mediaClipStart, snapshot, pushHistory, markDirty, commit,
} from './timeline.js'
import {
  linkedMediaFor, syncLinkedMedia, fillClipMeta, fillMediaMeta,
} from './media.js'

function createScreenClip(asset) {
  const duration = (asset.duration || 0) / 1000
  return {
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
}

function mediaTrackEnd(trackId) {
  return mediaClips.value
    .filter((clip) => clip.trackId === trackId)
    .reduce((end, clip) => Math.max(end, mediaClipStart(clip) + outputDuration(clip)), 0)
}

function createIndependentMediaClip(asset, track, timelineStart) {
  const duration = (asset.duration || 0) / 1000
  return {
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
    timelineStart,
    position: 'bottomRight',
    shape: 'round',
    scale: 1,
    x: null,
    y: null,
    boxWidth: null,
    boxHeight: null,
    cornerRadius: 0.14,
    margin: 0.04,
    frameStyle: 'standard',
    shadow: 0,
    softBlur: 0.5,
    mirror: false,
    followZoom: false,
    muted: false,
    volume: 1,
    screenClipId: null,
  }
}

/** 从素材添加录屏片段。recordHistory=false 用于打开项目时静默载入 */
export function addAssetClip(asset, recordHistory = true) {
  if (!asset || asset.kind === 'audio') return null
  const existing = clips.value.find((clip) => clip.assetId === asset.id)
  if (existing) {
    selectedClipId.value = existing.id
    selectedMediaClipId.value = null
    return existing
  }
  const clip = createScreenClip(asset)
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
  const track = mediaTracks.value.find((item) => item.id === selectedTrackId.value)
  if (!track) return addAssetClip(asset)
  if (track.kind === 'camera' && asset?.kind === 'audio') return null
  if (track.kind === 'audio' && asset && asset.kind !== 'audio' && !asset.hasAudio) return null
  const duration = (asset?.duration || 0) / 1000
  if (!asset || duration <= 0) return null
  const timelineStart = Math.min(mediaTrackEnd(track.id), totalDuration.value)
  const clip = createIndependentMediaClip(asset, track, timelineStart)
  commit(() => {
    mediaClips.value.push(clip)
    selectedMediaClipId.value = clip.id
    selectedClipId.value = null
    importAssetToProject(asset.id)
  })
  fillMediaMeta(clip)
  return clip
}

export function removeClip(id) {
  const index = clips.value.findIndex((clip) => clip.id === id)
  if (index < 0) return false
  return commit(() => {
    const clip = clips.value[index]
    const selectedLinked = selectedMediaClip.value?.screenClipId === id
    releaseAsset(clip.assetId)
    clips.value.splice(index, 1)
    mediaClips.value = mediaClips.value.filter((item) => item.screenClipId !== id)
    if (selectedLinked) selectedMediaClipId.value = null
    if (selectedClipId.value === id) {
      selectedClipId.value = clips.value[Math.min(index, clips.value.length - 1)]?.id || null
    }
    syncLinkedMedia()
  })
}

/** 裁剪片段头尾。edge: 'start' | 'end'，value 为源时间秒 */
export function trimClip(clipId, edge, value) {
  const clip = clips.value.find((item) => item.id === clipId)
  if (!clip || !Number.isFinite(value)) return false
  const nextValue = Math.max(0, value)
  return commit(() => {
    if (edge === 'start') {
      const next = Math.min(nextValue, clip.trimEnd - MIN_SOURCE)
      if (next < 0 || Math.abs(next - clip.trimStart) < 1e-4) return false
      clip.trimStart = next
    } else {
      const upper = clip.duration > 0 ? clip.duration : clip.trimEnd + 3600
      const next = Math.max(clip.trimStart + MIN_SOURCE, Math.min(nextValue, upper))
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
  const clip = clips.value.find((item) => item.id === clipId)
    || mediaClips.value.find((item) => item.id === clipId)
  if (!clip || clip.screenClipId || !Number.isFinite(value)) return
  const nextValue = Math.max(0, value)
  if (edge === 'start') clip.trimStart = Math.min(nextValue, clip.trimEnd - MIN_SOURCE)
  else {
    const upper = clip.duration > 0 ? clip.duration : clip.trimEnd + 3600
    clip.trimEnd = Math.max(clip.trimStart + MIN_SOURCE, Math.min(nextValue, upper))
  }
  if (clips.value.includes(clip)) syncLinkedMedia()
}

export function endTrim(before) {
  if (!before) return
  const now = snapshot()
  const clipsChanged = JSON.stringify(before.clips) !== JSON.stringify(now.clips)
  const mediaChanged = JSON.stringify(before.mediaClips) !== JSON.stringify(now.mediaClips)
  if (!clipsChanged && !mediaChanged) return
  pushHistory(before)
  markDirty()
}

/** 变速：只改 speed，源区间不变，输出时长随之变化 */
export function changeSpeed(clipId, speed) {
  const clip = clips.value.find((item) => item.id === clipId)
  if (!clip || !Number.isFinite(speed)) return false
  const nextSpeed = Math.max(0.25, Math.min(4, speed))
  if (Math.abs(nextSpeed - clip.speed) < 1e-4) return false
  return commit(() => {
    clip.speed = nextSpeed
    syncLinkedMedia()
  })
}

/** 片段音量（0–2） */
export function changeVolume(clipId, volume) {
  const clip = clips.value.find((item) => item.id === clipId)
  if (!clip || !Number.isFinite(volume)) return false
  const nextVolume = Math.max(0, Math.min(2, volume))
  if (Math.abs(nextVolume - (clip.volume ?? 1)) < 1e-3) return false
  return commit(() => {
    clip.volume = nextVolume
    for (const media of mediaClips.value) {
      if (media.screenClipId === clipId && media.kind === 'audio') media.volume = nextVolume
    }
  })
}

/** 静音切换 */
export function toggleMute(clipId) {
  const clip = clips.value.find((item) => item.id === clipId)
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
  const index = clips.value.findIndex((clip) => clip.id === clipId)
  if (index < 0 || !Number.isFinite(timelineTime)) return false
  const clip = clips.value[index]
  let offset = 0
  for (let i = 0; i < index; i++) offset += outputDuration(clips.value[i])
  const local = timelineTime - offset
  const output = outputDuration(clip)
  if (local < MIN_SOURCE || local > output - MIN_SOURCE) return false
  const cutSource = clip.trimStart + local * clip.speed
  if (cutSource <= clip.trimStart || cutSource >= clip.trimEnd) return false
  return commit(() => {
    const linked = mediaClips.value.filter((item) => item.screenClipId === clip.id)
    const left = { ...clip, id: newId('clip'), trimEnd: cutSource }
    const right = { ...clip, id: newId('clip'), trimStart: cutSource }
    clips.value.splice(index, 1, left, right)
    mediaClips.value = mediaClips.value.filter((item) => item.screenClipId !== clip.id)
    for (const part of [left, right]) {
      const linkedParts = linked.map((media) => ({
        ...media,
        id: newId(media.kind),
        screenClipId: part.id,
        trimStart: part.trimStart,
        trimEnd: part.trimEnd,
      }))
      mediaClips.value.push(...linkedParts)
    }
    syncLinkedMedia()
    selectedClipId.value = right.id
    selectedMediaClipId.value = null
  })
}

/** 移动片段顺序：dir = -1 前移 / +1 后移 */
export function moveClip(clipId, dir) {
  const index = clips.value.findIndex((clip) => clip.id === clipId)
  const target = index + dir
  if (index < 0 || target < 0 || target >= clips.value.length) return false
  return commit(() => {
    const current = clips.value[index]
    clips.value[index] = clips.value[target]
    clips.value[target] = current
    syncLinkedMedia()
  })
}

/** 复制片段：紧随其后插入同素材副本 */
export function duplicateClip(clipId) {
  const index = clips.value.findIndex((clip) => clip.id === clipId)
  if (index < 0) return false
  return commit(() => {
    const source = clips.value[index]
    const linked = mediaClips.value.filter((clip) => clip.screenClipId === clipId)
    const copy = { ...source, id: newId('clip') }
    clips.value.splice(index + 1, 0, copy)
    mediaClips.value.push(...linked.map((media) => ({
      ...media,
      id: newId(media.kind),
      screenClipId: copy.id,
    })))
    syncLinkedMedia()
    selectedClipId.value = copy.id
    selectedMediaClipId.value = null
  })
}
