import { ref, computed, watch } from 'vue'

/**
 * 前端分页：把已经筛选/排序好的完整列表按页切片
 *
 * - 数据全部在本地内存中（磁盘扫描结果 + localStorage），因此采用前端分页，
 *   切换页码不触发任何后端请求
 * - 列表长度变化（删除、筛选）导致当前页越界时，自动回退到最后一页
 *
 * @param {import('vue').ComputedRef<Array>} source 已筛选排序后的完整列表
 * @param {{ pageSize?: number }} options 初始每页条数
 * @returns {{ page, pageSize, total, pageCount, paged, resetPage }}
 */
export function usePagedList(source, { pageSize: initialSize = 20 } = {}) {
  const page = ref(1)
  const pageSize = ref(initialSize)

  const total = computed(() => source.value.length)
  const pageCount = computed(() => Math.max(1, Math.ceil(total.value / pageSize.value)))
  const paged = computed(() => {
    const start = (page.value - 1) * pageSize.value
    return source.value.slice(start, start + pageSize.value)
  })

  watch([total, pageSize], () => {
    if (page.value > pageCount.value) page.value = pageCount.value
    if (page.value < 1) page.value = 1
  })

  /** 筛选条件变化时回到第一页 */
  function resetPage() {
    page.value = 1
  }

  return { page, pageSize, total, pageCount, paged, resetPage }
}
