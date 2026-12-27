import { ref } from 'vue'
import { sceneTabs, sideMarginItems, cropSides } from './scenePresets.js'
import { useSceneSources } from './sceneSources.js'
import { useSceneAppearance, useSceneStyles } from './sceneAppearance.js'
import { useSceneColorPicker } from './sceneColorPicker.js'

function cloneSceneValue(value) {
  return JSON.parse(JSON.stringify(value))
}

function serializeSceneState(sources, appearance, sceneAdvanced) {
  return {
    sceneAdvanced: sceneAdvanced.value,
    sceneTab: sources.sceneTab.value,
    selectedScene: sources.selectedScene.value,
    sceneUploads: cloneSceneValue(sources.sceneUploads.value),
    sceneCustomColors: cloneSceneValue(sources.sceneCustomColors.value),
    bgImage: sources.bgImage.value,
    sceneLinkSides: appearance.sceneLinkSides.value,
    scenePadding: appearance.scenePadding.value,
    sideMargins: cloneSceneValue(appearance.sideMargins),
    sceneBlur: appearance.sceneBlur.value,
    sceneShadow: appearance.sceneShadow.value,
    sceneRadius: appearance.sceneRadius.value,
    removeTitleBg: appearance.removeTitleBg.value,
    crop: cloneSceneValue(appearance.crop),
  }
}

function restoreSceneState(sources, appearance, sceneAdvanced, data) {
  const saved = data && typeof data === 'object' ? data : {}
  sceneAdvanced.value = saved.sceneAdvanced !== false
  sources.sceneTab.value = saved.sceneTab || 'image'
  sources.selectedScene.value = saved.selectedScene || 'i5'
  sources.sceneUploads.value = Array.isArray(saved.sceneUploads) ? cloneSceneValue(saved.sceneUploads) : []
  sources.sceneCustomColors.value = Array.isArray(saved.sceneCustomColors) ? cloneSceneValue(saved.sceneCustomColors) : []
  sources.bgImage.value = saved.bgImage || ''
  appearance.sceneLinkSides.value = saved.sceneLinkSides !== false
  appearance.scenePadding.value = Number(saved.scenePadding ?? 4)
  appearance.sceneBlur.value = Number(saved.sceneBlur ?? 2)
  appearance.sceneShadow.value = Number(saved.sceneShadow ?? 11)
  appearance.sceneRadius.value = Number(saved.sceneRadius ?? 8)
  appearance.removeTitleBg.value = !!saved.removeTitleBg
  Object.assign(appearance.sideMargins, { top: 0, bottom: 0, left: 0, right: 0 }, saved.sideMargins || {})
  Object.assign(appearance.crop, { top: 0, bottom: 0, left: 0, right: 0 }, saved.crop || {})
}

export function useEditorScene() {
  const sceneAdvanced = ref(true)
  const sources = useSceneSources()
  const appearance = useSceneAppearance()
  const styles = useSceneStyles(sources.currentSceneItem, appearance)
  const colorPicker = useSceneColorPicker(sources)
  const { currentSceneItem, ...sourceState } = sources

  function openScenePicker(kind) {
    if (kind === 'color') {
      colorPicker.colorPickerOpen.value = !colorPicker.colorPickerOpen.value
      return
    }
    colorPicker.colorPickerOpen.value = false
    if (kind === 'video') sources.sceneVideoInput.value?.click()
    else sources.sceneFileInput.value?.click()
  }

  function serialize() {
    return serializeSceneState(sources, appearance, sceneAdvanced)
  }

  function restore(data) {
    restoreSceneState(sources, appearance, sceneAdvanced, data)
  }

  return {
    sceneTabs, sideMarginItems, cropSides, sceneAdvanced, ...sourceState,
    ...appearance, ...styles, ...colorPicker, openScenePicker, serialize, restore,
  }
}
