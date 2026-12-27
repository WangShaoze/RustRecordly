import { ref, watch } from 'vue'
import { hsvToHex, shade } from './color.js'

function hexToHsv(raw) {
  const match = /^#?([0-9a-fA-F]{6})$/.exec(raw.trim())
  if (!match) return null
  const value = parseInt(match[1], 16)
  const red = (value >> 16) / 255
  const green = ((value >> 8) & 255) / 255
  const blue = (value & 255) / 255
  const max = Math.max(red, green, blue)
  const min = Math.min(red, green, blue)
  const delta = max - min
  let hue = 0
  if (delta) {
    if (max === red) hue = ((green - blue) / delta) % 6
    else if (max === green) hue = (blue - red) / delta + 2
    else hue = (red - green) / delta + 4
  }
  return {
    hue: Math.round((hue * 60 + 360) % 360),
    saturation: max ? Math.round(delta / max * 100) : 0,
    value: Math.round(max * 100),
    hex: '#' + match[1].toUpperCase(),
  }
}

function createSaturationValuePicker(pickerSat, pickerVal, refreshHex) {
  const svEl = ref(null)
  let dragging = false

  function updateSv(event) {
    const element = svEl.value
    if (!element) return
    const rect = element.getBoundingClientRect()
    pickerSat.value = Math.max(0, Math.min(100, Math.round((event.clientX - rect.left) / rect.width * 100)))
    pickerVal.value = Math.max(0, Math.min(100, Math.round(100 - (event.clientY - rect.top) / rect.height * 100)))
    refreshHex()
  }
  function onSvMove(event) { if (dragging) updateSv(event) }
  function onSvUp() {
    dragging = false
    window.removeEventListener('pointermove', onSvMove)
    window.removeEventListener('pointerup', onSvUp)
  }
  function onSvDown(event) {
    dragging = true
    updateSv(event)
    window.addEventListener('pointermove', onSvMove)
    window.addEventListener('pointerup', onSvUp)
  }

  return { svEl, onSvDown }
}

export function useSceneColorPicker(sources) {
  const colorPickerOpen = ref(false)
  const pickerHue = ref(0)
  const pickerSat = ref(100)
  const pickerVal = ref(100)
  const pickerHex = ref('#FFFFFF')
  let syncingHex = false

  function refreshHex() {
    if (!syncingHex) pickerHex.value = hsvToHex(pickerHue.value, pickerSat.value, pickerVal.value)
  }
  function applyHex(event) {
    const raw = typeof event === 'string' ? event : (event?.target?.value ?? pickerHex.value)
    const color = hexToHsv(raw)
    if (!color) return
    syncingHex = true
    pickerHue.value = color.hue
    pickerSat.value = color.saturation
    pickerVal.value = color.value
    pickerHex.value = color.hex
    setTimeout(() => { syncingHex = false }, 0)
  }
  watch(pickerHue, refreshHex)
  const { svEl, onSvDown } = createSaturationValuePicker(pickerSat, pickerVal, refreshHex)

  function addPickerColor(asGradient = false) {
    const hex = pickerHex.value.toUpperCase()
    const css = asGradient ? `linear-gradient(135deg, ${hex}, ${shade(hex, -45)})` : hex
    const item = { id: 'c' + Date.now(), name: asGradient ? '自定义渐变' : '自定义颜色', css }
    sources.sceneCustomColors.value.unshift(item)
    sources.sceneTab.value = 'color'
    sources.selectedScene.value = item.id
    colorPickerOpen.value = false
  }

  return {
    colorPickerOpen, pickerHue, pickerSat, pickerVal, pickerHex, svEl,
    applyHex, onSvDown, addPickerColor,
  }
}
