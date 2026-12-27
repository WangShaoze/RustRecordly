<script setup>
import AppIcon from './AppIcon.vue'

/**
 * 通用分页条
 * 用于项目库、素材库等长列表：显示总数、切换每页条数、上一页/下一页
 */
const props = defineProps({
  total: { type: Number, default: 0 },
  page: { type: Number, default: 1 },
  pageCount: { type: Number, default: 1 },
  pageSize: { type: Number, default: 20 },
  pageSizes: { type: Array, default: () => [10, 20, 50, 100] },
  unit: { type: String, default: '项' },
})
const emit = defineEmits(['update:page', 'update:pageSize'])

function go(p) {
  const target = Math.min(Math.max(1, p), props.pageCount)
  if (target !== props.page) emit('update:page', target)
}

function changeSize(e) {
  emit('update:pageSize', Number(e.target.value))
}
</script>

<template>
  <div class="pager">
    <span class="pager-total font-data">共 {{ total }} {{ unit }}</span>
    <span class="pager-size">
      每页
      <select class="pager-select font-data" :value="pageSize" @change="changeSize">
        <option v-for="s in pageSizes" :key="s" :value="s">{{ s }}</option>
      </select>
    </span>
    <div class="pager-nav">
      <button class="pg-btn" :disabled="page <= 1" title="上一页" @click="go(page - 1)">
        <AppIcon name="chevronRight" :size="12" class="pg-prev" />
      </button>
      <span class="pg-pos font-data">{{ page }} / {{ pageCount }}</span>
      <button class="pg-btn" :disabled="page >= pageCount" title="下一页" @click="go(page + 1)">
        <AppIcon name="chevronRight" :size="12" />
      </button>
    </div>
  </div>
</template>

<style scoped>
.pager {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
  padding: 6px 2px;
}
.pager-total { font-size: 10px; color: var(--text-muted); }
.pager-size { display: inline-flex; align-items: center; gap: 4px; font-size: 10px; color: var(--text-muted); }
.pager-select {
  padding: 2px 4px;
  border-radius: 4px;
  border: 1px solid var(--border-color);
  background: var(--surface-inset);
  color: var(--text-base);
  font-size: 10px;
  outline: none;
  cursor: pointer;
}
.pager-select:focus { border-color: var(--color-selected); }
.pager-nav { display: inline-flex; align-items: center; gap: 5px; margin-left: auto; }
.pg-btn {
  width: 22px; height: 22px; border-radius: 5px;
  display: grid; place-items: center;
  border: 1px solid var(--border-color);
  background: var(--surface-panel-2);
  color: var(--text-base);
  transition: all var(--transition);
}
.pg-btn:hover:not(:disabled) { border-color: var(--color-indicator); color: var(--color-selected); }
.pg-btn:disabled { opacity: .35; cursor: not-allowed; }
.pg-prev { transform: rotate(180deg); }
.pg-pos { font-size: 10px; color: var(--text-muted); min-width: 44px; text-align: center; }
</style>
