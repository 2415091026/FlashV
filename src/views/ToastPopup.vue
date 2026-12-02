<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

interface ToastPayload {
  success: boolean
  title: string
  preview: string
  durationMs?: number
  url?: string | null
  colorHex?: string | null
}

// 默认停留时长与渐出过渡时长（毫秒）
const DEFAULT_STAY_MS = 3200
const FADE_OUT_MS = 360

const success = ref<boolean>(true)
const title = ref<string>('FlashV 已就绪')
const preview = ref<string>('-')
const detectedUrl = ref<string | null>(null)
const colorHex = ref<string | null>(null)
// 控制卡片渐入渐出状态
const isVisible = ref<boolean>(false)
// 进度条剩余比例（1 -> 0），与实际消失倒计时共用同一数据源
const progressRatio = ref<number>(1)
// 鼠标悬停时原地冻结倒计时
const isHovered = ref<boolean>(false)

let totalDurationMs = DEFAULT_STAY_MS
let remainingMs = DEFAULT_STAY_MS
let lastFrameTime = 0
let rafId: number | null = null
let hideWindowTimer: ReturnType<typeof setTimeout> | null = null
let unlistenToast: UnlistenFn | null = null

// 停止所有动画帧与隐藏定时器
const stopClock = (): void => {
  if (rafId !== null) {
    cancelAnimationFrame(rafId)
    rafId = null
  }
  if (hideWindowTimer) {
    clearTimeout(hideWindowTimer)
    hideWindowTimer = null
  }
}

// 触发平滑渐出动画，待动画完全播完后再隐藏底层窗口
const startFadeOut = (): void => {
  stopClock()
  isVisible.value = false
  hideWindowTimer = setTimeout(async () => {
    await invoke('hide_toast')
  }, FADE_OUT_MS + 20)
}

// 点击“打开链接”按钮直达默认浏览器并关闭提示
const handleOpenUrl = async (): Promise<void> => {
  const target = detectedUrl.value
  if (!target) return
  try {
    await invoke('open_external_url', { url: target })
  } catch (error) {
    console.error('打开外部链接失败:', error)
  } finally {
    startFadeOut()
  }
}

// 单一数据源驱动：60fps 精确扣减剩余时间并同步进度条，归零瞬间平滑渐出
const tickCountdown = (now: number): void => {
  if (lastFrameTime === 0) {
    lastFrameTime = now
  }

  const delta = now - lastFrameTime
  lastFrameTime = now

  if (!isHovered.value) {
    remainingMs = Math.max(0, remainingMs - delta)
    progressRatio.value = totalDurationMs > 0 ? remainingMs / totalDurationMs : 0
  }

  if (remainingMs <= 0) {
    progressRatio.value = 0
    startFadeOut()
    return
  }

  rafId = requestAnimationFrame(tickCountdown)
}

const handleMouseEnter = (): void => {
  isHovered.value = true
}

const handleMouseLeave = (): void => {
  isHovered.value = false
  lastFrameTime = performance.now()
}

onMounted(async () => {
  unlistenToast = await listen<ToastPayload>('toast-show', (event) => {
    stopClock()
    isHovered.value = false

    success.value = event.payload.success
    title.value = event.payload.title || '-'
    preview.value = event.payload.preview?.trim() || '-'
    detectedUrl.value = event.payload.url || null
    colorHex.value = event.payload.colorHex || null

    totalDurationMs = Math.max(1000, event.payload.durationMs || DEFAULT_STAY_MS)
    remainingMs = totalDurationMs
    progressRatio.value = 1
    lastFrameTime = 0

    isVisible.value = false
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        isVisible.value = true
        lastFrameTime = performance.now()
        rafId = requestAnimationFrame(tickCountdown)
      })
    })
  })
})

onBeforeUnmount(() => {
  stopClock()
  if (unlistenToast) {
    unlistenToast()
    unlistenToast = null
  }
})
</script>

<template>
  <div
    class="w-screen h-screen flex items-center justify-center p-5 box-border select-none"
    @click="startFadeOut"
  >
    <div
      class="toast-card relative w-full px-4 py-3.5 rounded-2xl overflow-hidden flex items-center gap-3.5 cursor-pointer"
      :class="[
        isVisible ? 'toast-visible' : 'toast-hidden',
        success ? 'toast-theme-success' : 'toast-theme-error',
      ]"
      @mouseenter="handleMouseEnter"
      @mouseleave="handleMouseLeave"
    >
      <!-- 左侧徽章：吸色模式展示真实颜色块，常规模式展示发光状态图标 -->
      <div
        v-if="colorHex"
        class="w-10 h-10 rounded-xl shrink-0 ring-2 ring-white/25 shadow-md"
        :style="{ backgroundColor: colorHex }"
      />
      <div
        v-else
        class="w-10 h-10 rounded-xl flex items-center justify-center shrink-0"
        :class="
          success
            ? 'bg-emerald-400/15 text-emerald-300 ring-1 ring-emerald-400/35 shadow-[0_0_16px_rgba(52,211,153,0.22)]'
            : 'bg-rose-400/15 text-rose-300 ring-1 ring-rose-400/35 shadow-[0_0_16px_rgba(251,113,133,0.22)]'
        "
      >
        <svg
          v-if="success"
          class="w-5 h-5"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2.5"
          stroke-linecap="round"
          stroke-linejoin="round"
        >
          <path d="M20 6L9 17l-5-5" />
        </svg>
        <svg
          v-else
          class="w-5 h-5"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2.4"
          stroke-linecap="round"
          stroke-linejoin="round"
        >
          <circle cx="12" cy="12" r="9" />
          <path d="M12 8v4m0 4h.01" />
        </svg>
      </div>

      <!-- 右侧标题、直达链接按钮与两行文本预览 -->
      <div class="flex-1 min-w-0">
        <div class="flex items-center justify-between gap-2">
          <span class="text-13px font-semibold tracking-wide text-white truncate">
            {{ title }}
          </span>

          <!-- 检测到网址时展示一键直达浏览器按钮 -->
          <button
            v-if="detectedUrl"
            type="button"
            class="px-2 py-0.5 text-11px font-medium rounded-md bg-sky-500/25 hover:bg-sky-500/40 text-sky-300 border border-sky-400/40 transition-colors cursor-pointer shrink-0"
            @click.stop="handleOpenUrl"
          >
            打开链接 ↗
          </button>
          <span
            v-else-if="success"
            class="text-10px font-mono px-1.5 py-0.5 rounded-md bg-white/10 text-zinc-300 border border-white/10 shrink-0"
          >
            Ctrl + V
          </span>
        </div>

        <p class="mt-1.5 mb-0 text-xs leading-snug text-zinc-300/90 line-clamp-2 break-all">
          {{ preview }}
        </p>
      </div>

      <!-- 底部流光倒计时进度条 -->
      <div class="absolute left-0 right-0 bottom-0 h-2px bg-white/6">
        <div
          class="h-full origin-left will-change-transform"
          :class="success ? 'bg-gradient-to-r from-emerald-400 to-sky-400' : 'bg-rose-400'"
          :style="{ transform: `scaleX(${progressRatio})` }"
        />
      </div>
    </div>
  </div>
</template>

<style scoped>
.toast-card {
  background: linear-gradient(145deg, rgba(28, 32, 43, 0.94), rgba(16, 18, 25, 0.97));
  backdrop-filter: blur(20px);
  box-shadow:
    0 10px 22px rgba(0, 0, 0, 0.36),
    inset 0 1px 0 rgba(255, 255, 255, 0.14);
  transition:
    opacity 340ms cubic-bezier(0.22, 1, 0.36, 1),
    transform 340ms cubic-bezier(0.22, 1, 0.36, 1);
  will-change: opacity, transform;
}

.toast-theme-success {
  border: 1px solid rgba(52, 211, 153, 0.32);
}

.toast-theme-error {
  border: 1px solid rgba(251, 113, 133, 0.38);
}

.toast-visible {
  opacity: 1;
  transform: translateY(0) scale(1);
}

.toast-hidden {
  opacity: 0;
  transform: translateY(12px) scale(0.94);
}
</style>
