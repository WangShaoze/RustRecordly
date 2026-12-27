import { ref, computed } from 'vue'
import { clips, totalDuration, outputDuration } from '../../stores/editor.js'

export function usePlaybackTimeline() {
  const currentTime = ref(0)
  const timelineTotal = computed(() => Math.max(totalDuration.value, 1))
  const timelineClips = computed(() => {
    let acc = 0
    return clips.value.map((clip) => {
      const dur = outputDuration(clip)
      const item = {
        id: clip.id, label: clip.name, start: (acc / timelineTotal.value) * 100,
        width: Math.max(1, (dur / timelineTotal.value) * 100),
        color: 'var(--track-video)', offset: acc, dur,
      }
      acc += dur
      return item
    })
  })
  const activeTimelineClip = computed(() => {
    let acc = 0
    for (const item of timelineClips.value) {
      const clip = clips.value.find((candidate) => candidate.id === item.id)
      if (!clip) continue
      if (currentTime.value >= acc && currentTime.value < acc + item.dur) {
        return { item, clip, local: currentTime.value - acc }
      }
      acc += item.dur
    }
    const last = timelineClips.value[timelineClips.value.length - 1]
    if (last) {
      const clip = clips.value.find((candidate) => candidate.id === last.id)
      if (clip) return { item: last, clip, local: Math.max(0, last.dur - 0.001) }
    }
    return null
  })
  const previewSrc = computed(() => activeTimelineClip.value?.clip?.videoUrl || '')
  const playheadPct = computed(() => Math.min(100, (currentTime.value / timelineTotal.value) * 100))
  const timeDisplay = computed(() => {
    const totalSec = Math.floor(currentTime.value)
    const minutes = String(Math.floor(totalSec / 60)).padStart(2, '0')
    const seconds = String(totalSec % 60).padStart(2, '0')
    return `00:${minutes}:${seconds}`
  })

  return {
    currentTime, timelineTotal, timelineClips, activeTimelineClip, previewSrc,
    playheadPct, timeDisplay,
  }
}
