import { ref, reactive, computed, watch } from 'vue'
import { invoke } from '../../api'
import { hsvToHex, shade } from './color.js'
import {
  sceneTabs, sceneImages, sceneVideos, sceneColors, sideMarginItems, cropSides,
} from './scenePresets.js'

export function useEditorScene() {
  const sceneTab = ref('image')
  const sceneAdvanced = ref(true)
  const sceneFileInput = ref(null)
  const sceneVideoInput = ref(null)
  const colorPickerOpen = ref(false)
  const pickerHue = ref(0), pickerSat = ref(100), pickerVal = ref(100), pickerHex = ref('#FFFFFF')
  const svEl = ref(null)
  const sceneUploads = ref([])
  const sceneCustomColors = ref([])
  const selectedScene = ref('i3')
  const bgImage = ref('')
  const sceneChoiceItems = computed(() => {
    if (sceneTab.value === 'video') return [...sceneUploads.value.filter((u) => u.kind === 'video'), ...sceneVideos]
    if (sceneTab.value === 'color') return [...sceneCustomColors.value, ...sceneColors]
    return [...sceneUploads.value.filter((u) => u.kind === 'image'), ...sceneImages]
  })
  const allSceneItems = [...sceneImages, ...sceneVideos, ...sceneColors]
  const currentSceneItem = computed(() =>
    [...sceneUploads.value, ...sceneCustomColors.value, ...allSceneItems].find((x) => x.id === selectedScene.value) || sceneImages[0])

  const sceneLinkSides = ref(true)
  const scenePadding = ref(0)
  const sideMargins = reactive({ top: 0, bottom: 0, left: 0, right: 0 })
  const sceneBlur = ref(0)
  const sceneShadow = ref(0)
  const sceneRadius = ref(0)
  const removeTitleBg = ref(false)
  const cropOpen = ref(true)
  const crop = reactive({ top: 0, bottom: 0, left: 0, right: 0 })

  const sceneBackdropStyle = computed(() => ({
    background: currentSceneItem.value.css,
    filter: `blur(${sceneBlur.value}px)`,
    clipPath: `inset(${crop.top}% ${crop.right}% ${crop.bottom}% ${crop.left}%)`,
  }))
  const sceneScreenStyle = computed(() => {
    const k = 0.5
    const box = sceneLinkSides.value
      ? {
          top: `${scenePadding.value * k}%`,
          right: `${scenePadding.value * k}%`,
          bottom: `${scenePadding.value * k}%`,
          left: `${scenePadding.value * k}%`,
        }
      : {
          top: `${sideMargins.top * k}%`,
          right: `${sideMargins.right * k}%`,
          bottom: `${sideMargins.bottom * k}%`,
          left: `${sideMargins.left * k}%`,
        }
    return {
      ...box,
      borderRadius: `${sceneRadius.value}px`,
      boxShadow: `0 ${Math.round(sceneShadow.value / 4)}px ${Math.round(sceneShadow.value)}px rgba(0,0,0,${(sceneShadow.value / 100 * 0.7).toFixed(2)})`,
    }
  })
  const exportBackground = computed(() => {
    const css = String(currentSceneItem.value?.css || '').trim()
    const hex = /^#([0-9a-fA-F]{6})$/.exec(css)
    return hex ? css : '#dbe7ff'
  })

  function openScenePicker(kind) {
    if (kind === 'color') { colorPickerOpen.value = !colorPickerOpen.value; return }
    colorPickerOpen.value = false
    if (kind === 'video') sceneVideoInput.value?.click()
    else sceneFileInput.value?.click()
  }
  async function onSceneUpload(e, kind) {
    const file = e.target.files?.[0]
    if (file) {
      if (kind === 'image') {
        const saved = await invoke('save_annotation_image', {
          name: `bg_${Date.now()}_${file.name}`,
          dataUrl: await new Promise((res) => {
            const r = new FileReader()
            r.onload = () => res(r.result)
            r.readAsDataURL(file)
          }),
        }).catch(() => null)
        if (saved) bgImage.value = saved
        const item = { id: 'u' + Date.now(), kind: 'image', name: file.name, css: `url("${URL.createObjectURL(file)}") center/cover no-repeat` }
        sceneUploads.value.unshift(item)
        sceneTab.value = 'image'
        selectedScene.value = item.id
      } else {
        const item = { id: 'v' + Date.now(), kind: 'video', name: file.name, css: 'linear-gradient(135deg,#141e30,#243b55)' }
        sceneUploads.value.unshift(item)
        sceneTab.value = 'video'
        selectedScene.value = item.id
      }
    }
    e.target.value = ''
  }

  let syncingHex = false
  function refreshHex() { if (!syncingHex) pickerHex.value = hsvToHex(pickerHue.value, pickerSat.value, pickerVal.value) }
  function applyHex(e) {
    const raw = typeof e === 'string' ? e : (e?.target?.value ?? pickerHex.value)
    const m = /^#?([0-9a-fA-F]{6})$/.exec(raw.trim())
    if (!m) return
    const n = parseInt(m[1], 16)
    const r = (n >> 16) / 255, g = ((n >> 8) & 255) / 255, b = (n & 255) / 255
    const max = Math.max(r, g, b), min = Math.min(r, g, b), d = max - min
    let h = 0
    if (d) {
      if (max === r) h = ((g - b) / d) % 6
      else if (max === g) h = (b - r) / d + 2
      else h = (r - g) / d + 4
    }
    syncingHex = true
    pickerHue.value = Math.round((h * 60 + 360) % 360)
    pickerSat.value = max ? Math.round(d / max * 100) : 0
    pickerVal.value = Math.round(max * 100)
    pickerHex.value = '#' + m[1].toUpperCase()
    setTimeout(() => { syncingHex = false }, 0)
  }
  watch(pickerHue, refreshHex)
  function updateSv(e) {
    const el = svEl.value
    if (!el) return
    const rect = el.getBoundingClientRect()
    pickerSat.value = Math.max(0, Math.min(100, Math.round((e.clientX - rect.left) / rect.width * 100)))
    pickerVal.value = Math.max(0, Math.min(100, Math.round(100 - (e.clientY - rect.top) / rect.height * 100)))
    refreshHex()
  }
  let svDragging = false
  function onSvDown(e) {
    svDragging = true
    updateSv(e)
    window.addEventListener('pointermove', onSvMove)
    window.addEventListener('pointerup', onSvUp)
  }
  function onSvMove(e) { if (svDragging) updateSv(e) }
  function onSvUp() {
    svDragging = false
    window.removeEventListener('pointermove', onSvMove)
    window.removeEventListener('pointerup', onSvUp)
  }
  function addPickerColor(asGradient = false) {
    const hex = pickerHex.value.toUpperCase()
    const css = asGradient ? `linear-gradient(135deg, ${hex}, ${shade(hex, -45)})` : hex
    const item = { id: 'c' + Date.now(), name: asGradient ? '自定义渐变' : '自定义颜色', css }
    sceneCustomColors.value.unshift(item)
    sceneTab.value = 'color'
    selectedScene.value = item.id
    colorPickerOpen.value = false
  }

  return {
    sceneTabs, sideMarginItems, cropSides, sceneTab, sceneAdvanced, sceneFileInput,
    sceneVideoInput, colorPickerOpen, pickerHue, pickerSat, pickerVal, pickerHex, svEl,
    sceneUploads, sceneCustomColors, selectedScene, bgImage, sceneChoiceItems,
    sceneLinkSides, scenePadding, sideMargins, sceneBlur, sceneShadow, sceneRadius,
    removeTitleBg, cropOpen, crop, sceneBackdropStyle, sceneScreenStyle, exportBackground,
    openScenePicker, onSceneUpload, applyHex, onSvDown, addPickerColor,
  }
}
