import { onBeforeUnmount, onMounted } from 'vue'
import { buildProjectContent, currentProject } from '../../stores/project.js'

const TOGGLES_KEY = 'recordly:toggles'
const CHECK_INTERVAL_MS = 5000

/** 设置页的「自动保存」开关直接读写 localStorage，这里每次检查都读最新值 */
function autosaveEnabled() {
  try {
    const toggles = JSON.parse(localStorage.getItem(TOGGLES_KEY) || '{}')
    return toggles.autosave !== false
  } catch {
    return true
  }
}

/**
 * 编辑器自动保存：内容指纹变化后按固定间隔落盘。
 * 用工程快照判断是否变化，避免只依赖 timelineDirty 漏掉场景/字幕等配置。
 */
export function useEditorAutosave(saveProject, serializeScene) {
  let timer = 0
  let lastSaved = ''
  let saving = false

  function snapshot() {
    try {
      return JSON.stringify(buildProjectContent(serializeScene()))
    } catch {
      return ''
    }
  }

  async function tick() {
    if (saving || !currentProject.value || !autosaveEnabled()) return
    const current = snapshot()
    if (!current || current === lastSaved) return
    saving = true
    try {
      if (await saveProject()) lastSaved = current
    } finally {
      saving = false
    }
  }

  onMounted(() => {
    lastSaved = snapshot()
    timer = window.setInterval(tick, CHECK_INTERVAL_MS)
  })
  onBeforeUnmount(() => window.clearInterval(timer))
}
