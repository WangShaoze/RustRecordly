import { ref, computed } from 'vue'
import {
  clips, mediaTracks, mediaClips, outputDuration, mediaClipStart,
  toggleMute, beginTrim, applyTrim, endTrim, selectedTrackId,
  selectTrack, addMediaTrack, removeMediaTrack, toggleMediaTrackFlag,
} from '../../stores/editor.js'
import { captions, zooms } from '../../stores/overlays.js'

export function useEditorTimeline({ timelineTotal, timelineClips, fmtZoom, selectClip, selectMediaClip }) {
  const zoom = ref(100)
  const visibleDuration = computed(() => timelineTotal.value * 100 / zoom.value)
  const rulerStep = computed(() => {
    const raw = visibleDuration.value / 8
    const steps = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600]
    return steps.find((s) => s >= raw) || 600
  })
  const rulerTicks = computed(() => {
    const step = rulerStep.value
    const ticks = []
    for (let sec = 0; sec <= visibleDuration.value + 0.001; sec += step) {
      const m = Math.floor(sec / 60), s = Math.round(sec % 60)
      ticks.push({ left: (sec / visibleDuration.value) * 100, label: `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}` })
    }
    return ticks
  })
  const tickSize = computed(() => `${(rulerStep.value / visibleDuration.value) * 100}%`)

  const trackVisible = ref(true)
  const trackLocked = ref(false)
  const tracks = computed(() => {
    const total = timelineTotal.value
    const pct = (t) => Math.max(0, Math.min(100, (t / total) * 100))
    const zoomClips = zooms.value.map((z) => ({
      id: z.id, label: `缩放 ${fmtZoom(z.amount || 1.25)}`, start: pct(z.start),
      width: Math.max(1, pct(z.end - z.start)), color: 'var(--track-effect)',
    }))
    const captionClips = captions.value.map((c) => ({
      id: c.id, label: c.text || '（空字幕）', start: pct(c.start),
      width: Math.max(1, pct(c.end - c.start)), color: 'var(--track-caption)',
    }))
    const mediaRows = (kind) => mediaTracks.value.filter((t) => t.kind === kind).map((track) => ({
      ...track,
      removable: mediaTracks.value.filter((t) => t.kind === kind).length > 1,
      clips: mediaClips.value.filter((c) => c.trackId === track.id).map((c) => ({
        id: c.id, label: c.name, start: pct(mediaClipStart(c)),
        width: Math.max(1, pct(outputDuration(c))),
        color: `var(--track-${kind})`, linked: !!c.screenClipId,
      })),
    }))
    return [
      { id: 'zoom', kind: 'zoom', name: '缩放', clips: zoomClips },
      { id: 'screen', kind: 'video', name: '录屏', clips: timelineClips.value },
      ...mediaRows('camera'),
      ...mediaRows('audio'),
      { id: 'caption', kind: 'caption', name: '字幕', clips: captionClips },
    ]
  })

  function toggleTrackMute() {
    const allMuted = clips.value.length > 0 && clips.value.every((c) => c.muted)
    for (const c of clips.value) if (c.muted !== allMuted) toggleMute(c.id)
  }
  function onTrimDragStart(e, item, edge) {
    e.stopPropagation()
    e.preventDefault()
    if (clips.value.some((c) => c.id === item.id)) selectClip(item.id)
    else selectMediaClip(item.id)
    const before = beginTrim()
    const startX = e.clientX
    const area = e.currentTarget.closest('.tracks-area')
    const pxPerSec = (area?.clientWidth || 800) / Math.max(0.1, timelineTotal.value)
    const onMove = (ev) => {
      const deltaSec = (ev.clientX - startX) / pxPerSec
      const clip = clips.value.find((c) => c.id === item.id) || mediaClips.value.find((c) => c.id === item.id)
      if (!clip) return
      if (edge === 'start') applyTrim(item.id, 'start', clip.trimStart + deltaSec * clip.speed)
      else applyTrim(item.id, 'end', clip.trimEnd + deltaSec * clip.speed)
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
    selectedTrackId, selectTrack, addMediaTrack, removeMediaTrack, toggleMediaTrackFlag,
    toggleTrackMute, onTrimDragStart,
  }
}
