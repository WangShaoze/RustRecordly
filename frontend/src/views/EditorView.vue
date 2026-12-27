<script setup>
import { ref, computed } from 'vue'
import AppIcon from '../components/AppIcon.vue'
import WindowControls from '../components/WindowControls.vue'
import AssetLibrary from '../components/AssetLibrary.vue'
import EditorMediaPanel from '../components/editor/EditorMediaPanel.vue'
import EditorCaptionPanel from '../components/editor/EditorCaptionPanel.vue'
import EditorScenePanel from '../components/editor/EditorScenePanel.vue'
import EditorCursorPanel from '../components/editor/EditorCursorPanel.vue'
import EditorAnnotationPanel from '../components/editor/EditorAnnotationPanel.vue'
import EditorPreview from '../components/editor/EditorPreview.vue'
import EditorInspector from '../components/editor/EditorInspector.vue'
import EditorTimeline from '../components/editor/EditorTimeline.vue'
import EditorPublishPanel from '../components/editor/EditorPublishPanel.vue'
import { currentProject, saveCurrentTimeline, buildProjectContent, applyProjectData } from '../stores/project.js'
import { assets as libraryAssets } from '../stores/assets.js'
import { invoke } from '../api'
import {
  clips, selectedClipId, selectedClip, totalDuration, totalDurationLabel, timelineDirty,
  addAssetToTimeline, removeClip, resetClips, canUndo, canRedo,
  selectedMediaClip, selectedMediaClipId, updateMediaClip,
} from '../stores/editor.js'
import { cursorCfg } from '../stores/cursor.js'
import { useEditorPlayback } from '../composables/editor/useEditorPlayback.js'
import { useEditorScene } from '../composables/editor/useEditorScene.js'
import { useEditorAutosave } from '../composables/editor/useEditorAutosave.js'
import { useEditorInspector } from '../composables/editor/useEditorInspector.js'
import { useEditorTimeline } from '../composables/editor/useEditorTimeline.js'
import { useEditorAutoZoom } from '../composables/editor/useEditorAutoZoom.js'
import { useEditorCommands } from '../composables/editor/useEditorCommands.js'
import { useEditorPublishing } from '../composables/editor/useEditorPublishing.js'

const emit = defineEmits(['navigate'])
const leftTab = ref('media')
const showLibrary = ref(false)
const projectAssets = computed(() => clips.value)
const projectName = computed(() => currentProject.value?.name || '未命名项目')
const isDirty = computed(() => (currentProject.value?.dirty ?? false) || timelineDirty.value)
const leftTabs = [
  { id: 'media', icon: 'layers', label: '素材' },
  { id: 'caption', icon: 'text', label: '字幕' },
  { id: 'scene', icon: 'effects', label: '场景' },
  { id: 'cursor', icon: 'cursor', label: '光标' },
  { id: 'annotation', icon: 'image', label: '标注' },
]

function openLibrary() { showLibrary.value = true }
function onImported(ids) {
  showLibrary.value = false
  for (const id of ids) {
    const a = libraryAssets.value.find((x) => x.id === id)
    if (a) addAssetToTimeline(a)
  }
}
function removeProjectAsset(a) { removeClip(a.id) }

const playback = useEditorPlayback()
const {
  currentTime, timelineTotal, timelineClips, activeTimelineClip, playheadPct,
  seekToTime, togglePlay,
} = playback
const scene = useEditorScene()
scene.restore(currentProject.value?.scene)

function saveProject() {
  return saveCurrentTimeline(scene.serialize())
}

// 设置页开启「自动保存」后，按固定间隔比较工程快照并落盘
useEditorAutosave(saveProject, () => scene.serialize())

const inspector = useEditorInspector({
  leftTab, timelineClips, currentTime, totalDuration, seekToTime,
})
const {
  selectedOverlay, showInspector, inspectorVisible, selectOverlay, selectClip, selectMediaClip,
  fmtZoom, addZoomSegment,
} = inspector
const timeline = useEditorTimeline({
  timelineTotal, timelineClips, fmtZoom, selectClip, selectMediaClip, selectOverlay,
})
const autoZoom = useEditorAutoZoom(seekToTime, currentTime)
const { totalClicksCount, regenerateAutoZooms, jumpToNextClick } = autoZoom
const commands = useEditorCommands({ activeTimelineClip, currentTime, seekToTime, togglePlay, saveProject })
const {
  doSplit, doUndo, doRedo, doDelete, doDuplicate, doMute,
} = commands
const publishing = useEditorPublishing(scene)
const {
  showPublish, fmt, resolution, fps, pubError, togglePublish, closePublish,
} = publishing

async function goHome() {
  if (!currentProject.value) {
    emit('navigate', 'home')
    return
  }
  if (await saveProject()) {
    emit('navigate', 'home')
    return
  }
  pubError.value = '自动保存失败，请检查项目目录是否可写'
  showPublish.value = true
}

const previewController = {
  ...playback,
  selectedMediaClipId,
  selectMediaClip,
  updateMediaClip,
  sceneBackdropStyle: scene.sceneBackdropStyle,
  sceneScreenStyle: scene.sceneScreenStyle,
  zoomPreviewStyle: inspector.zoomPreviewStyle,
}
const timelineController = {
  ...timeline,
  playheadPct, timelineTotal, seekToTime, selectedOverlay, doSplit, doDelete,
  addZoomSegment, regenerateAutoZooms, doUndo, doRedo, selectClip, selectMediaClip, selectOverlay,
}
const inspectorController = {
  ...inspector,
  selectedMediaClip,
  updateMediaClip,
  autoZoomStatus: autoZoom.autoZoomStatus,
  regenerateAutoZooms, doSplit, doDuplicate, doMute,
}

async function exportProjectFile() {
  // 工程内素材一律写相对路径（相对项目目录），整个项目文件夹可搬移
  const data = buildProjectContent(scene.serialize())
  data.publish = { fmt: fmt.value, resolution: resolution.value, fps: fps.value }
  const defaultName = projectName.value.replace(/[\\/:*?"<>|]/g, '_') || 'Untitled'
  const path = await invoke('pick_project_save', { defaultName }).catch(() => null)
  if (!path) return
  try {
    await invoke('save_project_file', { path, content: JSON.stringify(data, null, 2) })
    currentProject.value = { ...(currentProject.value || {}), filePath: path, dirty: false }
  } catch (e) {
    pubError.value = '保存项目失败：' + (e?.message || String(e))
  }
}
async function importProjectFile() {
  try {
    const path = await invoke('pick_project_file').catch(() => null)
    if (!path) return
    const content = await invoke('read_project_file', { path })
    const data = JSON.parse(content)
    if (!['recordly-project', 'recordly-rust'].includes(data.format)) {
      throw new Error('不是有效的 Recordly 项目文件')
    }
    resetClips()
    const baseDir = path.replace(/[\\/][^\\/]+$/, '')
    applyProjectData(data, baseDir)
    scene.restore(data.scene)
    if (data.cursor && typeof data.cursor === 'object') Object.assign(cursorCfg, data.cursor)
    if (data.publish) {
      if (data.publish.fmt) fmt.value = data.publish.fmt
      if (data.publish.resolution) resolution.value = data.publish.resolution
      if (data.publish.fps) fps.value = data.publish.fps
    }
    currentProject.value = {
      ...(currentProject.value || {}),
      id: 'proj:' + baseDir,
      name: data.project?.name || currentProject.value?.name || '未命名项目',
      dir: baseDir,
      mediaRoot: baseDir,
      filePath: path,
      dirty: false,
      scene: data.scene || null,
    }
  } catch (e) {
    pubError.value = '导入失败：' + (e?.message || String(e))
  }
}
</script>

<template>
  <div class="editor">
    <div class="editor-toolbar">
      <div class="toolbar-left">
        <button class="icon-btn" title="自动保存并返回首页" @click="goHome">
          <AppIcon name="home" :size="17" />
        </button>
        <span class="toolbar-divider"></span>
        <button class="icon-btn" title="撤销 (Ctrl+Z)" :disabled="!canUndo" @click="doUndo"><AppIcon name="undo" :size="17" /></button>
        <button class="icon-btn" title="重做 (Ctrl+Shift+Z)" :disabled="!canRedo" @click="doRedo"><AppIcon name="redo" :size="17" /></button>
        <span class="toolbar-divider"></span>
        <button class="toolbar-project" :title="currentProject?.mediaRoot || ''">
          <span class="proj-dot"></span>
          <span class="font-heading ellipsis">{{ projectName }}</span>
          <span v-if="isDirty" class="dirty-mark">•</span>
        </button>
        <span class="toolbar-divider"></span>
        <button class="icon-btn" title="保存项目时间轴 (Ctrl+S)" :disabled="!clips.length" @click="saveProject"><AppIcon name="save" :size="16" /></button>
        <button class="icon-btn" title="打开 .recordly 项目文件" @click="importProjectFile"><AppIcon name="folder" :size="16" /></button>
        <button class="icon-btn" title="导出 .recordly 项目文件" :disabled="!clips.length" @click="exportProjectFile"><AppIcon name="export" :size="16" /></button>
      </div>
      <div class="toolbar-right">
        <span class="autosave font-data">时长 {{ totalDurationLabel }}</span>
        <button class="btn btn-ghost btn-sm" :disabled="!selectedClip && !selectedMediaClip && !selectedOverlay" @click="doDelete">
          <AppIcon name="trash" :size="15" /> 删除
        </button>
        <div class="publish-wrap">
          <button class="btn btn-primary btn-sm" :class="{ active: showPublish }" @click="togglePublish">
            <AppIcon name="publish" :size="15" /> 发布
          </button>
          <EditorPublishPanel :controller="publishing" />
        </div>
        <WindowControls class="editor-window-controls" />
      </div>
    </div>

    <div v-if="showPublish" class="pub-mask" @click="closePublish"></div>

    <div class="editor-upper" :class="{ 'no-inspector': !showInspector }">
      <aside class="left-panel">
        <div class="panel-tabs">
          <button v-for="t in leftTabs" :key="t.id" class="panel-tab" :class="{ active: leftTab === t.id }" @click="leftTab = t.id">
            <AppIcon :name="t.icon" :size="17" />
            <span>{{ t.label }}</span>
          </button>
        </div>
        <EditorMediaPanel
          v-show="leftTab === 'media'"
          :project-assets="projectAssets"
          :selected-clip-id="selectedClipId"
          @open-library="openLibrary"
          @select="selectClip"
          @remove="removeProjectAsset"
        />
        <EditorCaptionPanel
          v-show="leftTab === 'caption'"
          :current-time="currentTime"
          :total-duration="totalDuration"
          @select="selectOverlay"
        />
        <EditorScenePanel v-show="leftTab === 'scene'" :controller="scene" />
        <EditorCursorPanel
          v-show="leftTab === 'cursor'"
          :total-clicks-count="totalClicksCount"
          @jump-to-next-click="jumpToNextClick"
        />
        <EditorAnnotationPanel
          v-show="leftTab === 'annotation'"
          :current-time="currentTime"
          :total-duration="totalDuration"
          @select="selectOverlay"
        />
      </aside>

      <EditorPreview :controller="previewController" />
      <EditorInspector v-if="showInspector" :controller="inspectorController" />
      <button v-else class="inspector-toggle" title="显示属性面板" @click="inspectorVisible = true">
        <AppIcon name="settings" :size="14" /><span>属性</span>
      </button>
    </div>

    <EditorTimeline :controller="timelineController" />

    <transition name="dlg">
      <div v-if="showLibrary" class="lib-overlay" @click.self="showLibrary = false">
        <div class="lib-modal card">
          <div class="lib-modal-head">
            <span class="lm-icon"><AppIcon name="layers" :size="17" /></span>
            <div class="lm-text">
              <h2 class="section-title">从素材集添加素材</h2>
              <p class="lm-sub">选择素材加入时间轴，添加后仅建立项目引用，不移动源文件</p>
            </div>
            <button class="icon-btn" @click="showLibrary = false" aria-label="关闭">✕</button>
          </div>
          <div class="lib-modal-body">
            <AssetLibrary :visible="true" mode="embedded" @imported="onImported" />
          </div>
        </div>
      </div>
    </transition>
  </div>
</template>

<style scoped>
.editor { width: 100%; height: 100%; display: flex; flex-direction: column; background: var(--surface-app); }
/* 发布面板绝对定位在工具栏下方，工具栏不能裁剪，否则面板只剩顶部一小条 */
.editor-toolbar { height: 44px; flex: 0 0 44px; display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 0 16px; background: var(--color-bg); border-bottom: 1px solid var(--border-color); overflow: visible; }
.toolbar-left, .toolbar-right { display: flex; align-items: center; gap: 6px; height: 100%; min-width: 0; }
.toolbar-right { flex: 0 0 auto; }
.editor-window-controls { height: 100%; margin-left: 6px; flex: 0 0 auto; }
.autosave { font-size: 10px; color: var(--text-muted); margin-right: 6px; flex: 0 0 auto; }
.toolbar-project { display: flex; align-items: center; gap: 8px; margin-left: 4px; color: var(--text-strong); font-size: 14px; max-width: 300px; min-width: 0; flex: 0 1 auto; overflow: hidden; }
/* 窄窗口先舍弃时长文字，避免工具栏右侧挤压窗口按钮 */
@media (max-width: 1120px) { .autosave { display: none; } }
.proj-dot { width: 7px; height: 7px; border-radius: 50%; background: var(--color-primary); }
.dirty-mark { color: var(--color-warning); font-size: 18px; line-height: 0; }
.publish-wrap { position: relative; display: flex; }
.publish-wrap .btn-primary.active { background: var(--color-selected); }
.pub-mask { position: fixed; inset: 0; z-index: 88; }

.editor-upper { flex: 1; position: relative; display: grid; grid-template-columns: clamp(168px, 15vw, 240px) minmax(0, 1fr) clamp(196px, 17vw, 268px); grid-template-rows: minmax(0, 1fr); min-height: 0; overflow: hidden; }
.editor-upper.no-inspector { grid-template-columns: clamp(168px, 15vw, 240px) minmax(0, 1fr); }
.left-panel { background: var(--surface-panel); border-right: 1px solid var(--border-color); display: flex; flex-direction: column; min-height: 0; }
.panel-tabs { display: flex; border-bottom: 1px solid var(--border-color); }
.panel-tab { flex: 1; display: flex; flex-direction: column; align-items: center; gap: 3px; padding: 9px 2px; font-size: 10px; color: var(--text-muted); border-bottom: 2px solid transparent; transition: all var(--transition); }
.panel-tab.active { color: var(--color-selected); border-bottom-color: var(--color-selected); background: var(--surface-hover); }
.inspector-toggle { position: absolute; right: 0; top: 50%; transform: translateY(-50%); z-index: 12; display: flex; flex-direction: column; align-items: center; gap: 4px; padding: 9px 6px; border-radius: 8px 0 0 8px; background: var(--surface-panel); border: 1px solid var(--border-color); color: var(--text-muted); font-size: 10px; box-shadow: var(--shadow-panel); }
.inspector-toggle:hover { color: var(--color-primary); }

.editor :deep(.icon-btn) { width: 30px; height: 30px; border-radius: 6px; display: grid; place-items: center; color: var(--text-muted); transition: all var(--transition); }
.editor :deep(.icon-btn:hover) { background: var(--surface-hover); color: var(--color-primary); }
.editor :deep(.icon-btn.sm) { width: 26px; height: 26px; }
.editor :deep(.icon-btn:disabled) { opacity: .4; cursor: not-allowed; }
.editor :deep(.toolbar-divider) { width: 1px; height: 18px; background: var(--border-color); margin: 0 5px; }
.editor :deep(.left-content) { flex: 1; display: flex; flex-direction: column; min-height: 0; }
.editor :deep(.left-head) { display: flex; align-items: center; justify-content: space-between; font-size: 10px; color: var(--text-muted); padding: 8px 10px; flex: 0 0 auto; }
.editor :deep(.proj-empty) { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 5px; padding: 24px 12px; color: var(--text-muted); font-size: 11px; text-align: center; }
.editor :deep(.proj-empty em) { font-size: 8px; opacity: .6; font-style: normal; }
.editor :deep(.asset-del) { width: 18px; height: 18px; border-radius: 4px; display: grid; place-items: center; color: var(--text-muted); flex: 0 0 auto; }
.editor :deep(.asset-del:hover) { background: color-mix(in srgb, var(--color-badge) 14%, transparent); color: var(--color-badge); }
.editor :deep(.tool-file) { position: relative; display: inline-flex; align-items: center; justify-content: center; gap: 4px; padding: 5px 8px; border-radius: 5px; border: 1px solid var(--border-color); background: var(--surface-panel-2); color: var(--text-base); font-size: 10px; cursor: pointer; transition: all var(--transition); white-space: nowrap; }
.editor :deep(.tool-file:hover) { border-color: var(--color-indicator); color: var(--color-primary); }
.editor :deep(.tool-file input) { position: absolute; inset: 0; opacity: 0; cursor: pointer; width: 100%; }
.editor :deep(.tool-file.block) { display: flex; width: 100%; }
.editor :deep(.hidden-file) { display: none; }
.editor :deep(.scene-sticky-top) { flex: 0 0 auto; background: var(--surface-panel); padding: 12px 12px 8px; border-bottom: 1px solid var(--border-color); }
.editor :deep(.scene-head-row) { display: flex; align-items: center; justify-content: space-between; padding: 2px 2px 12px; flex: 0 0 auto; }
.editor :deep(.scene-title) { font-size: 14px; font-weight: 700; color: var(--text-strong); }
.editor :deep(.scene-row) { display: flex; align-items: center; justify-content: space-between; font-size: 11px; color: var(--text-base); padding: 6px 2px; flex: 0 0 auto; }
.editor :deep(.scene-slider-row) { padding: 5px 2px 7px; flex: 0 0 auto; }
.editor :deep(.scene-slider-row label) { display: flex; align-items: center; gap: 5px; font-size: 10px; color: var(--text-muted); margin-bottom: 5px; }
.editor :deep(.scene-slider-row label .font-data) { margin-left: auto; font-size: 9px; color: var(--color-primary); }
.editor :deep(.scene-slider-row input[type='range']) { width: 100%; height: 4px; accent-color: var(--color-selected); }
.editor :deep(.adv-toggle) { display: flex; align-items: center; gap: 5px; cursor: pointer; }
.editor :deep(.adv-track) { width: 30px; height: 17px; border-radius: 999px; background: var(--surface-inset); border: 1px solid var(--border-color); position: relative; transition: all var(--transition); }
.editor :deep(.adv-knob) { position: absolute; top: 1.5px; left: 1.5px; width: 12px; height: 12px; border-radius: 50%; background: var(--text-muted); transition: all var(--transition); }
.editor :deep(.adv-toggle.on .adv-track) { background: var(--color-selected); border-color: var(--color-selected); }
.editor :deep(.adv-toggle.on .adv-knob) { left: calc(100% - 13.5px); background: #fff; }
.editor :deep(.adv-text) { font-size: 10px; color: var(--text-muted); }
.editor :deep(.adv-toggle.on .adv-text) { color: var(--color-selected); }
.editor :deep(.adv-toggle.mini .adv-track) { width: 28px; height: 16px; }
.editor :deep(.adv-toggle.mini .adv-knob) { width: 10px; height: 10px; }
.editor :deep(.adv-toggle.mini.on .adv-knob) { left: calc(100% - 12.5px); }
.editor :deep(.zoom-label) { font-size: 10px; color: var(--text-muted); }

.lib-overlay { position: fixed; inset: 0; z-index: 100; background: var(--backdrop); backdrop-filter: blur(3px); display: grid; place-items: center; padding: 24px; }
.lib-modal { width: min(460px, 100%); max-height: calc(100vh - 48px); display: flex; flex-direction: column; overflow: hidden; box-shadow: 0 24px 70px rgba(0,0,0,.35); }
.lib-modal-head { display: flex; align-items: flex-start; gap: 11px; padding: 16px 18px 13px; border-bottom: 1px solid var(--border-color); }
.lm-icon { width: 32px; height: 32px; border-radius: 8px; flex: 0 0 auto; display: grid; place-items: center; background: var(--color-primary); color: var(--text-on-primary); }
.lm-text { flex: 1; min-width: 0; }
.lm-text .section-title { font-size: 17px; }
.lm-sub { font-size: 10px; color: var(--text-muted); margin-top: 3px; }
.lib-modal-head .icon-btn { color: var(--text-muted); font-size: 13px; }
.lib-modal-head .icon-btn:hover { background: var(--surface-hover); color: var(--color-danger); }
.lib-modal-body { flex: 1; min-height: 0; overflow: hidden; display: flex; }
.lib-modal-body .lib { flex: 1; min-width: 0; }
.dlg-enter-active, .dlg-leave-active { transition: opacity 180ms ease; }
.dlg-enter-active .lib-modal, .dlg-leave-active .lib-modal { transition: transform 180ms cubic-bezier(0.4,0,0.2,1); }
.dlg-enter-from, .dlg-leave-to { opacity: 0; }
.dlg-enter-from .lib-modal, .dlg-leave-to .lib-modal { transform: translateY(14px) scale(.97); }

@media (max-width: 1180px) { .editor-upper { grid-template-columns: 168px minmax(0, 1fr) 200px; } }
@media (max-width: 940px) { .editor-upper { grid-template-columns: 160px minmax(0, 1fr); } }
@media (max-width: 700px) { .editor-upper { grid-template-columns: minmax(0, 1fr); } .left-panel { display: none; } }
</style>
