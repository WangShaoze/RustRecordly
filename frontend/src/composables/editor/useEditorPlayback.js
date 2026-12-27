import { ref, computed, watch, nextTick, onMounted, onUnmounted } from 'vue'
import {
  clips, selectedClipId, totalDuration, outputDuration,
  mediaTracks, mediaClips, mediaClipStart,
} from '../../stores/editor.js'
import { captions, annotations, zooms, renderPreview } from '../../stores/overlays.js'
import { cursorCfg, renderCursorOverlay } from '../../stores/cursor.js'

export function useEditorPlayback() {
  const previewScale = ref(100)
  const previewCanvas = ref(null)
  const videoEl = ref(null)
  const playing = ref(false)
  const currentTime = ref(0)
  const timelineTotal = computed(() => Math.max(totalDuration.value, 1))

  const timelineClips = computed(() => {
    let acc = 0
    return clips.value.map((c) => {
      const dur = outputDuration(c)
      const item = {
        id: c.id, label: c.name, start: (acc / timelineTotal.value) * 100,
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
      const c = clips.value.find((x) => x.id === item.id)
      if (!c) continue
      if (currentTime.value >= acc && currentTime.value < acc + item.dur) {
        return { item, clip: c, local: currentTime.value - acc }
      }
      acc += item.dur
    }
    const last = timelineClips.value[timelineClips.value.length - 1]
    if (last) {
      const c = clips.value.find((x) => x.id === last.id)
      if (c) return { item: last, clip: c, local: Math.max(0, last.dur - 0.001) }
    }
    return null
  })

  const previewSrc = computed(() => activeTimelineClip.value?.clip?.videoUrl || '')
  const cameraMediaClips = computed(() => mediaClips.value.filter((c) => c.kind === 'camera'))
  const audioMediaClips = computed(() => mediaClips.value.filter((c) => c.kind === 'audio'))
  const activeCameraClips = computed(() => cameraMediaClips.value.filter((clip) => {
    const track = mediaTracks.value.find((t) => t.id === clip.trackId)
    const start = mediaClipStart(clip)
    return track?.visible !== false && currentTime.value >= start
      && currentTime.value < start + outputDuration(clip)
  }))
  const mediaEls = new Map()
  function setMediaElement(id, el) {
    if (el) mediaEls.set(id, el)
    else mediaEls.delete(id)
  }
  function syncMediaElements() {
    for (const clip of mediaClips.value) {
      const el = mediaEls.get(clip.id)
      if (!el) continue
      const track = mediaTracks.value.find((t) => t.id === clip.trackId)
      const start = mediaClipStart(clip)
      const active = track?.visible !== false && currentTime.value >= start
        && currentTime.value < start + outputDuration(clip)
      const speed = Math.max(0.25, Math.min(4, clip.speed || 1))
      try { el.playbackRate = speed } catch { /* 忽略浏览器不支持的倍速 */ }
      el.muted = clip.kind === 'camera' || !!clip.muted || !!track?.muted
      if (clip.kind === 'audio') el.volume = Math.max(0, Math.min(1, clip.volume ?? 1))
      if (!active) {
        if (!el.paused) el.pause()
        continue
      }
      const sourceTime = clip.trimStart + (currentTime.value - start) * speed
      if (Math.abs(el.currentTime - sourceTime) > 0.2) {
        try { el.currentTime = sourceTime } catch { /* 元数据未就绪 */ }
      }
      if (playing.value && el.paused) el.play().catch(() => {})
      else if (!playing.value && !el.paused) el.pause()
    }
  }
  const playheadPct = computed(() => Math.min(100, (currentTime.value / timelineTotal.value) * 100))
  const timeDisplay = computed(() => {
    const totalSec = Math.floor(currentTime.value)
    const m = String(Math.floor(totalSec / 60)).padStart(2, '0')
    const s = String(totalSec % 60).padStart(2, '0')
    return `00:${m}:${s}`
  })

  function applyClipStart() {
    const v = videoEl.value
    const info = activeTimelineClip.value
    if (!v || !info) return
    try { v.playbackRate = Math.max(0.25, Math.min(4, info.clip.speed || 1)) } catch { /* ignore */ }
    const local = Math.max(0, Math.min(info.item.dur - 0.01, info.local || 0))
    const srcTime = info.clip.trimStart + local * info.clip.speed
    try { v.currentTime = srcTime } catch { /* 元数据未就绪 */ }
  }
  const videoAspect = ref(16 / 9)
  function onLoadedMetadata() {
    const v = videoEl.value
    if (v && v.videoWidth > 0 && v.videoHeight > 0) {
      videoAspect.value = v.videoWidth / v.videoHeight
    }
    applyClipStart()
  }
  function togglePlay() {
    const v = videoEl.value
    if (!v || !previewSrc.value) return
    if (playing.value) { v.pause(); playing.value = false; syncMediaElements() }
    else {
      if (currentTime.value >= totalDuration.value - 0.01) seekToTime(0)
      applyClipStart()
      v.play().catch(() => {})
      playing.value = true
      syncMediaElements()
    }
  }
  function onVideoPlay() { playing.value = true; syncMediaElements() }
  function onVideoPause() { playing.value = false; syncMediaElements() }
  function advanceToNext() {
    const idx = timelineClips.value.findIndex((x) => x.id === activeTimelineClip.value?.item?.id)
    const next = timelineClips.value[idx + 1]
    const v = videoEl.value
    if (next) {
      currentTime.value = next.offset
      selectedClipId.value = next.id
    } else {
      playing.value = false
      if (v) v.pause()
      currentTime.value = totalDuration.value
    }
  }
  function onVideoTime() {
    const v = videoEl.value
    const info = activeTimelineClip.value
    if (!v || !info) return
    const srcTime = v.currentTime
    if (srcTime >= info.clip.trimEnd - 0.04) { advanceToNext(); return }
    const local = Math.max(0, (srcTime - info.clip.trimStart) / Math.max(0.05, info.clip.speed))
    currentTime.value = Math.min(info.item.offset + local, info.item.offset + info.item.dur)
    syncMediaElements()
  }
  function onVideoEnd() { advanceToNext() }
  function seekToTime(t) {
    currentTime.value = Math.max(0, Math.min(totalDuration.value, t))
    applyClipStart()
    nextTick(syncMediaElements)
  }
  /** 相对快进/后退（预览控制条使用） */
  function seekBy(delta) {
    seekToTime(currentTime.value + delta)
  }
  watch(selectedClipId, (id) => {
    const item = timelineClips.value.find((x) => x.id === id)
    if (!item) return
    currentTime.value = item.offset
    nextTick(applyClipStart)
  })
  watch(timelineClips, () => { nextTick(applyClipStart) })
  watch([mediaClips, mediaTracks], () => nextTick(syncMediaElements), { deep: true })
  watch(previewSrc, () => {
    nextTick(() => {
      applyClipStart()
      if (playing.value) videoEl.value?.play().catch(() => {})
    })
  })

  const cursorCanvas = ref(null)
  const canvasW = 1280
  const canvasH = computed(() => Math.round(1280 / (videoAspect.value || 16 / 9)))
  let previewRaf = 0

  function redrawOverlays() {
    const c = previewCanvas.value
    if (c) renderPreview(c.getContext('2d'), c.width, c.height, currentTime.value)
    const cc = cursorCanvas.value
    if (cc) renderCursorOverlay(cc.getContext('2d'), cc.width, cc.height, currentTime.value, clips.value)
  }
  watch(currentTime, () => { nextTick(redrawOverlays) })
  watch([captions, annotations], () => { nextTick(redrawOverlays) }, { deep: true })
  watch([zooms, cursorCfg], () => { nextTick(redrawOverlays) }, { deep: true })
  watch(canvasH, () => { nextTick(redrawOverlays) })
  onMounted(() => {
    nextTick(redrawOverlays)
    document.addEventListener('fullscreenchange', syncFullscreenState)
    window.addEventListener('mousemove', onMouseMove)
    const loop = () => {
      if (playing.value) onVideoTime()
      syncMediaElements()
      redrawOverlays()
      previewRaf = requestAnimationFrame(loop)
    }
    previewRaf = requestAnimationFrame(loop)
  })
  onUnmounted(() => {
    if (previewRaf) cancelAnimationFrame(previewRaf)
    document.removeEventListener('fullscreenchange', syncFullscreenState)
    window.removeEventListener('mousemove', onMouseMove)
    for (const el of mediaEls.values()) el.pause()
    mediaEls.clear()
  })

  // ---------- 全屏预览：画面铺满，控制条只在鼠标靠近底部时出现 ----------
  const previewFullscreen = ref(false)
  const controlsVisible = ref(true)
  // 底部热区高度：鼠标进入这块区域才显示控制条，离开立刻隐藏
  const CONTROLS_HOTZONE = 104

  function onMouseMove(e) {
    if (!previewFullscreen.value) {
      controlsVisible.value = true
      return
    }
    const el = document.querySelector('.center-stage')
    if (!el) return
    const rect = el.getBoundingClientRect()
    controlsVisible.value = e.clientY >= rect.bottom - CONTROLS_HOTZONE
  }

  function syncFullscreenState() {
    previewFullscreen.value = !!document.fullscreenElement
    controlsVisible.value = true
  }

  // 全屏预览：整块预览区铺满屏幕（保持画面比例），普通模式仍按预览缩放
  const canvasStyle = computed(() => {
    const ratio = videoAspect.value || 16 / 9
    if (previewFullscreen.value) {
      // 场景底图要铺满整屏，这里不能锁 16:9，否则边缘会露出黑边
      return { width: '100%', height: '100%', aspectRatio: 'auto' }
    }
    return {
      width: `calc(min(100%, 720px) * ${previewScale.value / 100})`,
      aspectRatio: String(ratio),
    }
  })

  function toggleFullscreen() {
    // 全屏整个预览区（含底部播放控制行），只全屏画布会导致播放/暂停按钮不可用
    const el = document.querySelector('.center-stage')
    if (!el) return
    if (document.fullscreenElement) document.exitFullscreen?.()
    else el.requestFullscreen?.().catch(() => {})
  }

  return {
    previewScale, previewCanvas, videoEl, cursorCanvas, playing, currentTime,
    timelineTotal, timelineClips, activeTimelineClip, previewSrc,
    cameraMediaClips, audioMediaClips, activeCameraClips, setMediaElement,
    playheadPct, timeDisplay, videoAspect, canvasW, canvasH,
    previewFullscreen, controlsVisible, canvasStyle,
    onLoadedMetadata, togglePlay, onVideoPlay, onVideoPause, onVideoEnd, onVideoTime,
    seekToTime, seekBy, toggleFullscreen,
  }
}
