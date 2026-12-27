import assert from 'node:assert/strict'
import test from 'node:test'
import { readFile } from 'node:fs/promises'
import * as Vue from 'vue'
import { usePagedList } from '../src/composables/usePagedList.js'
import {
  createLocalStorage, exportToExpression, executeInContext, stripSetupImports,
} from './helpers/vmModules.js'

const root = new URL('../', import.meta.url)

async function loadProjectStore({ invoke = async () => null } = {}) {
  const editor = {
    clips: Vue.ref([]), totalDuration: Vue.ref(0), timelineDirty: Vue.ref(true),
    resetClips() {}, restoreTimeline() {}, serializeTimeline() { return [] },
    serializeMediaTimeline() { return { clips: [], tracks: [] } },
  }
  const script = await readFile(new URL('src/stores/project.js', root), 'utf8')
  const code = exportToExpression(stripSetupImports(script))
  const exported = executeInContext(`${code}\nglobalThis.exports = { currentProject, saveCurrentTimeline }`, {
    ref: Vue.ref, computed: Vue.computed, invoke,
    assetUrl: (path) => path, deleteAsset: async () => ({}),
    ...editor,
    serializeOverlays() { return [] }, restoreOverlays() {}, cursorCfg: {},
    localStorage: createLocalStorage(),
    console: { warn() {}, error() {}, log() {} },
  })
  return { ...exported, timelineDirty: editor.timelineDirty }
}

function createOpenViewGlobals(messages) {
  const projectStore = {
    recentProjects: Vue.ref([]), openProject: async () => null,
    refreshProjects: async () => {}, createProjectFromRecording() {},
    deleteProjects: async () => ({ count: 0 }),
  }
  const globals = {
    ref: Vue.ref, computed: Vue.computed, watch: Vue.watch,
    onMounted: (callback) => callback(),
    defineProps: () => ({ tab: 'project' }),
    defineEmits: () => (name, value) => {
      if (name === 'navigate') messages.push(value)
    },
    AppIcon: {}, ConfirmDialog: {}, ProjectList: {}, RecordingList: {},
    usePagedList,
    recentProjects: projectStore.recentProjects,
    openProject: (...args) => projectStore.openProject(...args),
    refreshProjects: (...args) => projectStore.refreshProjects(...args),
    createProjectFromRecording: (...args) => projectStore.createProjectFromRecording(...args),
    deleteProjects: (...args) => projectStore.deleteProjects(...args),
    collections: Vue.ref([]), recordingAssets: () => [],
    importRecordingFromDisk: async () => null, deleteAssets: async () => ({ count: 0 }),
    localStorage: createLocalStorage(), console,
  }
  return { projectStore, globals }
}

async function loadOpenView() {
  const messages = []
  const { projectStore, globals } = createOpenViewGlobals(messages)
  const source = await readFile(new URL('src/views/OpenView.vue', root), 'utf8')
  const script = source.split('<script setup>')[1].split('</script>')[0]
  const exposed = `globalThis.exports = {
    open, askDeleteProject, askDeleteRecording, askDeleteSelectedProjects,
    selectedProjects, pendingPhysicalCount, deleteMessage,
  }`
  const exported = executeInContext(`${stripSetupImports(script)}\n${exposed}`, globals)
  return { ...exported, projectStore, messages }
}

async function loadHomeView() {
  const messages = []
  const projectStore = { recentProjects: Vue.ref([]), openProject: async () => null }
  const source = await readFile(new URL('src/views/HomeView.vue', root), 'utf8')
  const script = source.split('<script setup>')[1].split('</script>')[0]
  const exported = executeInContext(`${stripSetupImports(script)}\nglobalThis.exports = { onOpenProject }`, {
    ref: Vue.ref, computed: Vue.computed, onMounted: (callback) => callback(),
    defineEmits: () => (name, value) => {
      if (name === 'navigate') messages.push(value)
    },
    AppIcon: {}, NewProjectDialog: {},
    recentProjects: projectStore.recentProjects, createProject() {},
    openProject: (...args) => projectStore.openProject(...args), refreshProjects: async () => {},
    collections: Vue.ref([]), collectionStats: Vue.ref([]), totalAssetCount: Vue.ref(0),
  })
  return { ...exported, projectStore, messages }
}

test('录制工程保存失败时返回 false，且保留全部脏状态', async () => {
  const store = await loadProjectStore({
    invoke: async () => { throw new Error('磁盘写入失败') },
  })
  store.currentProject.value = { id: 'proj:failed', name: '失败工程', dir: 'C:/video/failed', dirty: true }
  const result = await store.saveCurrentTimeline()
  assert.equal(result, false)
  assert.equal(store.timelineDirty.value, true)
  assert.equal(store.currentProject.value.dirty, true)
})

test('录制工程等待保存成功后才清除脏状态并返回 true', async () => {
  let releaseSave
  const save = new Promise((resolve) => { releaseSave = resolve })
  const store = await loadProjectStore({ invoke: async () => { await save } })
  store.currentProject.value = { id: 'proj:success', name: '成功工程', dir: 'C:/video/success' }
  const pending = store.saveCurrentTimeline()
  assert.equal(store.timelineDirty.value, true)
  releaseSave()
  assert.equal(await pending, true)
  assert.equal(store.timelineDirty.value, false)
  assert.equal(store.currentProject.value.dirty, false)
})

test('openProject 返回 null 时不导航到编辑器', async () => {
  const view = await loadOpenView()
  view.projectStore.openProject = async () => null
  await view.open({ id: 'proj:broken' })
  assert.deepEqual(view.messages, [])
})

test('openProject 返回项目时导航到编辑器', async () => {
  const view = await loadOpenView()
  view.projectStore.openProject = async () => ({ id: 'proj:ok' })
  await view.open({ id: 'proj:ok' })
  assert.deepEqual(view.messages, ['editor'])
})

test('proj: 项目计入物理删除，并提示删除整个目录及全部素材', async () => {
  const view = await loadOpenView()
  view.askDeleteProject({ id: 'proj:one', name: '录制工程' })
  assert.equal(view.pendingPhysicalCount.value, 1)
  assert.match(view.deleteMessage.value, /删除整个项目目录及全部素材/)
})

test('rec: 不计入项目目录物理删除', async () => {
  const view = await loadOpenView()
  view.askDeleteRecording({ id: 'rec:one', name: '录制文件' })
  assert.equal(view.pendingPhysicalCount.value, 0)
})

test('批量删除文案按 proj: 数量说明整个目录及全部素材', async () => {
  const view = await loadOpenView()
  view.projectStore.recentProjects.value = [
    { id: 'proj:one', name: '工程一' },
    { id: 'rec:one', name: '录制一' },
    { id: 'proj:two', name: '工程二' },
  ]
  view.selectedProjects.value = new Set(['proj:one', 'rec:one', 'proj:two'])
  view.askDeleteSelectedProjects()
  assert.equal(view.pendingPhysicalCount.value, 2)
  assert.match(view.deleteMessage.value, /其中 2 个由录制生成，将同步删除整个项目目录及全部素材/)
})

test('首页打开工程失败时不导航到编辑器', async () => {
  const view = await loadHomeView()
  view.projectStore.openProject = async () => null
  await view.onOpenProject({ id: 'proj:broken' })
  assert.deepEqual(view.messages, [])
})

test('首页打开工程成功后才导航到编辑器', async () => {
  const view = await loadHomeView()
  view.projectStore.openProject = async () => ({ id: 'proj:ok' })
  await view.onOpenProject({ id: 'proj:ok' })
  assert.deepEqual(view.messages, ['editor'])
})
