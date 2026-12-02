<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { convertFileSrc, invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

type ToastTheme = 'dark-glass' | 'light-frost' | 'cyber-neon' | 'warm-amber' | 'custom-image'

interface ToastPayload {
  success: boolean
  title: string
  preview: string
  durationMs?: number
  url?: string | null
  colorHex?: string | null
  theme?: ToastTheme
  bgImage?: string | null
  bgOverlay?: number
  textMode?: 'light' | 'dark'
  bgVersion?: number
}

const DEFAULT_STAY_MS = 3200
const FADE_OUT_MS = 360

const success = ref<boolean>(true)
const title = ref<string>('FlashV 已就绪')
const preview = ref<string>('-')
const detectedUrl = ref<string | null>(null)
const colorHex = ref<string | null>(null)

// 主题与自定义背景状态
const theme = ref<ToastTheme>('dark-glass')
const bgImageUrl = ref<string | null>(null)
const bgOverlay = ref<number>(48)
const textMode = ref<'light' | 'dark'>('light')

const isVisible = ref<boolean>(false)
const progressRatio = ref<number>(1)
const isHovered = ref<boolean>(false)

let totalDurationMs = DEFAULT_STAY_MS
let remainingMs = DEFAULT_STAY_MS
let lastFrameTime = 0
let rafId: number | null = null
let hideWindowTimer: ReturnType<typeof setTimeout> | null = null
let unlistenToast: UnlistenFn | null = null
let unlistenDismiss: UnlistenFn | null = null

// 是否真正激活自定义背景图模式（需选定 custom-image 且存在有效图片）
const isCustomImageActive = computed<boolean>(() => {
  return theme.value === 'custom-image' && Boolean(bgImageUrl.value)
})

// 判断当前文字应采用深色还是浅色方案
const useDarkText = computed<boolean>(() => {
  if (isCustomImageActive.value) {
    return textMode.value === 'dark'
  }
  return theme.value === 'light-frost'
})

// 卡片背景样式（支持自定义图片铺满）
const cardInlineStyle = computed<Record<string, string> | undefined>(() => {
  if (!isCustomImageActive.value || !bgImageUrl.value) return undefined
  return {
    backgroundImage: `url("${bgImageUrl.value}")`,
    backgroundSize: 'cover',
    backgroundPosition: 'center',
  }
})

// 自定义背景图上的文字保护蒙层样式
const overlayInlineStyle = computed<Record<string, string>>(() => {
  const alpha = Math.min(85, Math.max(0, bgOverlay.value)) / 100
  const baseRgb = useDarkText.value ? '255, 255, 255' : '12, 15, 22'
  return {
    backgroundColor: `rgba(${baseRgb}, ${alpha})`,
  }
})

// 各主题对应的进度条渐变色
const progressBarClass = computed<string>(() => {
  if (!success.value) return 'bg-rose-400'
  switch (theme.value) {
    case 'light-frost':
      return 'bg-gradient-to-r from-sky-500 to-blue-500'
    case 'cyber-neon':
      return 'bg-gradient-to-r from-fuchsia-500 via-purple-400 to-cyan-400'
    case 'warm-amber':
      return 'bg-gradient-to-r from-amber-400 to-orange-400'
    default:
      return 'bg-gradient-to-r from-emerald-400 to-sky-400'
  }
})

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

const startFadeOut = (): void => {
  stopClock()
  isVisible.value = false
  hideWindowTimer = setTimeout(async () => {
    await invoke('hide_toast')
  }, FADE_OUT_MS + 20)
}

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

// 窗口获得焦点时按 Esc 也可直接关闭提示框
const handleKeydown = (event: KeyboardEvent): void => {
  if (event.key === 'Escape' && isVisible.value) {
    event.preventDefault()
    startFadeOut()
  }
}

onMounted(async () => {
  window.addEventListener('keydown', handleKeydown)
  unlistenDismiss = await listen('toast-dismiss', () => {
    if (isVisible.value) {
      startFadeOut()
    } else {
      invoke('hide_toast')
    }
  })
  unlistenToast = await listen<ToastPayload>('toast-show', (event) => {
    stopClock()
    isHovered.value = false

    const p = event.payload
    success.value = p.success
    title.value = p.title || '-'
    preview.value = p.preview?.trim() || '-'
    detectedUrl.value = p.url || null
    colorHex.value = p.colorHex || null
    theme.value = p.theme || 'dark-glass'
    bgOverlay.value = p.bgOverlay ?? 48
    textMode.value = p.textMode || 'light'
    bgImageUrl.value = p.bgImage
      ? `${convertFileSrc(p.bgImage)}?v=${p.bgVersion || Date.now()}`
      : null

    totalDurationMs = Math.max(1000, p.durationMs || DEFAULT_STAY_MS)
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
  window.removeEventListener('keydown', handleKeydown)
  if (unlistenToast) {
    unlistenToast()
    unlistenToast = null
  }
  if (unlistenDismiss) {
    unlistenDismiss()
    unlistenDismiss = null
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
        !isCustomImageActive ? `theme-${theme}` : 'theme-custom-frame',
        !success ? 'toast-border-error' : '',
      ]"
      :style="cardInlineStyle"
      @mouseenter="handleMouseEnter"
      @mouseleave="handleMouseLeave"
    >
      <!-- 自定义背景图可读性保护蒙层 -->
      <div
        v-if="isCustomImageActive"
        class="absolute inset-0 pointer-events-none"
        :style="overlayInlineStyle"
      />

      <!-- 左侧徽章 -->
      <div
        v-if="colorHex"
        class="relative z-10 w-10 h-10 rounded-xl shrink-0 ring-2 ring-white/30 shadow-md"
        :style="{ backgroundColor: colorHex }"
      />
      <div
        v-else
        class="relative z-10 w-10 h-10 rounded-xl flex items-center justify-center shrink-0"
        :class="
          !success
            ? 'bg-rose-500/20 text-rose-400 ring-1 ring-rose-400/40'
            : useDarkText
              ? 'bg-sky-500/15 text-sky-600 ring-1 ring-sky-500/30'
              : theme === 'cyber-neon'
                ? 'bg-fuchsia-500/20 text-cyan-300 ring-1 ring-fuchsia-400/45 shadow-[0_0_16px_rgba(217,70,239,0.28)]'
                : theme === 'warm-amber'
                  ? 'bg-amber-400/18 text-amber-300 ring-1 ring-amber-400/40'
                  : 'bg-emerald-400/15 text-emerald-300 ring-1 ring-emerald-400/35 shadow-[0_0_16px_rgba(52,211,153,0.22)]'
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

      <!-- 右侧标题、直达按钮与两行文本预览 -->
      <div class="relative z-10 flex-1 min-w-0">
        <div class="flex items-center justify-between gap-2">
          <span
            class="text-13px font-semibold tracking-wide truncate"
            :class="useDarkText ? 'text-zinc-900' : 'text-white'"
          >
            {{ title }}
          </span>

          <button
            v-if="detectedUrl"
            type="button"
            class="px-2 py-0.5 text-11px font-medium rounded-md border transition-colors cursor-pointer shrink-0"
            :class="
              useDarkText
                ? 'bg-sky-500/15 hover:bg-sky-500/25 text-sky-700 border-sky-500/35'
                : 'bg-sky-500/25 hover:bg-sky-500/40 text-sky-200 border-sky-400/45'
            "
            @click.stop="handleOpenUrl"
          >
            打开链接 ↗
          </button>
          <span
            v-else-if="success"
            class="text-10px font-mono px-1.5 py-0.5 rounded-md border shrink-0"
            :class="
              useDarkText
                ? 'bg-black/6 text-zinc-600 border-black/10'
                : 'bg-white/10 text-zinc-200 border-white/12'
            "
          >
            Ctrl + V
          </span>
        </div>

        <p
          class="mt-1.5 mb-0 text-xs leading-snug line-clamp-2 break-all"
          :class="useDarkText ? 'text-zinc-700' : 'text-zinc-200/90'"
        >
          {{ preview }}
        </p>
      </div>

      <!-- 底部流光倒计时进度条 -->
      <div
        class="absolute left-0 right-0 bottom-0 h-2.5px z-10"
        :class="useDarkText ? 'bg-black/8' : 'bg-white/8'"
      >
        <div
          class="h-full origin-left will-change-transform"
          :class="progressBarClass"
          :style="{ transform: `scaleX(${progressRatio})` }"
        />
      </div>
    </div>
  </div>
</template>

<style scoped>
.toast-card {
  backdrop-filter: blur(20px);
  box-shadow: 0 10px 22px rgba(0, 0, 0, 0.34);
  transition:
    opacity 340ms cubic-bezier(0.22, 1, 0.36, 1),
    transform 340ms cubic-bezier(0.22, 1, 0.36, 1);
  will-change: opacity, transform;
}

/* 主题 1：深空极客（默认） */
.theme-dark-glass {
  background: linear-gradient(145deg, rgba(28, 32, 43, 0.94), rgba(16, 18, 25, 0.97));
  border: 1px solid rgba(52, 211, 153, 0.32);
  box-shadow:
    0 10px 22px rgba(0, 0, 0, 0.36),
    inset 0 1px 0 rgba(255, 255, 255, 0.14);
}

/* 主题 2：极简霜白 */
.theme-light-frost {
  background: linear-gradient(145deg, rgba(255, 255, 255, 0.95), rgba(241, 245, 249, 0.96));
  border: 1px solid rgba(15, 23, 42, 0.12);
  box-shadow:
    0 10px 24px rgba(15, 23, 42, 0.16),
    inset 0 1px 0 rgba(255, 255, 255, 0.9);
}

/* 主题 3：赛博霓虹 */
.theme-cyber-neon {
  background: linear-gradient(135deg, rgba(25, 14, 46, 0.95), rgba(12, 22, 40, 0.97));
  border: 1px solid rgba(217, 70, 239, 0.48);
  box-shadow:
    0 10px 24px rgba(217, 70, 239, 0.2),
    inset 0 1px 0 rgba(34, 211, 238, 0.25);
}

/* 主题 4：落日琥珀 */
.theme-warm-amber {
  background: linear-gradient(145deg, rgba(44, 29, 20, 0.95), rgba(26, 18, 14, 0.97));
  border: 1px solid rgba(251, 191, 36, 0.38);
  box-shadow:
    0 10px 22px rgba(0, 0, 0, 0.38),
    inset 0 1px 0 rgba(253, 224, 71, 0.16);
}

/* 主题 5：自定义背景图边框 */
.theme-custom-frame {
  border: 1px solid rgba(255, 255, 255, 0.26);
  box-shadow:
    0 10px 24px rgba(0, 0, 0, 0.4),
    inset 0 1px 0 rgba(255, 255, 255, 0.22);
}

.toast-border-error {
  border-color: rgba(251, 113, 133, 0.5) !important;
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
