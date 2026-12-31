import { ref, computed } from 'vue'
import { invoke, assetUrl } from '../api'
import { deleteAsset } from './assets'
import {
  clips, totalDuration, resetClips, restoreTimeline, serializeTimeline, serializeMediaTimeline,
  timelineDirty, cameraShadowStrength, cameraSoftBlur,
} from './editor'
import { serializeOverlays, restoreOverlays } from './overlays'
import { cursorCfg } from './cursor'

/**
 * 项目状态存储（真实数据版本）
 *
 * 「项目」= 一个 .recordly 工程，而不是单个 MP4：
 * - 每次录制生成 <视频目录>/recording-时间戳/ 文件夹：
 *   project.recordly（工程）+ screen.mp4 + camera.mp4 + mic.m4a + system.m4a + 光标轨迹
 * - 工程内所有素材用**相对路径**引用，整个文件夹可以搬移/备份
 * - 空项目（新建）暂时只存 localStorage
 */

export const currentProject = ref(null)

/** 磁盘上的录制项目（后端 list_projects 扫描结果） */
export const projects = ref([])

// ---------------- 自定义（空）项目：持久化 ----------------

function loadCustomProjects() {
  try {
    const arr = JSON.parse(localStorage.getItem('rl_projects') || '[]')
    if (Array.isArray(arr)) return arr
  } catch { /* fallthrough */ }
  return []
}

function persistCustomProjects() {
  localStorage.setItem('rl_projects', JSON.stringify(customProjects.value))
}

export const customProjects = ref(loadCustomProjects())

// ---------------- 最近项目列表 ----------------

const HUES = ['#3363b6', '#7b5ec4', '#2f9e6f', '#d98324', '#c2603f', '#4f7bc4', '#8a6fc4', '#3f9e8a']

function projectMetaLabel(p) {
  const parts = ['录制项目']
  if (p.has_camera) parts.push('摄像头')
  if (Array.isArray(p.audio) && p.audio.length) {
    parts.push(p.audio.includes('mic') ? '麦克风' : '', p.audio.includes('system') ? '系统声音' : '')
  }
  return parts.filter(Boolean).join(' · ')
}

export const recentProjects = computed(() => {
  const customs = customProjects.value.map((p, i) => ({
    id: p.id,
    name: p.name,
    meta: '空项目 · 待添加素材',
    updated: p.created ? new Date(p.created).toISOString().slice(0, 10) : '刚刚',
    hue: HUES[i % HUES.length],
    tag: 'PRJ',
    ratio: '16:9',
    assetId: null,
  }))
  const recs = projects.value.map((p, i) => ({
    id: 'proj:' + p.dir,
    name: p.name,
    meta: projectMetaLabel(p),
    updated: String(p.created || '').slice(0, 10) || '刚刚',
    hue: HUES[(i + 2) % HUES.length],
    tag: '工程',
    ratio: '16:9',
    assetId: null,
    dir: p.dir,
    thumb: p.thumb ? assetUrl(p.thumb) : '',
  }))
  return [...customs, ...recs]
})

/** 刷新磁盘项目列表（录制结束、返回首页时调用） */
export async function refreshProjects() {
  const list = await invoke('list_projects').catch(() => [])
  projects.value = Array.isArray(list) ? list : []
  return projects.value
}

// ---------------- 工程路径工具 ----------------

function norm(p) {
  return String(p || '').replace(/\\/g, '/')
}

/** 工程内相对路径 → 磁盘绝对路径 */
export function resolveProjectPath(dir, p) {
  if (!p) return ''
  const value = norm(p)
  if (/^[a-zA-Z]:\//.test(value) || value.startsWith('//')) return value.replace(/\//g, '\\')
  return `${norm(dir).replace(/\/$/, '')}/${value}`
}

/** 磁盘绝对路径 → 工程内相对路径（不在项目目录内则原样保留） */
export function toProjectPath(dir, p) {
  if (!p) return ''
  const value = norm(p)
  if (!dir) return value
  const base = norm(dir).replace(/\/$/, '')
  if (value.toLowerCase().startsWith(base.toLowerCase() + '/')) {
    return value.slice(base.length + 1)
  }
  return value
}

function newId(prefix) {
  return `${prefix}_${Date.now()}_${Math.floor(Math.random() * 1e6)}`
}

/** 新录制项目 → 默认媒体轨（摄像头 + 麦克风 + 系统声音各一条） */
function mediaTimelineFromProject(data, dir, duration) {
  const tracks = [
    { id: 'camera-1', kind: 'camera', name: '摄像头', visible: true, muted: false, locked: false },
    { id: 'audio-1', kind: 'audio', name: '麦克风', visible: true, muted: false, locked: false },
    { id: 'audio-2', kind: 'audio', name: '系统声音', visible: true, muted: false, locked: false },
  ]
  const items = []
  const media = data.media || {}
  if (media.camera?.path) {
    const path = resolveProjectPath(dir, media.camera.path)
    items.push({
      id: newId('camera'), kind: 'camera', trackId: 'camera-1', assetId: path, path,
      name: '摄像头', videoUrl: assetUrl(path), duration,
      trimStart: 0, trimEnd: duration, speed: 1, timelineStart: 0,
      position: media.camera.position || 'bottomRight',
      shape: media.camera.shape || 'round',
      scale: Number(media.camera.scale) || 1,
      x: Number.isFinite(media.camera.x) ? media.camera.x : null,
      y: Number.isFinite(media.camera.y) ? media.camera.y : null,
      boxWidth: Number(media.camera.boxWidth) > 0 ? Number(media.camera.boxWidth) : null,
      boxHeight: Number(media.camera.boxHeight) > 0 ? Number(media.camera.boxHeight) : null,
      cornerRadius: Number(media.camera.cornerRadius ?? 0.14),
      margin: Number(media.camera.margin ?? 0.04),
      frameStyle: media.camera.frameStyle || 'standard',
      shadow: cameraShadowStrength(media.camera.shadow),
      softBlur: cameraSoftBlur(media.camera.softBlur),
      mirror: !!media.camera.mirror,
      followZoom: !!media.camera.followZoom,
      muted: true, volume: 1,
    })
  }
  ;(Array.isArray(media.audio) ? media.audio : []).forEach((item) => {
    if (!item?.path) return
    const path = resolveProjectPath(dir, item.path)
    const isSystemAudio = item.kind === 'system'
    items.push({
      id: newId('audio'), kind: 'audio', trackId: isSystemAudio ? 'audio-2' : 'audio-1',
      assetId: path, path, name: item.name || (isSystemAudio ? '系统声音' : '麦克风'),
      videoUrl: assetUrl(path), duration,
      trimStart: 0, trimEnd: duration, speed: 1, timelineStart: 0,
      muted: false, volume: 1,
    })
  })
  return { tracks, clips: items }
}

/** 用工程数据恢复编辑器（供「导入 .recordly」复用） */
export function applyProjectData(data, baseDir) {
  restoreFromProject(data, baseDir || '')
}

/** 用工程数据恢复编辑器（屏幕轨 + 独立媒体轨 + 覆盖层） */
function restoreFromProject(data, dir) {
  const media = data.media || {}
  const duration = Number(data.duration) || 0
  const screenPath = resolveProjectPath(dir, media.screen?.path)
  const savedTimeline = Array.isArray(data.timeline) ? data.timeline : []
  // 兼容两种来源：新工程 data.mediaTimeline；旧工程把轨道存在 data.media.tracks/clips
  const savedMedia = data.mediaTimeline
    || (data.media && (Array.isArray(data.media.tracks) || Array.isArray(data.media.clips)) ? data.media : null)
  if (savedTimeline.length) {
    const restored = savedTimeline.map((c) => ({ ...c, path: resolveProjectPath(dir, c.path) }))
    const mediaData = savedMedia
      ? {
        tracks: savedMedia.tracks,
        clips: (savedMedia.clips || []).map((c) => ({ ...c, path: resolveProjectPath(dir, c.path) })),
      }
      : mediaTimelineFromProject(data, dir, duration)
    restoreTimeline(restored, mediaData)
  } else if (screenPath) {
    const name = data.project?.name || '屏幕录制'
    restoreTimeline(
      [{
        id: newId('clip'), assetId: screenPath, path: screenPath, name,
        duration, width: 0, height: 0, hasAudio: false, camera: null,
        trimStart: 0, trimEnd: duration, speed: 1, muted: false, volume: 1,
      }],
      mediaTimelineFromProject(data, dir, duration),
    )
  } else {
    resetClips()
  }
  restoreOverlays(data.overlays)
  if (data.cursor && typeof data.cursor === 'object') Object.assign(cursorCfg, data.cursor)
}

// ---------------- 变更操作 ----------------

/** 创建空项目（原型模拟后端 ProjectService::create_project） */
export function createProject(req) {
  const project = {
    id: 'p-' + Date.now().toString(36),
    name: req.name,
    mediaRoot: req.mediaRoot,
    ratio: req.ratio,
    createdAt: new Date().toISOString(),
    dirty: true,
  }
  customProjects.value.unshift({
    id: project.id, name: project.name, created: project.createdAt,
    ratio: project.ratio, timeline: [],
  })
  persistCustomProjects()
  currentProject.value = project
  resetClips()
  return project
}

/** 组装工程文件内容（素材路径相对项目目录，便于整个文件夹搬移） */
export function buildProjectContent(scene = null) {
  const dir = currentProject.value?.dir || ''
  const projectName = currentProject.value?.name || '未命名项目'
  const timeline = clips.value.map((c) => ({
    ...c, videoUrl: undefined, thumb: undefined, path: toProjectPath(dir, c.path),
  }))
  const mediaData = serializeMediaTimeline()
  mediaData.clips = mediaData.clips.map((c) => ({
    ...c, videoUrl: undefined, path: toProjectPath(dir, c.path),
  }))
  const camera = mediaData.clips.find((c) => c.kind === 'camera')
  const audio = mediaData.clips.filter((c) => c.kind === 'audio')
  return {
    format: 'recordly-project',
    version: 2,
    project: { name: projectName, ratio: currentProject.value?.ratio || '16:9' },
    duration: totalDuration.value,
    media: {
      screen: timeline[0]?.path ? { path: timeline[0].path } : null,
      camera: camera
        ? {
            path: camera.path, position: camera.position, shape: camera.shape, scale: camera.scale,
            x: camera.x ?? null, y: camera.y ?? null,
            boxWidth: camera.boxWidth ?? null, boxHeight: camera.boxHeight ?? null,
            cornerRadius: camera.cornerRadius ?? 0.14, margin: camera.margin ?? 0.04,
            frameStyle: camera.frameStyle || 'standard',
            shadow: cameraShadowStrength(camera.shadow), softBlur: cameraSoftBlur(camera.softBlur),
            mirror: !!camera.mirror, followZoom: !!camera.followZoom,
          }
        : null,
      audio: audio.map((c) => ({ kind: c.name, name: c.name, path: c.path })),
    },
    timeline,
    mediaTimeline: mediaData,
    overlays: serializeOverlays(),
    scene: scene || currentProject.value?.scene || null,
    cursor: JSON.parse(JSON.stringify(cursorCfg)),
  }
}

/** 保存当前项目：录制项目直接写回 project.recordly；空项目保留 localStorage */
export async function saveCurrentTimeline(scene = null) {
  if (!currentProject.value) return false
  const timeline = serializeTimeline()
  const media = serializeMediaTimeline()
  const overlays = serializeOverlays()
  const sceneData = scene || currentProject.value?.scene || null
  const p = customProjects.value.find((x) => x.id === currentProject.value.id)
  try {
    if (p) {
      p.timeline = timeline
      p.media = media
      p.overlays = overlays
      p.scene = sceneData
      persistCustomProjects()
    }
    if (currentProject.value.dir) {
      const path = `${norm(currentProject.value.dir)}/project.recordly`
      await invoke('save_project_file', { path, content: JSON.stringify(buildProjectContent(sceneData), null, 2) })
    }
  } catch (e) {
    console.warn('保存工程文件失败', e)
    return false
  }
  timelineDirty.value = false
  currentProject.value.dirty = false
  currentProject.value.scene = sceneData
  return true
}

/** 打开项目：录制工程 → 载入全部轨道；空项目 → 空编辑器 */
export async function openProject(id) {
  const p = recentProjects.value.find((x) => x.id === id)
  if (!p) return null
  if (p.dir) {
    const content = await invoke('open_project', { dir: p.dir }).catch(() => null)
    if (!content) return null
    let data
    try { data = JSON.parse(content) } catch { return null }
    resetClips()
    currentProject.value = {
      id,
      name: data.project?.name || p.name,
      dir: p.dir,
      mediaRoot: p.dir,
      filePath: `${norm(p.dir)}/project.recordly`,
      ratio: '16:9',
      dirty: false,
      scene: data.scene || null,
    }
    restoreFromProject(data, p.dir)
    return currentProject.value
  }
  const custom = customProjects.value.find((x) => x.id === id)
  currentProject.value = {
    id: p.id,
    name: p.name,
    mediaRoot: '',
    ratio: p.ratio || '16:9',
    dirty: false,
    scene: custom?.scene || null,
  }
  resetClips()
  if (custom?.timeline?.length) {
    restoreTimeline(custom.timeline, custom.media)
    restoreOverlays(custom.overlays)
    currentProject.value.restoredSavedOverlays = true
  }
  return currentProject.value
}

/**
 * 删除项目：
 * - 空项目：删除 localStorage 记录
 * - 录制项目：删除磁盘项目文件夹（含所有独立素材）
 */
export async function deleteProject(id) {
  if (!id) return false
  if (id.startsWith('proj:')) {
    const ok = await invoke('delete_project', { dir: id.slice(5) }).catch(() => false)
    if (!ok) return false
    projects.value = projects.value.filter((p) => 'proj:' + p.dir !== id)
  } else if (id.startsWith('rec:')) {
    const ok = await deleteAsset(id.slice(4))
    if (!ok) return false
  } else {
    const idx = customProjects.value.findIndex((x) => x.id === id)
    if (idx < 0) return false
    customProjects.value.splice(idx, 1)
    persistCustomProjects()
  }
  if (currentProject.value?.id === id) {
    currentProject.value = null
    resetClips()
  }
  return true
}

/** 批量删除项目 */
export async function deleteProjects(ids) {
  let count = 0
  for (const id of ids) {
    if (await deleteProject(id)) count += 1
  }
  return { count }
}

/** 从刚结束的录制打开项目（path = 项目目录） */
export async function openRecordingProject(dir, name) {
  await refreshProjects()
  const found = projects.value.find((p) => norm(p.dir).toLowerCase() === norm(dir).toLowerCase())
  const id = found ? 'proj:' + found.dir : 'proj:' + dir
  if (!found) {
    projects.value.unshift({ dir, name: name || '录制项目', created: new Date().toISOString(), duration: 0, thumb: '', has_camera: false, audio: [] })
  }
  return openProject(id)
}

/**
 * 从已有录制创建新项目（兼容旧入口：直接用素材路径新建）：
 * 时间轴预置该素材片段
 */
export function createProjectFromRecording(recording) {
  const name = recording.name.replace(/\.[^.]+$/, '') + ' · 新项目'
  currentProject.value = {
    id: 'p-' + Date.now().toString(36),
    name,
    mediaRoot: '',
    ratio: '16:9',
    createdAt: new Date().toISOString(),
    dirty: true,
  }
  resetClips()
  const path = recording.path || ''
  restoreTimeline([{
    id: newId('clip'), assetId: recording.id || path, path, name: recording.name,
    duration: (recording.duration || 0) / 1000, width: 0, height: 0,
    hasAudio: !!recording.hasAudio, camera: recording.camera || null,
    trimStart: 0, trimEnd: (recording.duration || 0) / 1000, speed: 1,
    muted: false, volume: 1,
  }], null)
  return currentProject.value
}
