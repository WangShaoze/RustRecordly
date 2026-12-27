import { computed } from 'vue'
import {
  outputDuration, mediaTracks, mediaClips, mediaClipStart,
} from '../../stores/editor.js'

export function useMediaPlayback(currentTime, playing) {
  const mediaEls = new Map()
  const cameraMediaClips = computed(() => mediaClips.value.filter((clip) => clip.kind === 'camera'))
  const audioMediaClips = computed(() => mediaClips.value.filter((clip) => clip.kind === 'audio'))
  const activeCameraClips = computed(() => cameraMediaClips.value.filter((clip) => {
    const track = mediaTracks.value.find((item) => item.id === clip.trackId)
    const start = mediaClipStart(clip)
    return track?.visible !== false && currentTime.value >= start
      && currentTime.value < start + outputDuration(clip)
  }))

  function setMediaElement(id, element) {
    if (element) mediaEls.set(id, element)
    else mediaEls.delete(id)
  }

  function syncMediaElements() {
    for (const clip of mediaClips.value) {
      const element = mediaEls.get(clip.id)
      if (!element) continue
      const track = mediaTracks.value.find((item) => item.id === clip.trackId)
      const start = mediaClipStart(clip)
      const active = track?.visible !== false && currentTime.value >= start
        && currentTime.value < start + outputDuration(clip)
      const speed = Math.max(0.25, Math.min(4, clip.speed || 1))
      try { element.playbackRate = speed } catch { /* 忽略浏览器不支持的倍速 */ }
      element.muted = clip.kind === 'camera' || !!clip.muted || !!track?.muted
      if (clip.kind === 'audio') element.volume = Math.max(0, Math.min(1, clip.volume ?? 1))
      if (!active) {
        if (!element.paused) element.pause()
        continue
      }
      const sourceTime = clip.trimStart + (currentTime.value - start) * speed
      if (Math.abs(element.currentTime - sourceTime) > 0.2) {
        try { element.currentTime = sourceTime } catch { /* 元数据未就绪 */ }
      }
      if (playing.value && element.paused) element.play().catch(() => {})
      else if (!playing.value && !element.paused) element.pause()
    }
  }

  function stopMediaElements() {
    for (const element of mediaEls.values()) element.pause()
    mediaEls.clear()
  }

  return {
    cameraMediaClips, audioMediaClips, activeCameraClips, setMediaElement,
    syncMediaElements, stopMediaElements,
  }
}
