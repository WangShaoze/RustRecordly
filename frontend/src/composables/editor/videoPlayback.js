import { ref, watch, nextTick } from 'vue'
import {
  selectedClipId, totalDuration, mediaTracks, mediaClips,
} from '../../stores/editor.js'

export function useVideoTransport(timeline, media, playing) {
  const videoEl = ref(null)
  const videoAspect = ref(16 / 9)

  function applyClipStart() {
    const video = videoEl.value
    const info = timeline.activeTimelineClip.value
    if (!video || !info) return
    try { video.playbackRate = Math.max(0.25, Math.min(4, info.clip.speed || 1)) } catch { /* ignore */ }
    const local = Math.max(0, Math.min(info.item.dur - 0.01, info.local || 0))
    const sourceTime = info.clip.trimStart + local * info.clip.speed
    try { video.currentTime = sourceTime } catch { /* 元数据未就绪 */ }
  }

  function onLoadedMetadata() {
    const video = videoEl.value
    if (video && video.videoWidth > 0 && video.videoHeight > 0) {
      videoAspect.value = video.videoWidth / video.videoHeight
    }
    applyClipStart()
  }

  function togglePlay() {
    const video = videoEl.value
    if (!video || !timeline.previewSrc.value) return
    if (playing.value) { video.pause(); playing.value = false; media.syncMediaElements() }
    else {
      if (timeline.currentTime.value >= totalDuration.value - 0.01) seekToTime(0)
      applyClipStart()
      video.play().catch(() => {})
      playing.value = true
      media.syncMediaElements()
    }
  }

  function seekToTime(time) {
    timeline.currentTime.value = Math.max(0, Math.min(totalDuration.value, time))
    applyClipStart()
    nextTick(media.syncMediaElements)
  }

  /** 相对快进/后退（预览控制条使用） */
  function seekBy(delta) {
    seekToTime(timeline.currentTime.value + delta)
  }

  return { videoEl, videoAspect, applyClipStart, onLoadedMetadata, togglePlay, seekToTime, seekBy }
}

export function useVideoProgress(timeline, media, playing, videoEl) {
  function onVideoPlay() { playing.value = true; media.syncMediaElements() }
  function onVideoPause() { playing.value = false; media.syncMediaElements() }

  function advanceToNext() {
    const index = timeline.timelineClips.value.findIndex((item) => item.id === timeline.activeTimelineClip.value?.item?.id)
    const next = timeline.timelineClips.value[index + 1]
    const video = videoEl.value
    if (next) {
      timeline.currentTime.value = next.offset
      selectedClipId.value = next.id
    } else {
      playing.value = false
      if (video) video.pause()
      timeline.currentTime.value = totalDuration.value
    }
  }

  function onVideoTime() {
    const video = videoEl.value
    const info = timeline.activeTimelineClip.value
    if (!video || !info) return
    const sourceTime = video.currentTime
    if (sourceTime >= info.clip.trimEnd - 0.04) { advanceToNext(); return }
    const local = Math.max(0, (sourceTime - info.clip.trimStart) / Math.max(0.05, info.clip.speed))
    timeline.currentTime.value = Math.min(info.item.offset + local, info.item.offset + info.item.dur)
    media.syncMediaElements()
  }

  function onVideoEnd() { advanceToNext() }
  return { onVideoPlay, onVideoPause, onVideoEnd, onVideoTime }
}

export function watchVideoPlayback(timeline, media, transport, playing) {
  watch(selectedClipId, (id) => {
    const item = timeline.timelineClips.value.find((clip) => clip.id === id)
    if (!item) return
    timeline.currentTime.value = item.offset
    nextTick(transport.applyClipStart)
  })
  watch(timeline.timelineClips, () => { nextTick(transport.applyClipStart) })
  watch([mediaClips, mediaTracks], () => nextTick(media.syncMediaElements), { deep: true })
  watch(timeline.previewSrc, () => {
    nextTick(() => {
      transport.applyClipStart()
      if (playing.value) transport.videoEl.value?.play().catch(() => {})
    })
  })
}
