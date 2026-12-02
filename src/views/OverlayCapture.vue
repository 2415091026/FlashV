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
const bgImgRef = ref<HTMLImageElement | null>(null)
const magnifierCanvasRef = ref<HTMLCanvasElement | null>(null)

// 离屏像素缓存画布，用于零延迟实时读取鼠标下精确 RGB 色值
let offscreenCanvas: HTMLCanvasElement | null = null
let offscreenCtx: CanvasRenderingContext2D | null = null
const pixelCanvasReady = ref<boolean>(false)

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
const hoveredHex = ref<string>('#000000')
const hoveredRgb = ref<string>('rgb(0, 0, 0)')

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

// 背景定格图加载完成后绘制到离屏 Canvas，供像素级吸色与放大镜实时读取
const handleImageLoaded = (): void => {
  const img = bgImgRef.value
  if (!img || !img.naturalWidth || !img.naturalHeight) return

  if (!offscreenCanvas) {
    offscreenCanvas = document.createElement('canvas')
  }
  offscreenCanvas.width = img.naturalWidth
  offscreenCanvas.height = img.naturalHeight
  offscreenCtx = offscreenCanvas.getContext('2d', { willReadFrequently: true })
  if (offscreenCtx) {
    offscreenCtx.drawImage(img, 0, 0)
    pixelCanvasReady.value = true
  }
}

// 将字节转为两位大写十六进制
const toHexByte = (n: number): string => n.toString(16).padStart(2, '0').toUpperCase()

// 实时采样鼠标指针下的精确像素并绘制 11×11 放大镜网格
const updateColorSampler = (clientX: number, clientY: number): void => {
  if (!pixelCanvasReady.value || !offscreenCtx || !offscreenCanvas) return

  const { scaleX, scaleY } = getScale()
  const px = Math.min(offscreenCanvas.width - 1, Math.max(0, Math.round(clientX * scaleX)))
  const py = Math.min(offscreenCanvas.height - 1, Math.max(0, Math.round(clientY * scaleY)))

  const data = offscreenCtx.getImageData(px, py, 1, 1).data
  const [r, g, b] = [data[0], data[1], data[2]]
  hoveredHex.value = `#${toHexByte(r)}${toHexByte(g)}${toHexByte(b)}`
  hoveredRgb.value = `rgb(${r}, ${g}, ${b})`

  // 绘制 11×11 局部像素放大镜
  const magCanvas = magnifierCanvasRef.value
  if (!magCanvas) return
  const magCtx = magCanvas.getContext('2d')
  if (!magCtx) return

  const sampleSize = 11
  const half = Math.floor(sampleSize / 2)
  const cellSize = magCanvas.width / sampleSize

  magCtx.imageSmoothingEnabled = false
  magCtx.fillStyle = '#090b10'
  magCtx.fillRect(0, 0, magCanvas.width, magCanvas.height)
  magCtx.drawImage(
    offscreenCanvas,
    px - half,
    py - half,
    sampleSize,
    sampleSize,
    0,
    0,
    magCanvas.width,
    magCanvas.height
  )

  // 绘制细微像素网格线与中心取色准星
  magCtx.strokeStyle = 'rgba(255, 255, 255, 0.14)'
  magCtx.lineWidth = 1
  for (let i = 1; i < sampleSize; i++) {
    const pos = Math.round(i * cellSize) + 0.5
    magCtx.beginPath()
    magCtx.moveTo(pos, 0)
    magCtx.lineTo(pos, magCanvas.height)
    magCtx.stroke()
    magCtx.beginPath()
    magCtx.moveTo(0, pos)
    magCtx.lineTo(magCanvas.width, pos)
    magCtx.stroke()
  }

  // 高亮中心像素格
  const centerPos = half * cellSize
  magCtx.strokeStyle = '#38bdf8'
  magCtx.lineWidth = 2
  magCtx.strokeRect(centerPos, centerPos, cellSize, cellSize)
}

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
  pointerVisible.value = false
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

// 鼠标移动：拉框时更新选区，未拉框时实时驱动放大镜吸色器
const handleMouseMove = (event: MouseEvent): void => {
  pointerVisible.value = true
  pointerX.value = event.clientX
  pointerY.value = event.clientY

  if (isSelecting.value) {
    currentX.value = event.clientX
    currentY.value = event.clientY
  } else {
    updateColorSampler(event.clientX, event.clientY)
  }
}

// 松开左键触发后端离线识别并自动写入剪贴板（按住 Shift 松手可临时强制合并段落换行）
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

  if (!isSelecting.value && pixelCanvasReady.value && event.code === 'KeyC') {
    event.preventDefault()
    const colorText = event.shiftKey ? hoveredRgb.value : hoveredHex.value
    const hexPreview = hoveredHex.value
    pointerVisible.value = false
    try {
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
    pixelCanvasReady.value = false
    pointerVisible.value = false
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
      ref="bgImgRef"
      v-if="bgImageUrl"
      :src="bgImageUrl"
      alt="屏幕定格画面"
      draggable="false"
      class="absolute inset-0 w-full h-full object-fill pointer-events-none"
      @load="handleImageLoaded"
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
      v-if="!isSelecting && pointerVisible && pixelCanvasReady"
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
            :style="{ backgroundColor: hoveredHex }"
          />
          <span class="text-11px font-mono font-semibold text-zinc-100">{{ hoveredHex }}</span>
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
