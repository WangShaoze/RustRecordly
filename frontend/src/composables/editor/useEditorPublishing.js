import { ref, computed } from 'vue'
import { invoke } from '../../api'
import { currentProject, saveCurrentTimeline } from '../../stores/project.js'
import {
  clips, startExport as backendStartExport, cancelExport as backendCancelExport,
  exportState, exportProgress, exportedPath,
} from '../../stores/editor.js'

function usePublishSettings() {
  const showPublish = ref(false)
  const fmt = ref('MP4')
  const advanced = ref(true)
  const resolution = ref('FHD')
  const fps = ref(30)
  const advRes = ref('original')
  const customW = ref(1920)
  const customH = ref(1080)
  const encoder = ref('balanced')
  const pubError = ref('')
  const resolutions = [
    { id: 'HD', label: 'HD', size: '1280 × 720', advanced: false },
    { id: 'FHD', label: 'FHD', size: '1920 × 1080', advanced: false },
    { id: 'QHD', label: 'QHD', size: '2560 × 1440', advanced: true },
    { id: '4K', label: '4K', size: '3840 × 2160', advanced: true },
  ]
  const visibleResolutions = computed(() => resolutions.filter((item) => advanced.value || !item.advanced))

  function togglePublish() { showPublish.value = !showPublish.value; pubError.value = '' }
  function closePublish() { showPublish.value = false }
  function toggleAdvanced() {
    advanced.value = !advanced.value
    if (!advanced.value && resolutions.find((item) => item.id === resolution.value)?.advanced) resolution.value = 'FHD'
  }
  const publishSummary = computed(() => {
    const item = resolutions.find((option) => option.id === resolution.value)
    const encoderLabel = { fast: '快速', balanced: '均衡', quality: '画质' }[encoder.value]
    const size = advRes.value === 'custom' ? `${customW.value} × ${customH.value}` : item.size
    return `${fmt.value} · ${size} · ${fps.value}fps · ${encoderLabel}`
  })
  const outputName = computed(() => {
    const project = (currentProject.value?.name || 'Untitled Project').replace(/[\\/:*?"<>|]/g, '_')
    const extension = fmt.value === 'GIF' ? 'gif' : 'mp4'
    return `${project}_${resolution.value}_${fps.value}fps.${extension}`
  })

  return {
    showPublish, fmt, advanced, resolution, fps, advRes, customW, customH, encoder,
    pubError, visibleResolutions, publishSummary, outputName,
    togglePublish, closePublish, toggleAdvanced,
  }
}

export function useEditorPublishing(scene) {
  const settings = usePublishSettings()

  /** 导出完成后在资源管理器中定位文件；本产品不提供云分享 */
  async function revealExport() {
    if (!exportedPath.value) return
    await invoke('reveal_path', { path: exportedPath.value }).catch(() => {})
  }

  async function startExport() {
    if (exportState.value === 'running') return
    settings.pubError.value = ''
    if (!clips.value.length) { settings.pubError.value = '时间轴为空，请先从素材库添加素材'; return }
    const result = await backendStartExport({
      fmt: settings.fmt.value,
      resolutionId: settings.advRes.value === 'custom' ? '' : settings.resolution.value,
      fps: settings.fps.value,
      encoder: settings.fmt.value === 'GIF' ? 'balanced' : settings.encoder.value,
      advRes: settings.advRes.value,
      customW: settings.customW.value,
      customH: settings.customH.value,
      background: scene.exportBackground.value,
      backgroundImage: scene.bgImage.value || null,
      padding: Math.round(scene.scenePadding.value * 6),
      blur: scene.sceneBlur.value,
      shadow: scene.sceneShadow.value > 0,
      cornerRadius: Math.round(scene.sceneRadius.value * 2),
    })
    if (result.ok) saveCurrentTimeline(scene.serialize())
    if (!result.ok && !result.cancelled) settings.pubError.value = result.error || '导出失败'
  }

  async function cancelExport() {
    await backendCancelExport()
  }

  return {
    ...settings, exportState, exportProgress, exportedPath,
    startExport, cancelExport, revealExport,
  }
}
