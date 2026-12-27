<script setup>
import AppIcon from '../AppIcon.vue'
import PagerBar from '../PagerBar.vue'

const props = defineProps({
  recordings: { type: Array, required: true },
  selectedIds: { type: Set, required: true },
  collections: { type: Array, required: true },
  total: { type: Number, required: true },
  page: { type: Number, required: true },
  pageCount: { type: Number, required: true },
  pageSize: { type: Number, required: true },
})
const emit = defineEmits([
  'toggle',
  'create',
  'delete',
  'update:page',
  'update:pageSize',
  'import-from-disk',
])

function collectionName(id) {
  return props.collections.find((c) => c.id === id)?.name || '未归档'
}
</script>

<template>
  <div class="list-content">
    <div v-if="total === 0" class="empty">
      <AppIcon name="record" :size="26" />
      <span>还没有可导入的录制</span>
      <em class="font-data">NO RECORDING AVAILABLE</em>
    </div>
    <div
      v-for="r in recordings"
      :key="r.id"
      class="row"
      :class="{ processing: r.status === 'processing', selected: selectedIds.has(r.id) }"
    >
      <span
        class="row-check"
        :class="{ on: selectedIds.has(r.id) }"
        title="选择录制"
        @click="emit('toggle', r.id)"
      >
        <AppIcon v-if="selectedIds.has(r.id)" name="check" :size="12" />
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
          @click="emit('create', r)"
        >创建项目</button>
        <button
          class="row-del"
          title="删除录制"
          :disabled="r.status === 'processing'"
          @click.stop="emit('delete', r)"
        >
          <AppIcon name="trash" :size="14" />
        </button>
      </span>
    </div>

    <PagerBar
      :total="total"
      :page="page"
      :page-count="pageCount"
      :page-size="pageSize"
      unit="个录制"
      @update:page="emit('update:page', $event)"
      @update:page-size="emit('update:pageSize', $event)"
    />

    <div class="foot-action">
      <button class="btn btn-ghost btn-sm" @click="emit('import-from-disk')">
        <AppIcon name="video" :size="15" /> 从磁盘导入录制…
      </button>
      <span class="foot-note font-data">AssetService::import_asset</span>
    </div>
  </div>
</template>

<style scoped>
.list-content { display: flex; flex-direction: column; gap: 6px; }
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

.empty {
  display: flex; flex-direction: column; align-items: center; gap: 6px;
  padding: 44px 12px; color: var(--text-muted); font-size: 12px;
}
.empty em { font-size: 9px; opacity: .6; font-style: normal; }

.foot-action {
  display: flex; align-items: center; justify-content: space-between; gap: 12px;
  margin-top: 14px; padding-top: 14px; border-top: 1px solid var(--border-color);
  flex-wrap: wrap;
}
.foot-note { font-size: 9px; color: var(--text-muted); }
</style>
