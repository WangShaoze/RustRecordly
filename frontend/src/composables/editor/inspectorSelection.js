import { computed } from 'vue'
import {
  selectedClipId, mediaClips, selectedMediaClipId, selectedTrackId, mediaClipStart,
} from '../../stores/editor.js'
import {
  captions, annotations, zooms, selectedOverlayId, findOverlay,
} from '../../stores/overlays.js'

function getOverlayKind(overlay) {
  if (!overlay) return ''
  if (captions.value.includes(overlay)) return 'caption'
  if (annotations.value.includes(overlay)) return 'annotation'
  if (zooms.value.includes(overlay)) return 'zoom'
  return ''
}

export function useInspectorSelection({ timelineClips, currentTime, seekToTime }) {
  const selectedOverlay = computed(() => findOverlay(selectedOverlayId.value))
  const selectedOverlayKind = computed(() => getOverlayKind(selectedOverlay.value))
  const selectedCaption = computed(() => selectedOverlayKind.value === 'caption' ? selectedOverlay.value : null)
  const selectedZoom = computed(() => selectedOverlayKind.value === 'zoom' ? selectedOverlay.value : null)

  function selectOverlay(id) {
    selectedOverlayId.value = id
    selectedClipId.value = null
    selectedMediaClipId.value = null
    const overlay = findOverlay(id)
    if (overlay) {
      if (zooms.value.includes(overlay)) {
        seekToTime(overlay.start + Math.min(0.7, Math.max(0.1, (overlay.end - overlay.start) * 0.35)))
      } else {
        seekToTime(overlay.start)
      }
    }
  }

  function selectClip(id) {
    selectedClipId.value = id
    selectedMediaClipId.value = null
    selectedOverlayId.value = null
    selectedTrackId.value = 'screen'
    const item = timelineClips.value.find((clip) => clip.id === id)
    if (item) currentTime.value = item.offset
  }

  function selectMediaClip(id) {
    const clip = mediaClips.value.find((item) => item.id === id)
    if (!clip) return
    selectedMediaClipId.value = id
    selectedClipId.value = null
    selectedOverlayId.value = null
    selectedTrackId.value = clip.trackId
    seekToTime(mediaClipStart(clip))
  }

  function updateOverlayTime(overlay, field, value) {
    const time = Number(value)
    if (!Number.isFinite(time)) return
    overlay[field] = Math.max(0, time)
    if (overlay.end <= overlay.start) overlay.end = overlay.start + 0.5
  }

  return {
    selectedOverlay, selectedOverlayKind, selectedCaption, selectedZoom,
    selectOverlay, selectClip, selectMediaClip, updateOverlayTime,
  }
}
