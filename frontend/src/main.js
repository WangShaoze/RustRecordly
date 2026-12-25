import { createApp } from 'vue'
import App from './App.vue'
import RecorderBarApp from './RecorderBarApp.vue'
import './styles/themes.css'
import './styles/global.css'

// 同一个前端被两个 WebView 窗口加载：
// 主窗口走完整 App；recorder-bar 窗口只挂载悬浮控制条
const isBarWindow = window.location.hash === '#/recorder-bar'
// 桌面应用内不弹浏览器原生右键菜单（输入框保留，方便粘贴）
window.addEventListener('contextmenu', (event) => {
  const target = event.target
  const editable = target && target.closest && target.closest('input, textarea, [contenteditable="true"]')
  if (!editable) event.preventDefault()
})

createApp(isBarWindow ? RecorderBarApp : App).mount('#app')

// 启动画面由 index.html 内联渲染，界面挂载完成后淡出移除。
// 悬浮条窗口不需要启动画面，直接移除。
const splash = document.getElementById('boot-splash')
if (splash) {
  if (isBarWindow) {
    splash.remove()
  } else {
    // 等界面完成第一帧绘制再淡出，避免露出尚未渲染的空窗口
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        splash.classList.add('is-hiding')
        window.setTimeout(() => splash.remove(), 400)
      })
    })
  }
}
