import { invoke, assetUrl } from '../../api'
import { importAssetToProject, releaseAsset } from '../assets'
import {
  clips, mediaTracks, mediaClips, selectedMediaClipId, selectedTrackId,
  MIN_SOURCE, newId, outputDuration, mediaClipStart, screenClipStart, commit,
  cameraShadowStrength, cameraSoftBlur,
} from './timeline.js'

export function syncLinkedMedia() {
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

export function linkedMediaFor(screen) {
  const audioTrack = mediaTracks.value.find((track) => track.kind === 'audio')
  const cameraTrack = mediaTracks.value.find((track) => track.kind === 'camera')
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
    result.push({
      ...common,
      id: newId('audio'), kind: 'audio', trackId: audioTrack.id,
      videoUrl: assetUrl(screen.path),
    })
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
      position: screen.camera.position || 'bottomRight', shape: screen.camera.shape || 'round',
      scale: Number(screen.camera.scale) || 1,
      x: screen.camera.x ?? null, y: screen.camera.y ?? null,
      boxWidth: screen.camera.boxWidth ?? null, boxHeight: screen.camera.boxHeight ?? null,
      cornerRadius: Number(screen.camera.cornerRadius ?? 0.14),
      margin: Number(screen.camera.margin ?? 0.04),
      frameStyle: screen.camera.frameStyle || 'standard',
      shadow: cameraShadowStrength(screen.camera.shadow), softBlur: cameraSoftBlur(screen.camera.softBlur),
      mirror: !!screen.camera.mirror,
      followZoom: !!screen.camera.followZoom,
      muted: true,
    })
  }
  return result
}

export async function fillMediaMeta(clip) {
  const meta = await invoke('probe_video', { path: clip.path }).catch(() => null)
  if (!meta || !mediaClips.value.includes(clip)) return
  const duration = Number(meta.duration) || 0
  if (duration > 0 && !clip.screenClipId) {
    clip.duration = duration
    if (clip.trimEnd <= clip.trimStart) clip.trimEnd = duration
  }
}

export async function fillClipMeta(clip) {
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
  // 用户未手动改过修剪范围时，跟随真实时长。
  if (!clip.trimEnd || clip.trimEnd === clip.trimStart) clip.trimEnd = clip.duration
  syncLinkedMedia()
}

export function removeMediaClip(id) {
  const index = mediaClips.value.findIndex((clip) => clip.id === id)
  if (index < 0) return false
  return commit(() => {
    const clip = mediaClips.value[index]
    if (!clip.screenClipId) releaseAsset(clip.assetId)
    mediaClips.value.splice(index, 1)
    if (selectedMediaClipId.value === id) selectedMediaClipId.value = null
  })
}

export function selectTrack(id) {
  selectedTrackId.value = id
}

export function addMediaTrack(kind) {
  if (!['camera', 'audio'].includes(kind)) return null
  const number = mediaTracks.value
    .filter((track) => track.kind === kind)
    .reduce((max, track) => Math.max(max, Number(track.name.match(/(\d+)$/)?.[1]) || 0), 0) + 1
  const track = {
    id: newId(kind),
    kind,
    name: `${kind === 'camera' ? '摄像头' : '音频'} ${number}`,
    visible: true,
    muted: false,
    locked: false,
  }
  commit(() => {
    mediaTracks.value.push(track)
    selectedTrackId.value = track.id
  })
  return track
}

export function removeMediaTrack(id) {
  const track = mediaTracks.value.find((item) => item.id === id)
  if (!track) return false
  const sameKind = mediaTracks.value.filter((item) => item.kind === track.kind)
  if (sameKind.length <= 1) return false
  return commit(() => {
    const independentClips = mediaClips.value.filter((clip) => (
      clip.trackId === id && !clip.screenClipId
    ))
    for (const clip of independentClips) releaseAsset(clip.assetId)
    mediaClips.value = mediaClips.value.filter((clip) => clip.trackId !== id)
    mediaTracks.value = mediaTracks.value.filter((item) => item.id !== id)
    if (selectedTrackId.value === id) {
      selectedTrackId.value = sameKind.find((item) => item.id !== id)?.id || 'screen'
    }
    if (!mediaClips.value.some((clip) => clip.id === selectedMediaClipId.value)) {
      selectedMediaClipId.value = null
    }
  })
}

export function toggleMediaTrackFlag(id, key) {
  const track = mediaTracks.value.find((item) => item.id === id)
  if (!track || !['visible', 'muted', 'locked'].includes(key)) return false
  return commit(() => {
    track[key] = !track[key]
  })
}

export function splitMediaClipAt(id, timelineTime) {
  const clip = mediaClips.value.find((item) => item.id === id)
  if (!clip || clip.screenClipId || !Number.isFinite(timelineTime)) return false
  const start = mediaClipStart(clip)
  const local = timelineTime - start
  const output = outputDuration(clip)
  if (local < MIN_SOURCE || local > output - MIN_SOURCE) return false
  const cutSource = clip.trimStart + local * clip.speed
  return commit(() => {
    const index = mediaClips.value.indexOf(clip)
    const left = { ...clip, id: newId(clip.kind), trimEnd: cutSource }
    const right = {
      ...clip,
      id: newId(clip.kind),
      trimStart: cutSource,
      timelineStart: start + outputDuration(left),
    }
    mediaClips.value.splice(index, 1, left, right)
    selectedMediaClipId.value = right.id
  })
}

export function duplicateMediaClip(id) {
  const clip = mediaClips.value.find((item) => item.id === id)
  if (!clip) return false
  return commit(() => {
    const copy = {
      ...clip,
      id: newId(clip.kind),
      screenClipId: null,
      timelineStart: mediaClipStart(clip) + outputDuration(clip),
    }
    mediaClips.value.push(copy)
    selectedMediaClipId.value = copy.id
    importAssetToProject(copy.assetId)
  })
}

export function toggleMediaMute(id) {
  const clip = mediaClips.value.find((item) => item.id === id)
  if (!clip) return false
  return commit(() => {
    clip.muted = !clip.muted
  })
}

/** 更新媒体轨片段属性（摄像头位置/形状/大小、音频音量等） */
export function updateMediaClip(id, patch) {
  const clip = mediaClips.value.find((item) => item.id === id)
  if (!clip) return false
  return commit(() => {
    Object.assign(clip, patch)
  })
}
