<script setup>
import { ref, computed, watch, onMounted } from 'vue'
import AppIcon from '../components/AppIcon.vue'
import ConfirmDialog from '../components/ConfirmDialog.vue'
import PagerBar from '../components/PagerBar.vue'
import { usePagedList } from '../composables/usePagedList.js'
import {
  recentProjects,
  openProject,
  refreshProjects,
  createProjectFromRecording,
  deleteProjects,
} from '../stores/project.js'
import {
  collections,
  recordingAssets,
  importRecordingFromDisk,
  deleteAssets,
} from '../stores/assets.js'

/**
 * 打开 / 导入 页面
 * ------------------------------------------------------------
 * 首页的「打开项目」与「导入录制」指向同一个页面（文档 10.1 首页功能项）：
 *   页签「项目」→ ProjectService::open_project，选择项目文件加载快照
 *   页签「录制」→ 从已有录制创建新项目（M24「从已有录制创建新项目」）
 *
 * 列表能力：关键字搜索、类型/素材集筛选、排序、分页、多选与批量删除
 */
const props = defineProps({
  tab: { type: String, default: 'project' },
})
const emit = defineEmits(['navigate', 'back'])

const activeTab = ref(props.tab)
watch(() => props.tab, (v) => { activeTab.value = v })

const keyword = ref('')
const importing = ref('')

// ---------------- 项目 ----------------
/** 类型筛选：null 全部 | empty 空项目 | recording 录制派生项目 */
const projectType = ref(null)
const projectSort = ref('default')

const filteredProjects = computed(() => {
  const k = keyword.value.trim().toLowerCase()
  let list = recentProjects.value
  // 录制工程（有 dir）与新建空项目分开筛选
  if (projectType.value === 'empty') list = list.filter((p) => !p.dir)
  if (projectType.value === 'recording') list = list.filter((p) => !!p.dir)
  if (k) list = list.filter((p) => p.name.toLowerCase().includes(k))
  if (projectSort.value === 'name') {
    list = [...list].sort((a, b) => a.name.localeCompare(b.name, 'zh-Hans-CN'))
  }
  return list
})

const {
  page: projPage, pageSize: projPageSize, total: projTotal,
  pageCount: projPageCount, paged: projPaged, resetPage: projResetPage,
} = usePagedList(filteredProjects, { pageSize: 20 })

const selectedProjects = ref(new Set())

function toggleProject(id) {
  const s = new Set(selectedProjects.value)
  s.has(id) ? s.delete(id) : s.add(id)
  selectedProjects.value = s
}

const projPageAll = computed(
  () => projPaged.value.length > 0 && projPaged.value.every((p) => selectedProjects.value.has(p.id)),
)

function toggleProjPageAll() {
  const s = new Set(selectedProjects.value)
  if (projPageAll.value) projPaged.value.forEach((p) => s.delete(p.id))
  else projPaged.value.forEach((p) => s.add(p.id))
  selectedProjects.value = s
}

watch([keyword, projectType, projectSort], () => {
  projResetPage()
  const alive = new Set(filteredProjects.value.map((p) => p.id))
  const next = new Set([...selectedProjects.value].filter((id) => alive.has(id)))
  if (next.size !== selectedProjects.value.size) selectedProjects.value = next
})

async function open(p) {
  await openProject(p.id)
  emit('navigate', 'editor')
}

onMounted(() => { void refreshProjects() })

// ---------------- 录制 ----------------
const recCollection = ref(null)
const recSort = ref('newest')

const filteredRecordings = computed(() => {
  const k = keyword.value.trim().toLowerCase()
  let list = recordingAssets()
  if (recCollection.value) list = list.filter((a) => a.collectionId === recCollection.value)
  if (k) list = list.filter((a) => a.name.toLowerCase().includes(k))
  if (recSort.value === 'oldest') {
    list = [...list].sort((a, b) => String(a.createdAt).localeCompare(String(b.createdAt)))
  } else if (recSort.value === 'name') {
    list = [...list].sort((a, b) => a.name.localeCompare(b.name, 'zh-Hans-CN'))
  }
  return list
})

const {
  page: recPage, pageSize: recPageSize, total: recTotal,
  pageCount: recPageCount, paged: recPaged, resetPage: recResetPage,
} = usePagedList(filteredRecordings, { pageSize: 20 })

const selectedRecordings = ref(new Set())

function toggleRecording(id) {
  const s = new Set(selectedRecordings.value)
  s.has(id) ? s.delete(id) : s.add(id)
  selectedRecordings.value = s
}

const recPageAll = computed(
  () => recPaged.value.length > 0 && recPaged.value.every((r) => selectedRecordings.value.has(r.id)),
)

function toggleRecPageAll() {
  const s = new Set(selectedRecordings.value)
  if (recPageAll.value) recPaged.value.forEach((r) => s.delete(r.id))
  else recPaged.value.forEach((r) => s.add(r.id))
  selectedRecordings.value = s
}

watch([keyword, recCollection, recSort], () => {
  recResetPage()
  const alive = new Set(filteredRecordings.value.map((r) => r.id))
  const next = new Set([...selectedRecordings.value].filter((id) => alive.has(id)))
  if (next.size !== selectedRecordings.value.size) selectedRecordings.value = next
})

/** 切换页签时清空搜索与选中，避免筛选条件互相干扰 */
watch(activeTab, () => {
  keyword.value = ''
  selectedProjects.value = new Set()
  selectedRecordings.value = new Set()
})

function collectionName(id) {
  return collections.value.find((c) => c.id === id)?.name || '未归档'
}

function createFrom(rec) {
  createProjectFromRecording(rec)
  emit('navigate', 'editor')
}

/** 从磁盘导入录制（原生文件选择器 + 后端探测） */
async function pickFromDisk() {
  const asset = await importRecordingFromDisk()
  if (asset) importing.value = asset.id
}

// ---------------- 删除 ----------------
const pendingDelete = ref(null) // { kind: 'project'|'recording', ids: [], names: [] }
const deleteError = ref('')

function askDeleteProject(p) {
  deleteError.value = ''
  pendingDelete.value = { kind: 'project', ids: [p.id], names: [p.name] }
}

function askDeleteRecording(r) {
  deleteError.value = ''
  pendingDelete.value = { kind: 'recording', ids: [r.id], names: [r.name] }
}

function askDeleteSelectedProjects() {
  if (!selectedProjects.value.size) return
  deleteError.value = ''
  const picked = filteredProjects.value.filter((p) => selectedProjects.value.has(p.id))
  pendingDelete.value = {
    kind: 'project',
    ids: picked.map((p) => p.id),
    names: picked.map((p) => p.name),
  }
}

function askDeleteSelectedRecordings() {
  if (!selectedRecordings.value.size) return
  deleteError.value = ''
  const picked = filteredRecordings.value.filter((r) => selectedRecordings.value.has(r.id))
  pendingDelete.value = {
    kind: 'recording',
    ids: picked.map((r) => r.id),
    names: picked.map((r) => r.name),
  }
}

/** 项目中由录制派生的数量（这些会连带删除磁盘文件） */
const pendingPhysicalCount = computed(() => {
  const d = pendingDelete.value
  if (!d || d.kind !== 'project') return 0
  return d.ids.filter((id) => id.startsWith('rec:')).length
})

const deleteMessage = computed(() => {
  const d = pendingDelete.value
  if (!d) return ''
  const single = d.ids.length === 1
  const preview = d.names.slice(0, 5).join('、') + (d.names.length > 5 ? ' 等' : '')

  if (d.kind === 'project') {
    const physical = pendingPhysicalCount.value
    if (single) {
      return physical
        ? `删除项目「${d.names[0]}」？\n该项目由录制文件生成，将同步删除对应的磁盘视频文件，此操作不可恢复。`
        : `删除项目「${d.names[0]}」？\n仅移除项目记录，不会删除关联素材文件。`
    }
    return physical
      ? `删除选中的 ${d.ids.length} 个项目？\n${preview}\n其中 ${physical} 个由录制生成，将同步删除磁盘视频文件，此操作不可恢复。`
      : `删除选中的 ${d.ids.length} 个项目？\n${preview}\n仅移除项目记录，不会删除关联素材文件。`
  }
  return single
    ? `删除录制「${d.names[0]}」？\n将同时删除磁盘上的视频文件，此操作不可恢复。`
    : `删除选中的 ${d.ids.length} 个录制？\n${preview}\n将同时删除磁盘上的视频文件，此操作不可恢复。`
})

const deleteConfirmText = computed(() => {
  const d = pendingDelete.value
  if (!d) return '删除'
  if (d.kind === 'recording') return '删除文件'
  return pendingPhysicalCount.value > 0 ? '删除文件' : '删除项目'
})

async function confirmDelete() {
  const d = pendingDelete.value
  if (!d) return
  const res = d.kind === 'project'
    ? await deleteProjects(d.ids)
    : await deleteAssets(d.ids)
  if (res.count < d.ids.length) {
    deleteError.value = `成功删除 ${res.count} 项，${d.ids.length - res.count} 项失败：文件可能被占用或不在录制目录中，请检查后重试。`
    return
  }
  const gone = new Set(d.ids)
  const target = d.kind === 'project' ? selectedProjects : selectedRecordings
  const s = new Set(target.value)
  gone.forEach((id) => s.delete(id))
  target.value = s
  pendingDelete.value = null
}
</script>

<template>
  <div class="view-scroll">
    <div class="view-inner">
      <!-- 工具行：返回 + 页签 + 搜索，合并为一行以压缩头部占用 -->
      <div class="head-row">
        <button class="back-btn" title="返回首页" @click="emit('back')">
          <AppIcon name="chevronRight" :size="16" class="back-icon" />
        </button>

        <div class="tabs">
          <button class="tab" :class="{ active: activeTab === 'project' }" @click="activeTab = 'project'">
            <AppIcon name="folder" :size="15" /> 项目
            <em class="font-data">{{ recentProjects.length }}</em>
          </button>
          <button class="tab" :class="{ active: activeTab === 'recording' }" @click="activeTab = 'recording'">
            <AppIcon name="record" :size="15" /> 录制
            <em class="font-data">{{ recordingAssets().length }}</em>
          </button>
        </div>

        <div class="search-row">
          <span class="search-icon"><AppIcon name="search" :size="14" /></span>
          <input
            v-model="keyword"
            class="input search-input"
            type="text"
            :placeholder="activeTab === 'project' ? '搜索项目名称…' : '搜索录制文件…'"
          />
        </div>
      </div>

      <!-- 页签一：项目 -->
      <section v-if="activeTab === 'project'" class="list-section">
        <!-- 筛选 / 排序 / 批量操作 -->
        <div class="filter-row">
          <button class="f-chip" :class="{ active: projectType === null }" @click="projectType = null">全部</button>
          <button class="f-chip" :class="{ active: projectType === 'empty' }" @click="projectType = 'empty'">空项目</button>
          <button class="f-chip" :class="{ active: projectType === 'recording' }" @click="projectType = 'recording'">
            录制项目
          </button>
          <select v-model="projectSort" class="sort-select font-data">
            <option value="default">默认排序</option>
            <option value="name">名称排序</option>
          </select>
          <div class="sel-actions">
            <button class="f-link" @click="toggleProjPageAll">
              {{ projPageAll ? '取消本页全选' : '全选本页' }}
            </button>
            <span class="sel-count font-data">{{ selectedProjects.size }} 已选</span>
            <button v-if="selectedProjects.size" class="f-danger" @click="askDeleteSelectedProjects">
              <AppIcon name="trash" :size="12" /> 批量删除
            </button>
          </div>
        </div>

        <div v-if="projTotal === 0" class="empty">
          <AppIcon name="folder" :size="26" />
          <span>没有匹配的项目</span>
          <em class="font-data">NO MATCHING PROJECT</em>
        </div>
        <div
          v-for="p in projPaged"
          :key="p.id"
          class="row"
          :class="{ selected: selectedProjects.has(p.id) }"
          role="button"
          tabindex="0"
          @click="open(p)"
          @keyup.enter="open(p)"
        >
          <span
            class="row-check"
            :class="{ on: selectedProjects.has(p.id) }"
            title="选择项目"
            @click.stop="toggleProject(p.id)"
          >
            <AppIcon v-if="selectedProjects.has(p.id)" name="check" :size="12" />
          </span>
          <span class="row-thumb" :style="{ background: p.hue }">
            <span class="rt-play"><AppIcon name="play" :size="16" /></span>
            <span class="rt-tag font-data">{{ p.tag }}</span>
          </span>
          <span class="row-info">
            <span class="row-name ellipsis">{{ p.name }}</span>
            <span class="row-meta font-data ellipsis">{{ p.meta }}</span>
          </span>
          <span class="row-side">
            <span class="row-updated font-data">{{ p.updated }}</span>
            <span class="row-open">打开 →</span>
            <button class="row-del" title="删除项目" @click.stop="askDeleteProject(p)">
              <AppIcon name="trash" :size="14" />
            </button>
          </span>
        </div>

        <PagerBar
          :total="projTotal"
          :page="projPage"
          :page-count="projPageCount"
          :page-size="projPageSize"
          unit="个项目"
          @update:page="projPage = $event"
          @update:page-size="projPageSize = $event"
        />

        <div class="foot-action">
          <button class="btn btn-ghost btn-sm" @click="activeTab = 'recording'">
            <AppIcon name="video" :size="15" /> 查看已有录制…
          </button>
          <span class="foot-note font-data">ProjectService::open_project</span>
        </div>
      </section>

      <!-- 页签二：录制 -->
      <section v-else class="list-section">
        <div class="filter-row">
          <select v-model="recCollection" class="sort-select font-data">
            <option :value="null">全部素材集</option>
            <option v-for="c in collections" :key="c.id" :value="c.id">{{ c.name }}</option>
          </select>
          <select v-model="recSort" class="sort-select font-data">
            <option value="newest">最新优先</option>
            <option value="oldest">最早优先</option>
            <option value="name">名称排序</option>
          </select>
          <div class="sel-actions">
            <button class="f-link" @click="toggleRecPageAll">
              {{ recPageAll ? '取消本页全选' : '全选本页' }}
            </button>
            <span class="sel-count font-data">{{ selectedRecordings.size }} 已选</span>
            <button v-if="selectedRecordings.size" class="f-danger" @click="askDeleteSelectedRecordings">
              <AppIcon name="trash" :size="12" /> 批量删除
            </button>
          </div>
        </div>

        <div v-if="recTotal === 0" class="empty">
          <AppIcon name="record" :size="26" />
          <span>还没有可导入的录制</span>
          <em class="font-data">NO RECORDING AVAILABLE</em>
        </div>
        <div
          v-for="r in recPaged"
          :key="r.id"
          class="row"
          :class="{ processing: r.status === 'processing', selected: selectedRecordings.has(r.id) }"
        >
          <span
            class="row-check"
            :class="{ on: selectedRecordings.has(r.id) }"
            title="选择录制"
            @click="toggleRecording(r.id)"
          >
            <AppIcon v-if="selectedRecordings.has(r.id)" name="check" :size="12" />
          </span>
          <span class="row-thumb" :style="{ background: r.hue }">
            <img v-if="r.thumb" :src="r.thumb" class="row-thumb-img" alt="" @error="$event.target.style.display = 'none'" />
            <span v-else class="rt-play"><AppIcon name="play" :size="16" /></span>
            <span class="rt-tag font-data">{{ r.kind === 'audio' ? 'WAV' : 'MP4' }}</span>
          </span>
          <span class="row-info">
            <span class="row-name ellipsis">{{ r.name }}</span>
            <span class="row-meta font-data ellipsis">
              {{ r.status === 'processing' ? '正在探测媒体信息…' : `${r.meta} · ${r.size}` }}
            </span>
          </span>
          <span class="row-side">
            <span class="row-updated font-data">{{ collectionName(r.collectionId) }}</span>
            <button
              class="row-open as-btn"
              :disabled="r.status === 'processing'"
              @click="createFrom(r)"
            >创建项目</button>
            <button
              class="row-del"
              title="删除录制"
              :disabled="r.status === 'processing'"
              @click.stop="askDeleteRecording(r)"
            >
              <AppIcon name="trash" :size="14" />
            </button>
          </span>
        </div>

        <PagerBar
          :total="recTotal"
          :page="recPage"
          :page-count="recPageCount"
          :page-size="recPageSize"
          unit="个录制"
          @update:page="recPage = $event"
          @update:page-size="recPageSize = $event"
        />

        <div class="foot-action">
          <button class="btn btn-ghost btn-sm" @click="pickFromDisk">
            <AppIcon name="video" :size="15" /> 从磁盘导入录制…
          </button>
          <span class="foot-note font-data">AssetService::import_asset</span>
        </div>
      </section>
    </div>

    <ConfirmDialog
      :visible="!!pendingDelete"
      title="确认删除"
      :message="deleteMessage"
      :confirm-text="deleteConfirmText"
      @cancel="pendingDelete = null"
      @confirm="confirmDelete"
    >
      <template v-if="deleteError">
        <p class="delete-error">{{ deleteError }}</p>
      </template>
    </ConfirmDialog>
  </div>
</template>

<style scoped>
.view-scroll { width: 100%; height: 100%; overflow-y: auto; }
.view-inner { padding: clamp(14px, 1.8vw, 24px) clamp(16px, 2.6vw, 40px) clamp(24px, 3.4vh, 40px); }

/* 工具行：返回 + 页签 + 搜索合并一行 */
.head-row {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-bottom: 14px;
  flex-wrap: wrap;
}
.back-btn {
  width: 30px; height: 30px; border-radius: 7px; flex: 0 0 auto;
  display: grid; place-items: center; color: var(--text-muted);
  background: var(--surface-panel-2); border: 1px solid var(--border-color);
  transition: all var(--transition);
}
.back-btn:hover { color: var(--color-primary); border-color: var(--color-indicator); }
.back-icon { transform: rotate(180deg); }

/* 页签 */
.tabs { display: flex; gap: 3px; border-bottom: 1px solid var(--border-color); flex: 0 0 auto; }
.tab {
  display: inline-flex; align-items: center; gap: 6px;
  padding: 7px 11px; font-size: 12px; font-weight: 600;
  color: var(--text-muted); border-bottom: 2px solid transparent;
  margin-bottom: -1px; transition: all var(--transition);
}
.tab:hover { color: var(--text-base); }
.tab.active { color: var(--color-selected); border-bottom-color: var(--color-selected); }
.tab em { font-style: normal; font-size: 9px; opacity: .7; }

/* 搜索：靠右 */
.search-row { position: relative; flex: 1 1 200px; max-width: 340px; margin-left: auto; }
.search-icon { position: absolute; left: 9px; top: 50%; transform: translateY(-50%); color: var(--text-muted); display: grid; place-items: center; }
.search-input { padding: 7px 10px 7px 29px; font-size: 12px; }

/* 筛选 / 排序 / 批量操作行 */
.filter-row {
  display: flex; align-items: center; gap: 6px; flex-wrap: wrap;
  padding: 7px 9px; border-radius: var(--radius-md);
  background: var(--surface-panel-2); border: 1px solid var(--border-color);
}
.f-chip {
  padding: 3px 10px; border-radius: 999px; font-size: 11px;
  background: var(--surface-panel); border: 1px solid var(--border-color); color: var(--text-muted);
  transition: all var(--transition); white-space: nowrap;
}
.f-chip:hover { border-color: var(--color-indicator); color: var(--text-base); }
.f-chip.active { background: var(--color-selected); border-color: var(--color-selected); color: #fff; }
.sort-select {
  padding: 3px 6px; border-radius: 999px;
  border: 1px solid var(--border-color); background: var(--surface-panel);
  color: var(--text-muted); font-size: 11px; outline: none; cursor: pointer;
  max-width: 160px;
}
.sort-select:focus { border-color: var(--color-selected); }
.sel-actions { display: flex; align-items: center; gap: 9px; margin-left: auto; }
.f-link { font-size: 11px; font-weight: 600; color: var(--color-selected); }
.f-link:hover { text-decoration: underline; }
.sel-count { font-size: 10px; color: var(--text-muted); }
.f-danger {
  display: inline-flex; align-items: center; gap: 4px;
  font-size: 11px; font-weight: 600; color: var(--color-danger);
  padding: 3px 8px; border-radius: 5px;
  background: color-mix(in srgb, var(--color-danger) 12%, transparent);
}
.f-danger:hover { background: color-mix(in srgb, var(--color-danger) 20%, transparent); }

/* 列表 */
.list-section { display: flex; flex-direction: column; gap: 6px; }
.row {
  display: flex; align-items: center; gap: 12px;
  width: 100%; padding: 9px 11px; text-align: left;
  border-radius: var(--radius-md); border: 1px solid var(--border-color);
  background: var(--surface-panel); transition: all var(--transition); cursor: pointer;
}
.row:hover { border-color: var(--color-indicator); background: var(--surface-hover); }
.row:focus-visible { outline: 2px solid var(--color-selected); outline-offset: 1px; }
.row.processing { opacity: .6; }
.row.selected { border-color: var(--color-selected); background: var(--surface-active); }

/* 勾选框 */
.row-check {
  width: 17px; height: 17px; border-radius: 4px; flex: 0 0 auto;
  border: 1.5px solid var(--border-strong);
  display: grid; place-items: center; color: #fff;
  transition: all var(--transition);
}
.row-check:hover { border-color: var(--color-selected); }
.row-check.on { background: var(--color-selected); border-color: var(--color-selected); }

.row-thumb {
  width: 58px; height: 36px; border-radius: 5px; flex: 0 0 auto;
  position: relative; display: grid; place-items: center; overflow: hidden;
}
.row-thumb-img {
  position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover;
}
.rt-play { color: rgba(255,255,255,.9); opacity: .85; }
.rt-tag {
  position: absolute; right: 3px; bottom: 2px;
  font-size: 7px; color: #fff; background: rgba(0,0,0,.45);
  padding: 0 3px; border-radius: 2px;
}
.row-info { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
.row-name { font-size: 13px; font-weight: 600; color: var(--text-strong); }
.row-meta { font-size: 10px; color: var(--text-muted); }
.row-side { display: flex; align-items: center; gap: 12px; flex: 0 0 auto; }
.row-updated { font-size: 10px; color: var(--text-muted); }
.row-open { font-size: 11px; font-weight: 600; color: var(--color-selected); white-space: nowrap; }
.row-open.as-btn {
  padding: 5px 11px; border-radius: 6px;
  background: var(--surface-panel-2); border: 1px solid var(--border-color);
}
button.row-open.as-btn:hover:not(:disabled) { background: var(--color-selected); color: #fff; border-color: var(--color-selected); }
.row-open.as-btn:disabled { opacity: .5; cursor: not-allowed; }
.row-del {
  width: 26px; height: 26px; border-radius: 6px; flex: 0 0 auto;
  display: grid; place-items: center; color: var(--text-muted);
  opacity: .55; transition: all var(--transition);
}
.row:hover .row-del, .row-del:focus-visible { opacity: 1; }
.row-del:hover { background: color-mix(in srgb, var(--color-danger) 14%, transparent); color: var(--color-danger); }
.row-del:disabled { opacity: .3; cursor: not-allowed; }
.delete-error { margin-top: 10px; font-size: 11px; color: var(--color-danger); }

/* 空态 */
.empty {
  display: flex; flex-direction: column; align-items: center; gap: 6px;
  padding: 44px 12px; color: var(--text-muted); font-size: 12px;
}
.empty em { font-size: 9px; opacity: .6; font-style: normal; }

/* 底部动作 */
.foot-action {
  display: flex; align-items: center; justify-content: space-between; gap: 12px;
  margin-top: 14px; padding-top: 14px; border-top: 1px solid var(--border-color);
  flex-wrap: wrap;
}
.foot-note { font-size: 9px; color: var(--text-muted); }
</style>
