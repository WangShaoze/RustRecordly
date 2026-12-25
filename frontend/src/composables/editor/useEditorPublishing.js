import { ref, computed } from 'vue'
import { currentProject, saveCurrentTimeline } from '../../stores/project.js'
import {
  clips, startExport as backendStartExport, exportState, exportProgress, exportedPath,
} from '../../stores/editor.js'

export function useEditorPublishing(scene) {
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
  const shareLink = ref('')
  const copied = ref(false)
  const resolutions = [
    { id: 'HD', label: 'HD', size: '1280 × 720', advanced: false },
    { id: 'FHD', label: 'FHD', size: '1920 × 1080', advanced: false },
    { id: 'QHD', label: 'QHD', size: '2560 × 1440', advanced: true },
    { id: '4K', label: '4K', size: '3840 × 2160', advanced: true },
  ]
  const visibleResolutions = computed(() => resolutions.filter((r) => advanced.value || !r.advanced))
  function togglePublish() { showPublish.value = !showPublish.value; pubError.value = '' }
  function closePublish() { showPublish.value = false }
  function toggleAdvanced() {
    advanced.value = !advanced.value
    if (!advanced.value && resolutions.find((r) => r.id === resolution.value)?.advanced) resolution.value = 'FHD'
  }
  const publishSummary = computed(() => {
    const r = resolutions.find((x) => x.id === resolution.value)
    const enc = { fast: '快速', balanced: '均衡', quality: '画质' }[encoder.value]
    const size = advRes.value === 'custom' ? `${customW.value} × ${customH.value}` : r.size
    return `${fmt.value} · ${size} · ${fps.value}fps · ${enc}`
  })
  const outputName = computed(() => {
    const proj = (currentProject.value?.name || 'Untitled Project').replace(/[\\/:*?"<>|]/g, '_')
    const ext = fmt.value === 'GIF' ? 'gif' : 'mp4'
    return `${proj}_${resolution.value}_${fps.value}fps.${ext}`
  })

  async function startExport() {
    if (exportState.value === 'running') return
    pubError.value = ''
    if (!clips.value.length) { pubError.value = '时间轴为空，请先从素材库添加素材'; return }
    const res = await backendStartExport({
      fmt: fmt.value,
      resolutionId: advRes.value === 'custom' ? '' : resolution.value,
      fps: fps.value,
      advRes: advRes.value,
      customW: customW.value,
      customH: customH.value,
      background: scene.exportBackground.value,
      backgroundImage: scene.bgImage.value || null,
      padding: Math.round(scene.scenePadding.value * 6),
      blur: scene.sceneBlur.value,
      shadow: scene.sceneShadow.value > 0,
      cornerRadius: Math.round(scene.sceneRadius.value * 2),
    })
    if (res.ok) saveCurrentTimeline()
    if (!res.ok && !res.cancelled) pubError.value = res.error || '导出失败'
  }
  function createShareLink() {
    shareLink.value = 'https://record.ly/s/' + Math.random().toString(36).slice(2, 8)
    copied.value = false
  }
  async function copyShareLink() {
    const text = shareLink.value
    let ok = false
    try {
      if (navigator.clipboard && window.isSecureContext) { await navigator.clipboard.writeText(text); ok = true }
    } catch { /* 非安全上下文走兜底 */ }
    if (!ok) ok = fallbackCopy(text)
    if (ok) { copied.value = true; setTimeout(() => { copied.value = false }, 2000) }
  }
  function fallbackCopy(text) {
    const ta = document.createElement('textarea')
    ta.value = text
    ta.setAttribute('readonly', '')
    ta.style.position = 'fixed'
    ta.style.top = '-1000px'
    ta.style.opacity = '0'
    document.body.appendChild(ta)
    ta.select()
    ta.setSelectionRange(0, text.length)
    let ok = false
    try { ok = document.execCommand('copy') } catch { ok = false }
    document.body.removeChild(ta)
    return ok
  }

  return {
    showPublish, fmt, advanced, resolution, fps, advRes, customW, customH, encoder,
    pubError, shareLink, copied, visibleResolutions, publishSummary, outputName,
    exportState, exportProgress, exportedPath, togglePublish, closePublish, toggleAdvanced,
    startExport, createShareLink, copyShareLink,
  }
}
