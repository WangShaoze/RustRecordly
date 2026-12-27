import { ref, computed, watch } from 'vue'
import { invoke } from '../../api'
import { selectedClipId, selectedClip, selectedMediaClip } from '../../stores/editor.js'
import { useInspectorSelection } from './inspectorSelection.js'
import { useCaptionInspector } from './captionInspector.js'
import { useZoomInspector } from './zoomInspector.js'

export function useEditorInspector(options) {
  const { leftTab, timelineClips } = options
  const inspectorVisible = ref(true)
  const selection = useInspectorSelection(options)
  const caption = useCaptionInspector(selection.selectedCaption)
  const zoom = useZoomInspector({
    ...options,
    selectedZoom: selection.selectedZoom,
    selectOverlay: selection.selectOverlay,
    inspectorVisible,
  })
  const selectedClipInfo = computed(() => {
    const item = timelineClips.value.find((clip) => clip.id === selectedClipId.value)
    const clip = selectedClip.value
    if (!item || !clip) return null
    return { clip, track: { name: '录屏' }, item, label: clip.name }
  })
  const showInspector = computed(() => {
    if (!inspectorVisible.value) return false
    return selection.selectedOverlayKind.value === 'caption'
      || selection.selectedOverlayKind.value === 'zoom'
      || selection.selectedOverlayKind.value === 'annotation'
      || !!selectedClipInfo.value
      || !!selectedMediaClip.value
  })
  // 切到字幕/场景面板时自动展开属性栏，其它页签不强制隐藏
  watch(leftTab, (value) => {
    if (value === 'caption' || value === 'scene') inspectorVisible.value = true
  })

  async function onAnnotationImage(event, annotation) {
    const file = event.target.files?.[0]
    if (!file) return
    const path = await invoke('save_annotation_image', {
      name: `${Date.now()}_${file.name}`,
      dataUrl: await new Promise((resolve) => {
        const reader = new FileReader()
        reader.onload = () => resolve(reader.result)
        reader.readAsDataURL(file)
      }),
    }).catch(() => null)
    if (path) annotation.imagePath = path
    event.target.value = ''
  }

  return {
    selectedClipInfo, inspectorVisible, showInspector, ...selection, ...caption,
    ...zoom, onAnnotationImage,
  }
}
