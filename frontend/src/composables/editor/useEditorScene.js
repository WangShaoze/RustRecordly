import { ref } from 'vue'
import { sceneTabs, sideMarginItems, cropSides } from './scenePresets.js'
import { useSceneSources } from './sceneSources.js'
import { useSceneAppearance, useSceneStyles } from './sceneAppearance.js'
import { useSceneColorPicker } from './sceneColorPicker.js'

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

  return {
    sceneTabs, sideMarginItems, cropSides, sceneAdvanced, ...sourceState,
    ...appearance, ...styles, ...colorPicker, openScenePicker,
  }
}
