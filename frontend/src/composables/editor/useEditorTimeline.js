import { ref, computed } from 'vue'
import {
  clips, mediaTracks, mediaClips, outputDuration, mediaClipStart,
  toggleMute, beginTrim, applyTrim, endTrim, selectedTrackId,
  selectTrack, addMediaTrack, removeMediaTrack, toggleMediaTrackFlag,
} from '../../stores/editor.js'
import { captions, zooms } from '../../stores/overlays.js'

function createRuler(timelineTotal) {
  const zoom = ref(100)
  const visibleDuration = computed(() => timelineTotal.value * 100 / zoom.value)
  const rulerStep = computed(() => {
    const raw = visibleDuration.value / 8
    const steps = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600]
    return steps.find((step) => step >= raw) || 600
  })
  const rulerTicks = computed(() => {
    const ticks = []
    for (let sec = 0; sec <= visibleDuration.value + 0.001; sec += rulerStep.value) {
      const minutes = Math.floor(sec / 60)
      const seconds = Math.round(sec % 60)
      const label = `${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}`
      ticks.push({ left: (sec / visibleDuration.value) * 100, label })
    }
    return ticks
  })
  const tickSize = computed(() => `${(rulerStep.value / visibleDuration.value) * 100}%`)
  return { zoom, rulerTicks, tickSize }
}

function clampPercent(value, total) {
  return Math.max(0, Math.min(100, (value / total) * 100))
}

function mediaRows(kind, total) {
  const matchingTracks = mediaTracks.value.filter((track) => track.kind === kind)
  return matchingTracks.map((track) => ({
    ...track,
    removable: matchingTracks.length > 1,
    clips: mediaClips.value.filter((clip) => clip.trackId === track.id).map((clip) => ({
      id: clip.id,
      label: clip.name,
      start: clampPercent(mediaClipStart(clip), total),
      width: Math.max(1, clampPercent(outputDuration(clip), total)),
      color: `var(--track-${kind})`,
      linked: !!clip.screenClipId,
    })),
  }))
}

function createTracks({ timelineTotal, timelineClips, fmtZoom }) {
  return computed(() => {
    const total = timelineTotal.value
    const pct = (value) => clampPercent(value, total)
    const zoomClips = zooms.value.map((item) => ({
      id: item.id,
      label: `缩放 ${fmtZoom(item.amount || 1.25)}`,
      start: pct(item.start),
      width: Math.max(1, pct(item.end - item.start)),
      color: 'var(--track-effect)',
    }))
    const captionClips = captions.value.map((item) => ({
      id: item.id,
      label: item.text || '（空字幕）',
      start: pct(item.start),
      width: Math.max(1, pct(item.end - item.start)),
      color: 'var(--track-caption)',
    }))
    return [
      { id: 'zoom', kind: 'zoom', name: '缩放', clips: zoomClips },
      { id: 'screen', kind: 'video', name: '录屏', clips: timelineClips.value },
      ...mediaRows('camera', total),
      ...mediaRows('audio', total),
      { id: 'caption', kind: 'caption', name: '字幕', clips: captionClips },
    ]
  })
}

export function useEditorTimeline(options) {
  const { timelineTotal, selectClip, selectMediaClip, selectOverlay } = options
  const { zoom, rulerTicks, tickSize } = createRuler(timelineTotal)
  const tracks = createTracks(options)
  const trackVisible = ref(true)
  const trackLocked = ref(false)

  /** 点击轨道名：选中该轨道首个素材，属性栏展示对应参数 */
  function selectTrackItem(track) {
    selectTrack(track.id)
    const first = track.clips && track.clips[0]
    if (!first) return
    if (track.kind === 'video') selectClip(first.id)
    else if (track.kind === 'camera' || track.kind === 'audio') selectMediaClip(first.id)
    else selectOverlay(first.id)
  }

  function toggleTrackMute() {
    const allMuted = clips.value.length > 0 && clips.value.every((clip) => clip.muted)
    for (const clip of clips.value) if (clip.muted !== allMuted) toggleMute(clip.id)
  }

  function onTrimDragStart(event, item, edge) {
    event.stopPropagation()
    event.preventDefault()
    if (clips.value.some((clip) => clip.id === item.id)) selectClip(item.id)
    else selectMediaClip(item.id)
    const before = beginTrim()
    const startX = event.clientX
    const area = event.currentTarget.closest('.tracks-area')
    const pxPerSec = (area?.clientWidth || 800) / Math.max(0.1, timelineTotal.value)
    const onMove = (moveEvent) => {
      const deltaSec = (moveEvent.clientX - startX) / pxPerSec
      const clip = clips.value.find((c) => c.id === item.id)
        || mediaClips.value.find((c) => c.id === item.id)
      if (!clip) return
      const current = edge === 'start' ? clip.trimStart : clip.trimEnd
      applyTrim(item.id, edge, current + deltaSec * clip.speed)
    }
    const onUp = () => {
      window.removeEventListener('pointermove', onMove)
      window.removeEventListener('pointerup', onUp)
      endTrim(before)
    }
    window.addEventListener('pointermove', onMove)
    window.addEventListener('pointerup', onUp)
  }

  return {
    zoom, rulerTicks, tickSize, tracks, trackVisible, trackLocked,
    selectedTrackId, selectTrack, selectTrackItem, addMediaTrack, removeMediaTrack, toggleMediaTrackFlag,
    toggleTrackMute, onTrimDragStart,
  }
}
