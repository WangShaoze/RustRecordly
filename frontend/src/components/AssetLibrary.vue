<script setup>
import { ref, computed, watch } from 'vue'
import AppIcon from './AppIcon.vue'
import ConfirmDialog from './ConfirmDialog.vue'
import PagerBar from './PagerBar.vue'
import { usePagedList } from '../composables/usePagedList.js'
import {
  collections,
  assets,
  queryAssets,
  collectionStats,
  relinkAsset,
  deleteAsset,
  deleteAssets,
  ASSET_KINDS,
} from '../stores/assets.js'

/**
 * 素材库浏览器
 * 对应模块 24「项目素材库与复用」：浏览、搜索排序、重新使用素材、缺失素材定位
 * mode="embedded" 嵌入编辑器左面板 | mode="page" 独立页面
 * 支持：关键字搜索、类型/素材集筛选、排序、分页、多选与批量删除
 */
const props = defineProps({
  visible: { type: Boolean, default: false },
  mode: { type: String, default: 'embedded' },
  collectionId: { type: String, default: null },
  /** 是否提供「添加到项目」动作（素材库页面只做管理，不引入项目） */
  importable: { type: Boolean, default: true },
})
const emit = defineEmits(['cancel', 'imported', 'close', 'update:collectionId'])

const keyword = ref('')
const kindFilter = ref(null)
const activeCollection = ref(props.collectionId || null)
const selectedIds = ref(new Set())

/** 外部（素材库页面点击素材集卡片）切换素材集时同步筛选 */
watch(
  () => props.collectionId,
  (v) => { activeCollection.value = v || null },
)

/** 内部切换素材集时回传，保证父级标题与列表一致 */
watch(activeCollection, (v) => {
  if ((v || null) !== (props.collectionId || null)) emit('update:collectionId', v)
})

watch(
  () => props.visible,
  (v) => {
    if (v) {
      keyword.value = ''
      kindFilter.value = null
      activeCollection.value = props.collectionId || null
      selectedIds.value = new Set()
    }
  },
)

const SORTS = [
  { id: 'newest', label: '最新优先' },
  { id: 'oldest', label: '最早优先' },
  { id: 'name', label: '名称排序' },
]
const sort = ref('newest')

function sortPicker(id) {
  if (id === 'oldest') return (a, b) => String(a.createdAt).localeCompare(String(b.createdAt))
  if (id === 'name') return (a, b) => String(a.name).localeCompare(String(b.name), 'zh-Hans-CN')
  return (a, b) => String(b.createdAt).localeCompare(String(a.createdAt))
}

/** 过滤 + 排序后的完整列表（分页前的数据源） */
const filtered = computed(() => {
  const arr = queryAssets({
    collectionId: activeCollection.value,
    keyword: keyword.value,
    kind: kindFilter.value,
  })
  return arr.sort(sortPicker(sort.value))
})

const { page, pageSize, total, pageCount, paged, resetPage } = usePagedList(filtered, {
  pageSize: props.mode === 'page' ? 20 : 10,
})

/** 筛选条件变化：回到第一页，并清掉已不在结果中的选中项 */
watch([keyword, kindFilter, activeCollection, sort], () => {
  resetPage()
  const alive = new Set(filtered.value.map((a) => a.id))
  const next = new Set([...selectedIds.value].filter((id) => alive.has(id)))
  if (next.size !== selectedIds.value.size) selectedIds.value = next
})

const kindOptions = computed(() => {
  const counts = {}
  for (const a of assets.value) counts[a.kind] = (counts[a.kind] || 0) + 1
  return Object.entries(ASSET_KINDS).map(([id, cfg]) => ({
    id,
    ...cfg,
    count: counts[id] || 0,
  }))
})

function toggle(id) {
  const s = new Set(selectedIds.value)
  s.has(id) ? s.delete(id) : s.add(id)
  selectedIds.value = s
}

/** 本页是否已全选 */
const pageAllSelected = computed(
  () => paged.value.length > 0 && paged.value.every((a) => selectedIds.value.has(a.id)),
)

/** 全选 / 取消全选（仅作用于当前页，避免跨页误删） */
function togglePageAll() {
  const s = new Set(selectedIds.value)
  if (pageAllSelected.value) {
    paged.value.forEach((a) => s.delete(a.id))
  } else {
    paged.value.forEach((a) => s.add(a.id))
  }
  selectedIds.value = s
}

function clearSelection() {
  selectedIds.value = new Set()
}

/** 选中素材：交给上层（编辑器）建立引用 */
function importSelected() {
  emit('imported', [...selectedIds.value])
  selectedIds.value = new Set()
}

function relink(asset) {
  if (asset.status === 'missing') {
    relinkAsset(asset.id)
  }
}

function fmtSize(size) {
  if (!size || size === '—') return '—'
  return size
}

// ---------------- 删除 ----------------
const pendingDelete = ref(null) // { ids: [], names: [], batch: boolean }
const deleteError = ref('')

function askDelete(a) {
  deleteError.value = ''
  pendingDelete.value = { ids: [a.id], names: [a.name], batch: false }
}

function askDeleteSelected() {
  if (!selectedIds.value.size) return
  deleteError.value = ''
  const picked = filtered.value.filter((a) => selectedIds.value.has(a.id))
  pendingDelete.value = {
    ids: picked.map((a) => a.id),
    names: picked.map((a) => a.name),
    batch: true,
  }
}

const deleteMessage = computed(() => {
  const d = pendingDelete.value
  if (!d) return ''
  if (!d.batch) return `删除素材「${d.names[0]}」？\n将删除磁盘上的视频文件，此操作不可恢复。`
  const preview = d.names.slice(0, 5).join('、') + (d.names.length > 5 ? ' 等' : '')
  return `删除选中的 ${d.ids.length} 项素材？\n${preview}\n将删除磁盘上的视频文件，此操作不可恢复。`
})

async function confirmDelete() {
  const d = pendingDelete.value
  if (!d) return
  const res = d.batch
    ? await deleteAssets(d.ids)
    : { count: (await deleteAsset(d.ids[0])) ? 1 : 0, failed: [] }
  if (res.count < d.ids.length) {
    deleteError.value = `成功删除 ${res.count} 项，${d.ids.length - res.count} 项失败：文件可能被占用或不在录制目录中。`
    return
  }
  const gone = new Set(d.ids)
  const s = new Set(selectedIds.value)
  gone.forEach((id) => s.delete(id))
  selectedIds.value = s
  pendingDelete.value = null
}
</script>

<template>
  <div class="lib" :class="mode">
    <!-- 头部 -->
    <div class="lib-head">
      <div class="lib-head-row">
        <span class="lib-title">
          <AppIcon name="layers" :size="15" /> 素材库
          <em class="font-data">{{ total }} ITEMS</em>
        </span>
        <button v-if="mode === 'page'" class="icon-btn sm" @click="emit('close')" aria-label="关闭">✕</button>
      </div>
      <!-- 搜索 -->
      <div class="search-row">
        <span class="search-icon"><AppIcon name="search" :size="14" /></span>
        <input v-model="keyword" class="input search-input" type="text" placeholder="搜索素材名称…" />
      </div>
      <!-- 类型筛选 + 排序 -->
      <div class="kind-row">
        <button class="kind-chip" :class="{ active: kindFilter === null }" @click="kindFilter = null">全部</button>
        <button
          v-for="k in kindOptions"
          :key="k.id"
          class="kind-chip"
          :class="{ active: kindFilter === k.id }"
          :disabled="k.count === 0"
          @click="kindFilter = kindFilter === k.id ? null : k.id"
        >
          {{ k.label }} <em class="font-data">{{ k.count }}</em>
        </button>
        <span class="sort-wrap">
          <AppIcon name="split" :size="11" class="sort-icon" />
          <select v-model="sort" class="sort-select font-data">
            <option v-for="s in SORTS" :key="s.id" :value="s.id">{{ s.label }}</option>
          </select>
        </span>
      </div>
      <!-- 素材集筛选 -->
      <div class="col-row">
        <button class="col-chip" :class="{ active: activeCollection === null }" @click="activeCollection = null">
          全部素材集
        </button>
        <button
          v-for="c in collections"
          :key="c.id"
          class="col-chip"
          :class="{ active: activeCollection === c.id }"
          @click="activeCollection = activeCollection === c.id ? null : c.id"
        >
          {{ c.name }} <em class="font-data">{{ collectionStats(c.id).count }}</em>
        </button>
      </div>
    </div>

    <!-- 素材列表 -->
    <div class="lib-list">
      <div v-if="total === 0" class="lib-empty">
        <AppIcon name="search" :size="24" />
        <span>没有匹配的素材</span>
        <em class="font-data">NO MATCHING ASSET</em>
      </div>

      <div
        v-for="a in paged"
        :key="a.id"
        class="asset-row"
        :class="{ selected: selectedIds.has(a.id), missing: a.status === 'missing' }"
        @click="toggle(a.id)"
      >
        <span class="row-check">
          <AppIcon v-if="selectedIds.has(a.id)" name="check" :size="12" />
        </span>
        <span class="row-thumb" :style="{ background: a.hue }">
          <img v-if="a.thumb" :src="a.thumb" class="row-thumb-img" alt="" @error="$event.target.style.display = 'none'" />
          <AppIcon v-else :name="ASSET_KINDS[a.kind]?.icon || 'video'" :size="15" />
        </span>
        <span class="row-info">
          <span class="row-name ellipsis">{{ a.name }}</span>
          <span class="row-meta font-data ellipsis">{{ a.meta }}</span>
        </span>
        <span class="row-right">
          <span v-if="a.status === 'missing'" class="row-missing" title="文件丢失，点击重新定位">
            <AppIcon name="warn" :size="12" />
          </span>
          <span v-else class="row-size font-data">{{ fmtSize(a.size) }}</span>
          <span v-if="a.refCount > 0" class="row-ref font-data" :title="`被 ${a.refCount} 处引用`">
            ×{{ a.refCount }}
          </span>
          <button class="row-del" title="删除素材" @click.stop="askDelete(a)">
            <AppIcon name="trash" :size="12" />
          </button>
        </span>
      </div>
    </div>

    <!-- 分页 -->
    <div class="lib-pager">
      <PagerBar
        :total="total"
        :page="page"
        :page-count="pageCount"
        :page-size="pageSize"
        unit="项素材"
        @update:page="page = $event"
        @update:page-size="pageSize = $event"
      />
    </div>

    <!-- 底部操作：多选与批量删除（嵌入模式额外提供「添加到项目」） -->
    <div class="lib-foot">
      <button class="lib-selectall" @click="togglePageAll">
        {{ pageAllSelected ? '取消本页全选' : '全选本页' }}
      </button>
      <button v-if="selectedIds.size > 0" class="lib-clear" @click="clearSelection">清空选择</button>
      <span class="lib-count font-data">{{ selectedIds.size }} 已选</span>
      <button v-if="selectedIds.size > 0" class="lib-del" @click="askDeleteSelected">
        <AppIcon name="trash" :size="12" /> 删除选中
      </button>
      <button
        v-if="mode === 'embedded' && importable"
        class="btn btn-primary btn-sm"
        :disabled="selectedIds.size === 0"
        @click="importSelected"
      >
        <AppIcon name="plus" :size="14" /> 添加到项目
      </button>
    </div>

    <ConfirmDialog
      :visible="!!pendingDelete"
      title="确认删除素材"
      :message="deleteMessage"
      confirm-text="删除文件"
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
.lib { display: flex; flex-direction: column; min-height: 0; height: 100%; background: var(--surface-panel); }
.lib.page { border-radius: var(--radius-lg); border: 1px solid var(--border-color); overflow: hidden; }

.lib-head { padding: 10px; border-bottom: 1px solid var(--border-color); flex: 0 0 auto; }
.lib-head-row { display: flex; align-items: center; justify-content: space-between; margin-bottom: 8px; }
.lib-title { display: flex; align-items: center; gap: 6px; font-size: 12px; font-weight: 700; color: var(--text-strong); }
.lib-title em { font-size: 9px; color: var(--text-muted); font-style: normal; font-weight: 400; }

.search-row { position: relative; margin-bottom: 8px; }
.search-icon { position: absolute; left: 8px; top: 50%; transform: translateY(-50%); color: var(--text-muted); display: grid; place-items: center; }
.search-input { padding: 6px 8px 6px 27px; font-size: 11px; }

.kind-row, .col-row { display: flex; flex-wrap: wrap; gap: 4px; align-items: center; }
.col-row { margin-top: 5px; }
.kind-chip, .col-chip {
  padding: 3px 8px; border-radius: 999px; font-size: 10px;
  background: var(--surface-panel-2); border: 1px solid var(--border-color); color: var(--text-muted);
  transition: all var(--transition); white-space: nowrap;
}
.kind-chip:hover:not(:disabled), .col-chip:hover { border-color: var(--color-indicator); }
.kind-chip.active, .col-chip.active { background: var(--color-selected); color: #fff; border-color: var(--color-selected); }
.kind-chip em, .col-chip em { font-style: normal; opacity: .7; margin-left: 2px; }
.kind-chip:disabled { opacity: .35; cursor: not-allowed; }

/* 排序：靠右，不参与 chip 换行挤压 */
.sort-wrap { display: inline-flex; align-items: center; gap: 3px; margin-left: auto; color: var(--text-muted); }
.sort-icon { flex: 0 0 auto; }
.sort-select {
  border: 1px solid var(--border-color); border-radius: 999px;
  background: var(--surface-panel-2); color: var(--text-muted);
  font-size: 10px; padding: 2px 4px; outline: none; cursor: pointer;
}
.sort-select:focus { border-color: var(--color-selected); }

.lib-list { flex: 1; overflow-y: auto; min-height: 0; padding: 6px; }
.lib-empty { display: flex; flex-direction: column; align-items: center; gap: 6px; padding: 30px 12px; color: var(--text-muted); font-size: 11px; }
.lib-empty em { font-size: 8px; opacity: .6; font-style: normal; }

.asset-row { display: flex; align-items: center; gap: 7px; padding: 6px; border-radius: 6px; cursor: pointer; transition: background var(--transition); }
.asset-row:hover { background: var(--surface-hover); }
.asset-row.selected { background: var(--surface-active); }
.asset-row.missing { opacity: .62; }
.row-check { width: 15px; height: 15px; border-radius: 4px; border: 1.5px solid var(--border-strong); flex: 0 0 auto; display: grid; place-items: center; color: #fff; }
.asset-row.selected .row-check { background: var(--color-selected); border-color: var(--color-selected); }
.row-thumb { width: 30px; height: 26px; border-radius: 4px; flex: 0 0 auto; display: grid; place-items: center; color: #fff; opacity: .9; overflow: hidden; position: relative; }
.row-thumb-img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
.row-info { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px; }
.row-name { font-size: 11px; color: var(--text-strong); }
.row-meta { font-size: 9px; color: var(--text-muted); }
.row-right { display: flex; align-items: center; gap: 5px; flex: 0 0 auto; }
.row-size { font-size: 9px; color: var(--text-muted); }
.row-ref { font-size: 9px; color: var(--color-primary); background: color-mix(in srgb, var(--color-primary) 12%, transparent); padding: 1px 5px; border-radius: 999px; }
.row-missing { color: var(--color-badge); display: grid; place-items: center; cursor: pointer; }
.row-del {
  width: 20px; height: 20px; border-radius: 4px; flex: 0 0 auto;
  display: grid; place-items: center; color: var(--text-muted);
  opacity: 0; transition: all var(--transition);
}
.asset-row:hover .row-del, .row-del:focus-visible { opacity: .85; }
.row-del:hover { opacity: 1; background: color-mix(in srgb, var(--color-danger) 14%, transparent); color: var(--color-danger); }
.lib-del {
  display: inline-flex; align-items: center; gap: 4px;
  font-size: 10px; color: var(--color-danger); font-weight: 600;
  padding: 4px 7px; border-radius: 5px; transition: background var(--transition);
}
.lib-del:hover { background: color-mix(in srgb, var(--color-danger) 12%, transparent); }
.delete-error { margin-top: 10px; font-size: 11px; color: var(--color-danger); }

.lib-pager { flex: 0 0 auto; padding: 2px 10px; }
.lib-foot { flex: 0 0 auto; display: flex; align-items: center; gap: 8px; padding: 8px 10px; border-top: 1px solid var(--border-color); background: var(--surface-panel-2); }
.lib-selectall { font-size: 10px; color: var(--color-selected); font-weight: 600; }
.lib-clear { font-size: 10px; color: var(--text-muted); }
.lib-clear:hover { color: var(--text-base); text-decoration: underline; }
.lib-count { font-size: 10px; color: var(--text-muted); margin-left: auto; }
.btn:disabled { opacity: .45; cursor: not-allowed; }
.icon-btn { width: 24px; height: 24px; border-radius: 5px; display: grid; place-items: center; color: var(--text-muted); font-size: 12px; }
.icon-btn:hover { background: var(--surface-hover); color: var(--color-danger); }
</style>
