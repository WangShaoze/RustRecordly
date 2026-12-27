import { ref, reactive, computed } from 'vue'

export function useSceneAppearance() {
  const sceneLinkSides = ref(true)
  const scenePadding = ref(4)
  const sideMargins = reactive({ top: 0, bottom: 0, left: 0, right: 0 })
  const sceneBlur = ref(2)
  const sceneShadow = ref(11)
  const sceneRadius = ref(8)
  const removeTitleBg = ref(false)
  const cropOpen = ref(true)
  const crop = reactive({ top: 0, bottom: 0, left: 0, right: 0 })

  return {
    sceneLinkSides, scenePadding, sideMargins, sceneBlur, sceneShadow, sceneRadius,
    removeTitleBg, cropOpen, crop,
  }
}

export function useSceneStyles(currentSceneItem, appearance) {
  const sceneBackdropStyle = computed(() => ({
    background: currentSceneItem.value.css,
    filter: `blur(${appearance.sceneBlur.value}px)`,
    clipPath: `inset(${appearance.crop.top}% ${appearance.crop.right}% ${appearance.crop.bottom}% ${appearance.crop.left}%)`,
  }))
  const sceneScreenStyle = computed(() => {
    const scale = 0.5
    const padding = appearance.sceneLinkSides.value
      ? {
          top: `${appearance.scenePadding.value * scale}%`,
          right: `${appearance.scenePadding.value * scale}%`,
          bottom: `${appearance.scenePadding.value * scale}%`,
          left: `${appearance.scenePadding.value * scale}%`,
        }
      : {
          top: `${appearance.sideMargins.top * scale}%`,
          right: `${appearance.sideMargins.right * scale}%`,
          bottom: `${appearance.sideMargins.bottom * scale}%`,
          left: `${appearance.sideMargins.left * scale}%`,
        }
    return {
      ...padding,
      borderRadius: `${appearance.sceneRadius.value}px`,
      boxShadow: `0 ${Math.round(appearance.sceneShadow.value / 4)}px ${Math.round(appearance.sceneShadow.value)}px rgba(0,0,0,${(appearance.sceneShadow.value / 100 * 0.7).toFixed(2)})`,
    }
  })
  const exportBackground = computed(() => {
    const css = String(currentSceneItem.value?.css || '').trim()
    const hex = /^#([0-9a-fA-F]{6})$/.exec(css)
    return hex ? css : '#dbe7ff'
  })

  return { sceneBackdropStyle, sceneScreenStyle, exportBackground }
}
