import { reactive, watch } from 'vue'

const STORAGE_KEY = 'rl_cursor_cfg_v1'

const DEFAULT_CFG = {
  showCursor: true,
  defaultOnly: false,
  preset: 0,
  size: 35,
  sway: 20,
  clickPlay: true,
  clickEffect: 3,
  effectColor: '#3363b6',
  effectSize: 30,
  effectOpacity: 90,
  effectDuration: 35,
  clickZoom: true,
  clickZoomStrength: 30,
  bounceSpeed: 35,
  idleHide: false,
  autoZoomEnabled: true,
  autoZoomAmount: 1.8,
}

function loadCfg() {
  try {
    const saved = JSON.parse(localStorage.getItem(STORAGE_KEY) || '{}')
    return { ...DEFAULT_CFG, ...saved }
  } catch {
    return { ...DEFAULT_CFG }
  }
}

export const cursorCfg = reactive(loadCfg())

watch(
  cursorCfg,
  (v) => {
    try { localStorage.setItem(STORAGE_KEY, JSON.stringify({ ...v })) } catch { /* quota */ }
  },
  { deep: true },
)

export const cursorPresets = [
  { icon: 'cursorArrow', name: '经典箭头' },
  { icon: 'cursorShadow', name: '深色阴影' },
  { icon: 'cursorOutline', name: '空心描边' },
  { icon: 'cursorDot', name: '圆点光标' },
  { icon: 'cursorLight', name: '纯白柔光' },
  { icon: 'cursorBold', name: '加粗高亮' },
  { icon: 'cursorHand', name: '手掌手势' },
  { icon: 'cursorPointer', name: '点击手型' },
]

export const clickEffects = [
  { icon: 'clickNone', name: '无' },
  { icon: 'clickDot', name: '圆点' },
  { icon: 'clickRing', name: '圆环' },
  { icon: 'clickRipple', name: '涟漪' },
  { icon: 'clickSpot', name: '聚光灯' },
  { icon: 'clickBurst', name: '放射线' },
  { icon: 'clickDouble', name: '双环' },
]

export const effectColors = [
  '#3363b6', '#ffffff', '#d64550', '#e39b2c', '#3fae6b', '#8a5ac2',
  '#8e9aa9', '#e0489a', '#24a89b', '#e07a2c',
]
