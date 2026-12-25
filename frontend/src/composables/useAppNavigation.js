import { ref, watch, onMounted, onBeforeUnmount } from 'vue'
import { initTheme } from '../stores/theme.js'

const VIEW_IDS = ['home', 'record', 'editor', 'library', 'open', 'settings']

function parseHash() {
  const raw = window.location.hash.replace(/^#\/?/, '')
  const [view, sub] = raw.split('/')
  return { view, sub: sub || '' }
}

function readInitialView() {
  const { view } = parseHash()
  // 启动固定落在首页：只有显式深链接（如 #/open/xxx）才落到指定视图
  return VIEW_IDS.includes(view) ? view : 'home'
}

export function useAppNavigation() {
  const currentView = ref(readInitialView())
  const currentSub = ref(parseHash().sub)
  const sidebarCollapsed = ref(localStorage.getItem('recordly:sidebar-collapsed') === '1')
  watch(sidebarCollapsed, (v) => {
    localStorage.setItem('recordly:sidebar-collapsed', v ? '1' : '0')
  })

  function toggleSidebar() {
    sidebarCollapsed.value = !sidebarCollapsed.value
  }

  function onKeydown(e) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'b') {
      e.preventDefault()
      toggleSidebar()
    }
  }

  watch([currentView, currentSub], ([v, sub]) => {
    const target = v === 'open' && sub ? `#/${v}/${sub}` : `#/${v}`
    if (window.location.hash !== target) {
      window.history.replaceState(null, '', target)
    }
  })

  onMounted(() => {
    initTheme()
    window.history.replaceState(null, '', `#/${currentView.value}`)
    window.addEventListener('hashchange', () => {
      const { view, sub } = parseHash()
      if (VIEW_IDS.includes(view)) {
        currentView.value = view
        currentSub.value = sub
      }
    })
    window.addEventListener('keydown', onKeydown)
  })

  onBeforeUnmount(() => window.removeEventListener('keydown', onKeydown))

  function onNavigateSub(payload) {
    currentView.value = payload.view
    currentSub.value = payload.sub || ''
  }

  function onNavigate(view) {
    currentView.value = view
    if (view !== 'open') currentSub.value = ''
  }

  return {
    currentView, currentSub, sidebarCollapsed, toggleSidebar, onNavigate, onNavigateSub,
  }
}
