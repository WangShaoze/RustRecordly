import { computed } from 'vue'

const animationLabels = { none: '关闭', fade: '淡入淡出', rise: '上升', pop: '弹出' }
const animationValues = { '关闭': 'none', '淡入淡出': 'fade', '上升': 'rise', '弹出': 'pop' }

export function useCaptionInspector(selectedCaption) {
  function capStyle(key, fallback) {
    return computed({
      get: () => selectedCaption.value?.style?.[key] ?? fallback,
      set: (value) => {
        if (!selectedCaption.value) return
        if (!selectedCaption.value.style) selectedCaption.value.style = {}
        selectedCaption.value.style[key] = value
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
    get: () => animationLabels[captionAnimation.value] || '关闭',
    set: (value) => { captionAnimation.value = animationValues[value] || 'none' },
  })
  const captionAnimationClass = computed(() => ({
    none: '', fade: 'anim-fade', rise: 'anim-rise', pop: 'anim-pop',
  }[captionAnimation.value] || ''))

  return {
    captionFont, captionAlign, captionLines, captionPosX, captionPosY, captionSize,
    captionColor, captionAnimationZh, captionAnimationClass,
  }
}
