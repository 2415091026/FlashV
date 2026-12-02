<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { convertFileSrc, invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

interface CaptureReadyPayload {
  imagePath: string
  width: number
  height: number
  timestamp: number
}

// 定格背景图 URL 与物理分辨率
const bgImageUrl = ref<string>('')
const captureWidth = ref<number>(0)
const captureHeight = ref<number>(0)

// 框选起止点（CSS 逻辑坐标）
const isSelecting = ref<boolean>(false)
const startX = ref<number>(0)
const startY = ref<number>(0)
const currentX = ref<number>(0)
const currentY = ref<number>(0)

let unlistenCapture: UnlistenFn | null = null

// 计算当前选区矩形（CSS 像素）
const selectionRect = computed(() => {
  const left = Math.min(startX.value, currentX.value)
  const top = Math.min(startY.value, currentY.value)
  const width = Math.abs(currentX.value - startX.value)
  const height = Math.abs(currentY.value - startY.value)
  return { left, top, width, height }
})

// 计算物理像素选区坐标（兼容 125% / 150% / 200% 系统高 DPI 缩放）
const physicalRect = computed(() => {
  const scaleX = window.innerWidth > 0 && captureWidth.value > 0
    ? captureWidth.value / window.innerWidth
    : window.devicePixelRatio || 1
  const scaleY = window.innerHeight > 0 && captureHeight.value > 0
    ? captureHeight.value / window.innerHeight
    : window.devicePixelRatio || 1

  return {
    x: Math.max(0, Math.round(selectionRect.value.left * scaleX)),
    y: Math.max(0, Math.round(selectionRect.value.top * scaleY)),
    width: Math.round(selectionRect.value.width * scaleX),
    height: Math.round(selectionRect.value.height * scaleY),
  }
})

// 重置框选状态
const resetSelection = (): void => {
  isSelecting.value = false
  startX.value = 0
  startY.value = 0
  currentX.value = 0
  currentY.value = 0
}

// 取消本次框选并隐藏遮罩
const handleCancel = async (): Promise<void> => {
  resetSelection()
  await invoke('cancel_capture')
}

// 鼠标左键按下开始拉框
const handleMouseDown = (event: MouseEvent): void => {
  if (event.button === 2) {
    event.preventDefault()
    handleCancel()
    return
  }
  if (event.button !== 0) return

  isSelecting.value = true
  startX.value = event.clientX
  startY.value = event.clientY
  currentX.value = event.clientX
  currentY.value = event.clientY
}

// 拖拽更新选区
const handleMouseMove = (event: MouseEvent): void => {
  if (!isSelecting.value) return
  currentX.value = event.clientX
  currentY.value = event.clientY
}

// 松开左键触发后端离线 OCR 并自动写入剪贴板
const handleMouseUp = async (event: MouseEvent): Promise<void> => {
  if (!isSelecting.value || event.button !== 0) return
  currentX.value = event.clientX
  currentY.value = event.clientY

  const { x, y, width, height } = physicalRect.value
  resetSelection()

  // 忽略误点造成的极小拖选
  if (width < 8 || height < 8) {
    await invoke('cancel_capture')
    return
  }

  try {
    await invoke<string>('recognize_and_copy', { x, y, width, height })
  } catch (error) {
    console.error('OCR 识别与复制失败:', error)
  }
}

// 按 Esc 随时退出框选
const handleKeydown = (event: KeyboardEvent): void => {
  if (event.key === 'Escape') {
    event.preventDefault()
    handleCancel()
  }
}

onMounted(async () => {
  window.addEventListener('keydown', handleKeydown)
  unlistenCapture = await listen<CaptureReadyPayload>('capture-ready', (event) => {
    const payload = event.payload
    resetSelection()
    captureWidth.value = payload.width
    captureHeight.value = payload.height
    bgImageUrl.value = `${convertFileSrc(payload.imagePath)}?t=${payload.timestamp}`
  })
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', handleKeydown)
  if (unlistenCapture) {
    unlistenCapture()
    unlistenCapture = null
  }
})
</script>

<template>
  <div
    class="relative w-screen h-screen overflow-hidden cursor-crosshair select-none"
    @mousedown="handleMouseDown"
    @mousemove="handleMouseMove"
    @mouseup="handleMouseUp"
    @contextmenu.prevent="handleCancel"
  >
    <!-- 定格的屏幕原始背景图 -->
    <img
      v-if="bgImageUrl"
      :src="bgImageUrl"
      alt="屏幕定格画面"
      draggable="false"
      class="absolute inset-0 w-full h-full object-fill pointer-events-none"
    />

    <!-- 未开始拖拽时的全局柔和暗色遮罩 -->
    <div
      v-if="!isSelecting"
      class="absolute inset-0 bg-black/42 pointer-events-none"
    />

    <!-- 拖拽中的高亮选区框（内部透亮、外部自动压暗） -->
    <div
      v-if="isSelecting && selectionRect.width > 0 && selectionRect.height > 0"
      class="absolute border-2 border-sky-400 pointer-events-none box-border"
      :style="{
        left: `${selectionRect.left}px`,
        top: `${selectionRect.top}px`,
        width: `${selectionRect.width}px`,
        height: `${selectionRect.height}px`,
        boxShadow: '0 0 0 99999px rgba(0, 0, 0, 0.45)',
      }"
    >
      <!-- 实时物理像素尺寸角标 -->
      <div
        class="absolute -top-6 left-0 px-1.5 py-0.5 text-11px font-mono rounded bg-zinc-900/90 text-sky-300 border border-sky-400/40 whitespace-nowrap"
      >
        {{ physicalRect.width }} × {{ physicalRect.height }}
      </div>
    </div>

    <!-- 顶部操作提示胶囊 -->
    <div
      v-if="!isSelecting"
      class="fixed top-5 left-1/2 -translate-x-1/2 px-4 py-1.5 rounded-full bg-zinc-900/90 text-zinc-100 text-xs border border-white/15 shadow-xl pointer-events-none flex items-center gap-2"
    >
      <span class="inline-block w-2 h-2 rounded-full bg-sky-400" />
      <span>按住鼠标左键框选屏幕任意文字 · 松手自动复制 · 右键或 Esc 取消</span>
    </div>
  </div>
</template>
