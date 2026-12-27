import { ref, computed, watch, onMounted } from 'vue'
import { currentProject } from '../../stores/project.js'
import { clips, outputDuration } from '../../stores/editor.js'
import { zooms } from '../../stores/overlays.js'
import {
  cursorCfg, ensureCursorTelemetry, generateAutoZooms, countTimelineClicks,
  shouldAutoInitZoom, markAutoZoomInitialized, telemetryMap,
} from '../../stores/cursor.js'

function collectClickTimes(timelineClips) {
  const times = []
  let offset = 0
  for (const clip of timelineClips) {
    const meta = telemetryMap[clip.path]
    if (meta?.clicks?.length) {
      for (const click of meta.clicks) {
        if (click.t < clip.trimStart || click.t > clip.trimEnd) continue
        times.push(offset + (click.t - clip.trimStart) / (clip.speed || 1))
      }
    }
    offset += outputDuration(clip)
  }
  return times.sort((a, b) => a - b)
}

export function useEditorAutoZoom(seekToTime, currentTime) {
  const autoZoomStatus = ref('')
  const totalClicksCount = computed(() => countTimelineClicks(clips.value))

  function hasTelemetryPoints() {
    return clips.value.some((c) => (telemetryMap[c.path]?.points?.length || 0) > 0)
  }

  async function regenerateAutoZooms(manual = true) {
    await ensureCursorTelemetry(clips.value)
    const n = generateAutoZooms(clips.value, cursorCfg.autoZoomAmount || 1.8)
    markAutoZoomInitialized(clips.value, currentProject.value?.id)
    if (n > 0) {
      autoZoomStatus.value = `已按 ${totalClicksCount.value} 次点击生成 ${n} 段自动缩放`
      if (manual && zooms.value[0]) {
        const z0 = zooms.value[0]
        seekToTime(z0.start + Math.min(0.8, (z0.end - z0.start) * 0.45))
      }
    } else {
      autoZoomStatus.value = manual
        ? (hasTelemetryPoints() ? '录制期间没有鼠标点击，未生成自动缩放' : '这段视频没有鼠标轨迹记录（旧录制或外部导入），录制新视频后会自动采集')
        : ''
    }
  }

  async function initAutoZoomOnMount() {
    await ensureCursorTelemetry(clips.value)
    if (currentProject.value?.restoredSavedOverlays) return
    const keyProject = currentProject.value?.id
    if (shouldAutoInitZoom(clips.value, keyProject)) {
      if (zooms.value.length === 0 && totalClicksCount.value > 0) {
        const n = generateAutoZooms(clips.value, cursorCfg.autoZoomAmount || 1.8)
        autoZoomStatus.value = `已按鼠标点击自动生成 ${n} 段缩放`
        const first = zooms.value[0]
        if (first) seekToTime(first.start + Math.min(0.8, (first.end - first.start) * 0.45))
      }
      markAutoZoomInitialized(clips.value, keyProject)
    }
  }
  onMounted(() => { initAutoZoomOnMount() })
  watch(() => clips.value.map((c) => c.path).join('|'), () => { initAutoZoomOnMount() })

  function jumpToNextClick() {
    const times = collectClickTimes(clips.value)
    if (!times.length) {
      autoZoomStatus.value = '当前素材没有鼠标点击记录'
      return
    }
    const next = times.find((t) => t > currentTime.value + 0.3) ?? times[0]
    seekToTime(Math.max(0, next - 0.15))
  }

  return { autoZoomStatus, totalClicksCount, regenerateAutoZooms, jumpToNextClick }
}
