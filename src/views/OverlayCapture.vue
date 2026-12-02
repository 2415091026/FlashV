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

interface SamplePatchPayload {
  hex: string
  rgb: string
  size: number
  pixels: number[]
}

// 定格背景图 URL 与物理分辨率
const bgImageUrl = ref<string>('')
const captureWidth = ref<number>(0)
const captureHeight = ref<number>(0)
const magnifierCanvasRef = ref<HTMLCanvasElement | null>(null)

// 框选起止点（CSS 逻辑坐标）
const isSelecting = ref<boolean>(false)
const startX = ref<number>(0)
const startY = ref<number>(0)
const currentX = ref<number>(0)
const currentY = ref<number>(0)

// 鼠标实时悬停位置与吸色器状态
const pointerVisible = ref<boolean>(false)
const pointerX = ref<number>(0)
const pointerY = ref<number>(0)
const hoveredHex = ref<string>('')
const hoveredRgb = ref<string>('')

// 后端采样并发节流控制，保证高速移动鼠标时不堆积 IPC 请求
let samplingInFlight = false
let pendingSamplePoint: { x: number; y: number } | null = null
let unlistenCapture: UnlistenFn | null = null

// 计算当前选区矩形（CSS 像素）
const selectionRect = computed(() => {
  const left = Math.min(startX.value, currentX.value)
  const top = Math.min(startY.value, currentY.value)
  const width = Math.abs(currentX.value - startX.value)
  const height = Math.abs(currentY.value - startY.value)
  return { left, top, width, height }
})

// 计算 CSS 坐标到物理像素的缩放比例
const getScale = (): { scaleX: number; scaleY: number } => {
  const scaleX =
    window.innerWidth > 0 && captureWidth.value > 0
      ? captureWidth.value / window.innerWidth
      : window.devicePixelRatio || 1
  const scaleY =
    window.innerHeight > 0 && captureHeight.value > 0
      ? captureHeight.value / window.innerHeight
      : window.devicePixelRatio || 1
  return { scaleX, scaleY }
}

// 将前端鼠标 CSS 坐标换算为后端原始截屏的物理像素坐标
const toPhysicalPoint = (clientX: number, clientY: number): { x: number; y: number } => {
  const { scaleX, scaleY } = getScale()
  const maxX = Math.max(0, captureWidth.value - 1)
  const maxY = Math.max(0, captureHeight.value - 1)
  return {
    x: Math.min(maxX, Math.max(0, Math.round(clientX * scaleX))),
    y: Math.min(maxY, Math.max(0, Math.round(clientY * scaleY))),
  }
}

// 计算物理像素选区坐标（兼容任意系统高 DPI 缩放）
const physicalRect = computed(() => {
  const { scaleX, scaleY } = getScale()
  return {
    x: Math.max(0, Math.round(selectionRect.value.left * scaleX)),
    y: Math.max(0, Math.round(selectionRect.value.top * scaleY)),
    width: Math.round(selectionRect.value.width * scaleX),
    height: Math.round(selectionRect.value.height * scaleY),
  }
})

// 计算放大镜跟随位置，自动防屏幕右/下边缘溢出
const magnifierStyle = computed(() => {
  const boxW = 148
  const boxH = 166
  const offset = 20
  const left =
    pointerX.value + offset + boxW > window.innerWidth
      ? Math.max(8, pointerX.value - boxW - offset)
      : pointerX.value + offset
  const top =
    pointerY.value + offset + boxH > window.innerHeight
      ? Math.max(8, pointerY.value - boxH - offset)
      : pointerY.value + offset
  return { left: `${left}px`, top: `${top}px` }
})

// 将后端返回的真实 11×11 RGB 像素块绘制到放大镜画布
const renderMagnifierPatch = (patch: SamplePatchPayload): void => {
  const magCanvas = magnifierCanvasRef.value
  if (!magCanvas) return
  const ctx = magCanvas.getContext('2d')
  if (!ctx) return

  const gridSize = patch.size
  const cellW = magCanvas.width / gridSize
  const cellH = magCanvas.height / gridSize
  const pixels = patch.pixels

  for (let row = 0; row < gridSize; row++) {
    for (let col = 0; col < gridSize; col++) {
      const idx = (row * gridSize + col) * 3
      const r = pixels[idx] ?? 0
      const g = pixels[idx + 1] ?? 0
      const b = pixels[idx + 2] ?? 0
      ctx.fillStyle = `rgb(${r}, ${g}, ${b})`
      ctx.fillRect(
        Math.floor(col * cellW),
        Math.floor(row * cellH),
        Math.ceil(cellW),
        Math.ceil(cellH)
      )
    }
  }

  // 绘制细微像素网格线
  ctx.strokeStyle = 'rgba(255, 255, 255, 0.14)'
  ctx.lineWidth = 1
  for (let i = 1; i < gridSize; i++) {
    const px = Math.round(i * cellW) + 0.5
    const py = Math.round(i * cellH) + 0.5
    ctx.beginPath()
    ctx.moveTo(px, 0)
    ctx.lineTo(px, magCanvas.height)
    ctx.stroke()
    ctx.beginPath()
    ctx.moveTo(0, py)
    ctx.lineTo(magCanvas.width, py)
    ctx.stroke()
  }

  // 高亮中心目标像素框
  const center = Math.floor(gridSize / 2)
  ctx.strokeStyle = '#38bdf8'
  ctx.lineWidth = 2
  ctx.strokeRect(center * cellW, center * cellH, cellW, cellH)
}

// 节流请求 Rust 后端直接采样真实物理像素（零跨域限制、微秒级响应）
const requestColorSample = async (clientX: number, clientY: number): Promise<void> => {
  if (captureWidth.value <= 0 || captureHeight.value <= 0) return

  if (samplingInFlight) {
    pendingSamplePoint = { x: clientX, y: clientY }
    return
  }

  samplingInFlight = true
  try {
    const { x, y } = toPhysicalPoint(clientX, clientY)
    const patch = await invoke<SamplePatchPayload>('sample_screen_patch', {
      x,
      y,
      radius: 5,
    })
    hoveredHex.value = patch.hex
    hoveredRgb.value = patch.rgb
    renderMagnifierPatch(patch)
  } catch {
    // 窗口已收起或画面释放时静默忽略
  } finally {
    samplingInFlight = false
    if (pendingSamplePoint && !isSelecting.value && pointerVisible.value) {
      const next = pendingSamplePoint
      pendingSamplePoint = null
      requestColorSample(next.x, next.y)
    } else {
      pendingSamplePoint = null
    }
  }
}

const resetSelection = (): void => {
  isSelecting.value = false
  startX.value = 0
  startY.value = 0
  currentX.value = 0
  currentY.value = 0
}

const handleCancel = async (): Promise<void> => {
  resetSelection()
  pointerVisible.value = false
  pendingSamplePoint = null
  await invoke('cancel_capture')
}

const handleMouseDown = (event: MouseEvent): void => {
  if (event.button === 2) {
    event.preventDefault()
    handleCancel()
    return
  }
  if (event.button !== 0) return

  isSelecting.value = true
  pendingSamplePoint = null
  startX.value = event.clientX
  startY.value = event.clientY
  currentX.value = event.clientX
  currentY.value = event.clientY
}

const handleMouseMove = (event: MouseEvent): void => {
  pointerVisible.value = true
  pointerX.value = event.clientX
  pointerY.value = event.clientY

  if (isSelecting.value) {
    currentX.value = event.clientX
    currentY.value = event.clientY
  } else {
    requestColorSample(event.clientX, event.clientY)
  }
}

const handleMouseUp = async (event: MouseEvent): Promise<void> => {
  if (!isSelecting.value || event.button !== 0) return
  currentX.value = event.clientX
  currentY.value = event.clientY

  const { x, y, width, height } = physicalRect.value
  const mergeLines = event.shiftKey
  resetSelection()
  pointerVisible.value = false

  if (width < 8 || height < 8) {
    await invoke('cancel_capture')
    return
  }

  try {
    await invoke<string>('recognize_and_copy', { x, y, width, height, mergeLines })
  } catch (error) {
    console.error('识别与复制失败:', error)
  }
}

// 键盘快捷键：Esc 取消；未拉框时按 C 复制 #HEX 色值（Shift+C 复制 RGB）
const handleKeydown = async (event: KeyboardEvent): Promise<void> => {
  if (event.key === 'Escape') {
    event.preventDefault()
    await handleCancel()
    return
  }

  if (!isSelecting.value && event.code === 'KeyC') {
    event.preventDefault()
    try {
      // 实时向后端确认鼠标当前精确色值，确保 100% 准确
      const { x, y } = toPhysicalPoint(pointerX.value, pointerY.value)
      const patch = await invoke<SamplePatchPayload>('sample_screen_patch', {
        x,
        y,
        radius: 1,
      })
      const colorText = event.shiftKey ? patch.rgb : patch.hex
      const hexPreview = patch.hex
      pointerVisible.value = false
      await invoke('copy_color_hex', { colorText, hexPreview })
    } catch (error) {
      console.error('复制色值失败:', error)
    }
  }
}

onMounted(async () => {
  window.addEventListener('keydown', handleKeydown)
  unlistenCapture = await listen<CaptureReadyPayload>('capture-ready', (event) => {
    const payload = event.payload
    resetSelection()
    pointerVisible.value = false
    hoveredHex.value = ''
    hoveredRgb.value = ''
    pendingSamplePoint = null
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
      class="absolute inset-0 bg-black/38 pointer-events-none"
    />

    <!-- 拖拽中的高亮选区框 -->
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
      <div
        class="absolute -top-6 left-0 px-1.5 py-0.5 text-11px font-mono rounded bg-zinc-900/90 text-sky-300 border border-sky-400/40 whitespace-nowrap"
      >
        {{ physicalRect.width }} × {{ physicalRect.height }}
      </div>
    </div>

    <!-- 鼠标跟随式像素放大镜与实时吸色器（未拉框时显示） -->
    <div
      v-if="!isSelecting && pointerVisible"
      class="fixed z-20 w-36 rounded-xl bg-zinc-900/95 border border-white/15 shadow-2xl overflow-hidden pointer-events-none"
      :style="magnifierStyle"
    >
      <canvas
        ref="magnifierCanvasRef"
        width="132"
        height="110"
        class="w-full h-24 block border-b border-white/10"
      />
      <div class="px-2.5 py-1.5 space-y-1">
        <div class="flex items-center gap-1.5">
          <span
            class="inline-block w-3.5 h-3.5 rounded border border-white/25 shrink-0"
            :style="{ backgroundColor: hoveredHex || 'transparent' }"
          />
          <span class="text-11px font-mono font-semibold text-zinc-100">{{ hoveredHex || '-' }}</span>
        </div>
        <div class="text-10px text-zinc-400">
          按 <span class="text-sky-300 font-mono">C</span> 复制色值 · <span class="text-sky-300 font-mono">Shift+C</span> RGB
        </div>
      </div>
    </div>

    <!-- 顶部操作提示胶囊 -->
    <div
      v-if="!isSelecting"
      class="fixed top-5 left-1/2 -translate-x-1/2 px-4 py-1.5 rounded-full bg-zinc-900/90 text-zinc-100 text-xs border border-white/15 shadow-xl pointer-events-none flex items-center gap-2"
    >
      <span class="inline-block w-2 h-2 rounded-full bg-sky-400" />
      <span>拉框复制文字/二维码（按住 Shift 合并换行）· 按 C 吸色 · 右键或 Esc 取消</span>
    </div>
  </div>
</template>
