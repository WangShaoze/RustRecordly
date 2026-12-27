import { ref, computed } from 'vue'
import { invoke } from '../../api'
import { sceneImages, sceneVideos, sceneColors } from './scenePresets.js'

const allSceneItems = [...sceneImages, ...sceneVideos, ...sceneColors]

async function saveBackgroundImage(file) {
  return invoke('save_annotation_image', {
    name: `bg_${Date.now()}_${file.name}`,
    dataUrl: await new Promise((resolve) => {
      const reader = new FileReader()
      reader.onload = () => resolve(reader.result)
      reader.readAsDataURL(file)
    }),
  }).catch(() => null)
}

async function addSceneUpload(file, kind, sources) {
  if (kind === 'image') {
    const saved = await saveBackgroundImage(file)
    if (saved) sources.bgImage.value = saved
    const item = {
      id: 'u' + Date.now(), kind: 'image', name: file.name,
      css: `url("${URL.createObjectURL(file)}") center/cover no-repeat`,
    }
    sources.sceneUploads.value.unshift(item)
    sources.sceneTab.value = 'image'
    sources.selectedScene.value = item.id
    return
  }
  const item = {
    id: 'v' + Date.now(), kind: 'video', name: file.name,
    css: 'linear-gradient(135deg,#141e30,#243b55)',
  }
  sources.sceneUploads.value.unshift(item)
  sources.sceneTab.value = 'video'
  sources.selectedScene.value = item.id
}

export function useSceneSources() {
  const sceneTab = ref('image')
  const sceneFileInput = ref(null)
  const sceneVideoInput = ref(null)
  const sceneUploads = ref([])
  const sceneCustomColors = ref([])
  const selectedScene = ref('i3')
  const bgImage = ref('')
  const sceneChoiceItems = computed(() => {
    if (sceneTab.value === 'video') return [...sceneUploads.value.filter((item) => item.kind === 'video'), ...sceneVideos]
    if (sceneTab.value === 'color') return [...sceneCustomColors.value, ...sceneColors]
    return [...sceneUploads.value.filter((item) => item.kind === 'image'), ...sceneImages]
  })
  const currentSceneItem = computed(() =>
    [...sceneUploads.value, ...sceneCustomColors.value, ...allSceneItems]
      .find((item) => item.id === selectedScene.value) || sceneImages[0])

  async function onSceneUpload(event, kind) {
    const file = event.target.files?.[0]
    if (file) await addSceneUpload(file, kind, { sceneTab, sceneUploads, selectedScene, bgImage })
    event.target.value = ''
  }

  return {
    sceneTab, sceneFileInput, sceneVideoInput, sceneUploads, sceneCustomColors,
    selectedScene, bgImage, sceneChoiceItems, currentSceneItem, onSceneUpload,
  }
}
