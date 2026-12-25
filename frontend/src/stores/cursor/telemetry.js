import { reactive } from 'vue'
import { invoke, isTauri } from '../../api'

export const telemetryMap = reactive({})
const loadingPromises = new Map()

export function hasTelemetryFor(clips) {
  return clips.some((c) => {
    const m = telemetryMap[c.path]
    return m && (m.points?.length || 0) > 0
  })
}

export async function loadTelemetryFor(path) {
  if (!path) return null
  if (path in telemetryMap) return telemetryMap[path]
  if (loadingPromises.has(path)) return loadingPromises.get(path)
  const p = (async () => {
    let meta = null
    if (isTauri) {
      meta = await invoke('get_cursor_meta', { path }).catch(() => null)
    }
    telemetryMap[path] = meta
    loadingPromises.delete(path)
    return meta
  })()
  loadingPromises.set(path, p)
  return p
}

export async function ensureCursorTelemetry(clips) {
  const paths = [...new Set(clips.map((c) => c.path).filter(Boolean))]
  await Promise.all(paths.map((p) => loadTelemetryFor(p)))
}
