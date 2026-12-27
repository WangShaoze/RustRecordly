import { ref, nextTick, onMounted, onUnmounted } from 'vue'
import { usePlaybackTimeline } from './playbackTimeline.js'
import { useMediaPlayback } from './mediaPlayback.js'
import { useVideoTransport, useVideoProgress, watchVideoPlayback } from './videoPlayback.js'
import { usePreviewRendering } from './previewRendering.js'
import { useFullscreenPreview } from './fullscreenPreview.js'

export function useEditorPlayback() {
  const previewScale = ref(100)
  const playing = ref(false)
  const timeline = usePlaybackTimeline()
  const media = useMediaPlayback(timeline.currentTime, playing)
  const transport = useVideoTransport(timeline, media, playing)
  const progress = useVideoProgress(timeline, media, playing, transport.videoEl)
  const { syncMediaElements, stopMediaElements, ...mediaState } = media
  const { applyClipStart, ...transportState } = transport
  watchVideoPlayback(timeline, media, transport, playing)

  const rendering = usePreviewRendering(timeline.currentTime, transport.videoAspect)
  const { redrawOverlays, ...renderingState } = rendering
  const fullscreen = useFullscreenPreview(previewScale, transport.videoAspect)
  const { onMouseMove, syncFullscreenState, ...fullscreenState } = fullscreen
  let previewRaf = 0

  onMounted(() => {
    nextTick(redrawOverlays)
    document.addEventListener('fullscreenchange', syncFullscreenState)
    window.addEventListener('mousemove', onMouseMove)
    const loop = () => {
      if (playing.value) progress.onVideoTime()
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
    stopMediaElements()
  })

  return {
    previewScale, playing, ...timeline, ...mediaState, ...transportState,
    ...progress, ...renderingState, ...fullscreenState,
  }
}
