import { ref, computed, watch } from 'vue'
import { invoke } from '../../api'
import {
  clips, selectedClipId, selectedClip, mediaClips, selectedMediaClipId,
  selectedTrackId, mediaClipStart,
} from '../../stores/editor.js'
import {
  captions, annotations, zooms, selectedOverlayId, addZoom, findOverlay, removeOverlay,
} from '../../stores/overlays.js'
import { telemetryMap, samplePos, sourceTimeAt, zoomStateAt } from '../../stores/cursor.js'

export function useEditorInspector({ leftTab, timelineClips, currentTime, totalDuration, seekToTime }) {
  const selectedOverlay = computed(() => findOverlay(selectedOverlayId.value))
  const selectedOverlayKind = computed(() => {
    if (!selectedOverlay.value) return ''
    if (captions.value.includes(selectedOverlay.value)) return 'caption'
    if (annotations.value.includes(selectedOverlay.value)) return 'annotation'
    if (zooms.value.includes(selectedOverlay.value)) return 'zoom'
    return ''
  })
  const selectedCaption = computed(() => selectedOverlayKind.value === 'caption' ? selectedOverlay.value : null)
  const selectedZoom = computed(() => selectedOverlayKind.value === 'zoom' ? selectedOverlay.value : null)

  function selectOverlay(id) {
    selectedOverlayId.value = id
    selectedClipId.value = null
    selectedMediaClipId.value = null
    const o = findOverlay(id)
    if (o) {
      if (zooms.value.includes(o)) {
        seekToTime(o.start + Math.min(0.7, Math.max(0.1, (o.end - o.start) * 0.35)))
      } else {
        seekToTime(o.start)
      }
    }
  }
  function selectClip(id) {
    selectedClipId.value = id
    selectedMediaClipId.value = null
    selectedOverlayId.value = null
    selectedTrackId.value = 'screen'
    const item = timelineClips.value.find((x) => x.id === id)
    if (item) currentTime.value = item.offset
  }
  function selectMediaClip(id) {
    const clip = mediaClips.value.find((c) => c.id === id)
    if (!clip) return
    selectedMediaClipId.value = id
    selectedClipId.value = null
    selectedOverlayId.value = null
    selectedTrackId.value = clip.trackId
    seekToTime(mediaClipStart(clip))
  }

  function updateOverlayTime(ov, field, value) {
    const v = Number(value)
    if (!Number.isFinite(v)) return
    ov[field] = Math.max(0, v)
    if (ov.end <= ov.start) ov.end = ov.start + 0.5
  }

  function capStyle(key, fallback) {
    return computed({
      get: () => selectedCaption.value?.style?.[key] ?? fallback,
      set: (v) => {
        if (!selectedCaption.value) return
        if (!selectedCaption.value.style) selectedCaption.value.style = {}
        selectedCaption.value.style[key] = v
      },
    })
  }
  const captionFont = capStyle('font', '微软雅黑')
  const captionAlign = capStyle('align', '居中')
  const captionLines = capStyle('lines', 1)
  const captionPosX = capStyle('posX', 50)
  const captionPosY = capStyle('posY', 88)
  const captionSize = capStyle('fontSize', 40)
  const captionColor = capStyle('color', '#FFFFFF')
  const captionAnimation = capStyle('animation', 'fade')
  const captionAnimationZh = computed({
    get: () => ({ none: '关闭', fade: '淡入淡出', rise: '上升', pop: '弹出' }[captionAnimation.value] || '关闭'),
    set: (v) => { captionAnimation.value = ({ '关闭': 'none', '淡入淡出': 'fade', '上升': 'rise', '弹出': 'pop' }[v] || 'none') },
  })
  const captionAnimationClass = computed(() => ({
    none: '', fade: 'anim-fade', rise: 'anim-rise', pop: 'anim-pop',
  }[captionAnimation.value] || ''))

  const selectedClipInfo = computed(() => {
    const item = timelineClips.value.find((x) => x.id === selectedClipId.value)
    const clip = selectedClip.value
    if (!item || !clip) return null
    return { clip, track: { name: '录屏' }, item, label: clip.name }
  })
  const inspectorVisible = ref(true)
  const showInspector = computed(() => {
    if (!inspectorVisible.value) return false
    return selectedOverlayKind.value === 'caption' || selectedOverlayKind.value === 'zoom' || !!selectedClipInfo.value
  })
  watch(leftTab, (v) => { inspectorVisible.value = v === 'caption' || v === 'scene' })

  async function onAnnotationImage(event, ann) {
    const file = event.target.files?.[0]
    if (!file) return
    const path = await invoke('save_annotation_image', {
      name: `${Date.now()}_${file.name}`,
      dataUrl: await new Promise((res) => {
        const r = new FileReader()
        r.onload = () => res(r.result)
        r.readAsDataURL(file)
      }),
    }).catch(() => null)
    if (path) ann.imagePath = path
    event.target.value = ''
  }

  const zoomAdvanced = ref(false)
  const zoomMagnitudes = [
    { label: '1.25×', value: 1.25 }, { label: '1.5×', value: 1.5 },
    { label: '1.8×', value: 1.8 }, { label: '2.2×', value: 2.2 },
    { label: '3.5×', value: 3.5 }, { label: '5×', value: 5 },
  ]
  function fmtZoom(v) { return `${Number(v).toFixed(2).replace(/\.?0+$/, '')}x` }
  function addZoomSegment() {
    const start = Math.min(Math.max(0, currentTime.value), Math.max(0, totalDuration.value - 0.1))
    let focusX = 0.5, focusY = 0.5
    const info = sourceTimeAt(clips.value, start)
    const meta = info && telemetryMap[info.clip.path]
    if (meta?.points?.length) {
      const p = samplePos(meta.points, info.srcT, 0.1)
      if (p) { focusX = p.x; focusY = p.y }
    }
    const z = addZoom({
      start, end: Math.min(totalDuration.value || start + 2, start + 2),
      focusX, focusY, amount: 1.8,
    })
    z.mode = '手动'
    selectOverlay(z.id)
    inspectorVisible.value = true
  }
  function applyZoomPreset(name) {
    if (!selectedZoom.value) return
    selectedZoom.value.amount = name === '专注' ? 1.25 : 2.2
    selectedZoom.value.preset = name
  }
  function resetZoomAnim() {
    if (!selectedZoom.value) return
    selectedZoom.value.amount = 1.25
    selectedZoom.value.preset = ''
  }
  function deleteZoomClip() { if (selectedZoom.value) removeOverlay(selectedZoom.value.id) }
  function deleteAllZoom() { for (const z of [...zooms.value]) removeOverlay(z.id) }

  const zoomPreviewStyle = computed(() => {
    const zs = zoomStateAt(zooms.value, currentTime.value, 30)
    return {
      transformOrigin: '0 0',
      transform: `translate(${(zs.tx * 100).toFixed(4)}%, ${(zs.ty * 100).toFixed(4)}%) scale(${zs.s.toFixed(5)})`,
    }
  })

  return {
    selectedOverlay, selectedOverlayKind, selectedCaption, selectedZoom, selectedClipInfo,
    inspectorVisible, showInspector, zoomAdvanced, zoomMagnitudes,
    captionFont, captionAlign, captionLines, captionPosX, captionPosY, captionSize,
    captionColor, captionAnimationZh, captionAnimationClass, zoomPreviewStyle,
    selectOverlay, selectClip, selectMediaClip, updateOverlayTime, onAnnotationImage, fmtZoom,
    addZoomSegment, applyZoomPreset, resetZoomAnim, deleteZoomClip, deleteAllZoom,
  }
}
