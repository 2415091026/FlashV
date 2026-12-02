<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { convertFileSrc, invoke } from '@tauri-apps/api/core'

type OcrEngineType = 'paddle' | 'windows' | 'vlm'
type ToastThemeType = 'dark-glass' | 'light-frost' | 'cyber-neon' | 'warm-amber' | 'custom-image'

interface AppConfig {
  shortcut: string
  ocrEngine: OcrEngineType
  ocrLanguage: 'zh-Hans-CN' | 'en-US' | 'auto'
  cleanChineseSpaces: boolean
  enhanceSmallText: boolean
  mergeLineBreaks: boolean
  vlmBaseUrl: string
  vlmApiKey: string
  vlmModel: string
  toastPosition: 'center' | 'bottom-right' | 'none'
  toastDurationMs: number
  toastTheme: ToastThemeType
  toastBgImage: string
  toastBgOverlay: number
  toastTextMode: 'light' | 'dark'
}

const THEME_OPTIONS: Array<{
  value: ToastThemeType
  label: string
  swatch: string
}> = [
  { value: 'dark-glass', label: '深空极客', swatch: 'linear-gradient(135deg,#1c202b,#101219)' },
  { value: 'light-frost', label: '极简霜白', swatch: 'linear-gradient(135deg,#ffffff,#e2e8f0)' },
  { value: 'cyber-neon', label: '赛博霓虹', swatch: 'linear-gradient(135deg,#3b0764,#083344)' },
  { value: 'warm-amber', label: '落日琥珀', swatch: 'linear-gradient(135deg,#451a03,#291811)' },
  { value: 'custom-image', label: '自定义图片', swatch: 'linear-gradient(135deg,#0ea5e9,#10b981)' },
]

const config = ref<AppConfig>({
  shortcut: 'Alt+C',
  ocrEngine: 'paddle',
  ocrLanguage: 'zh-Hans-CN',
  cleanChineseSpaces: true,
  enhanceSmallText: true,
  mergeLineBreaks: false,
  vlmBaseUrl: 'https://dashscope.aliyuncs.com/compatible-mode/v1',
  vlmApiKey: '',
  vlmModel: 'qwen-vl-ocr-latest',
  toastPosition: 'center',
  toastDurationMs: 3200,
  toastTheme: 'dark-glass',
  toastBgImage: '',
  toastBgOverlay: 48,
  toastTextMode: 'light',
})

const autostartEnabled = ref<boolean>(false)
const paddleModelsReady = ref<boolean>(false)
const showApiKey = ref<boolean>(false)
const isRecordingShortcut = ref<boolean>(false)
const saving = ref<boolean>(false)
const uploadingBg = ref<boolean>(false)
const bgVersion = ref<number>(Date.now())
const fileInputRef = ref<HTMLInputElement | null>(null)
const statusMessage = ref<string>('')
const statusIsError = ref<boolean>(false)

// 自定义背景图缩略图 URL
const customBgPreviewUrl = computed<string | null>(() => {
  if (!config.value.toastBgImage) return null
  return `${convertFileSrc(config.value.toastBgImage)}?v=${bgVersion.value}`
})

const showStatus = (msg: string, isError = false): void => {
  statusMessage.value = msg
  statusIsError.value = isError
  setTimeout(() => {
    if (statusMessage.value === msg) {
      statusMessage.value = ''
    }
  }, 3200)
}

const loadAllSettings = async (): Promise<void> => {
  try {
    const [savedCfg, autoEnabled, modelsReady] = await Promise.all([
      invoke<AppConfig>('get_settings'),
      invoke<boolean>('get_autostart_enabled').catch(() => false),
      invoke<boolean>('get_paddle_models_status').catch(() => false),
    ])
    config.value = savedCfg
    autostartEnabled.value = autoEnabled
    paddleModelsReady.value = modelsReady
  } catch (error) {
    showStatus(`加载配置失败: ${String(error)}`, true)
  }
}

const handleToggleAutostart = async (): Promise<void> => {
  const next = !autostartEnabled.value
  try {
    autostartEnabled.value = await invoke<boolean>('set_autostart_enabled', { enabled: next })
    showStatus(autostartEnabled.value ? '已开启开机自动启动' : '已关闭开机自动启动')
  } catch (error) {
    showStatus(`设置开机自启失败: ${String(error)}`, true)
  }
}

const mapEventCodeToKey = (code: string): string | null => {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3)
  if (/^Digit[0-9]$/.test(code)) return code.slice(5)
  if (/^F([1-9]|1[0-2])$/.test(code)) return code
  if (code === 'Space') return 'Space'
  return null
}

const startRecordShortcut = (): void => {
  isRecordingShortcut.value = true
  statusMessage.value = ''
}

const handleRecordKeydown = (event: KeyboardEvent): void => {
  if (!isRecordingShortcut.value) return
  event.preventDefault()
  event.stopPropagation()

  if (event.key === 'Escape') {
    isRecordingShortcut.value = false
    return
  }

  if (['Control', 'Alt', 'Shift', 'Meta'].includes(event.key)) {
    return
  }

  const mainKey = mapEventCodeToKey(event.code)
  if (!mainKey) {
    showStatus('请使用字母、数字、F1~F12 或空格作为主按键', true)
    return
  }

  const parts: string[] = []
  if (event.ctrlKey) parts.push('Ctrl')
  if (event.altKey) parts.push('Alt')
  if (event.shiftKey) parts.push('Shift')

  if (parts.length === 0 && !mainKey.startsWith('F')) {
    showStatus('普通按键需搭配 Ctrl / Alt / Shift 组合使用', true)
    return
  }

  parts.push(mainKey)
  config.value.shortcut = parts.join('+')
  isRecordingShortcut.value = false
}

// 唤起原生文件选择器上传自定义提示背景图（支持静态图与 GIF 动图）
const triggerUploadBg = (): void => {
  fileInputRef.value?.click()
}

const handleBgFileChange = async (event: Event): Promise<void> => {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  input.value = ''
  if (!file) return

  if (file.size > 8 * 1024 * 1024) {
    showStatus('上传图片不能超过 8 MB', true)
    return
  }

  uploadingBg.value = true
  try {
    const buffer = await file.arrayBuffer()
    const bytes = Array.from(new Uint8Array(buffer))
    const savedPath = await invoke<string>('save_toast_bg_image', {
      fileName: file.name,
      bytes,
    })
    config.value.toastBgImage = savedPath
    config.value.toastTheme = 'custom-image'
    bgVersion.value = Date.now()
    showStatus('背景图片已上传，可点击“预览效果”查看')
  } catch (error) {
    showStatus(String(error), true)
  } finally {
    uploadingBg.value = false
  }
}

// 清除已上传的自定义背景图
const handleRemoveBg = async (): Promise<void> => {
  try {
    await invoke('remove_toast_bg_image')
    config.value.toastBgImage = ''
    showStatus('已清除自定义背景图')
  } catch (error) {
    showStatus(String(error), true)
  }
}

// 按当前表单草稿实时弹出真实 Toast 预览主题效果
const handlePreviewToast = async (): Promise<void> => {
  await invoke('preview_toast', { draftConfig: config.value })
}

const handleSave = async (): Promise<void> => {
  saving.value = true
  try {
    const saved = await invoke<AppConfig>('save_settings', {
      newConfig: config.value,
    })
    config.value = saved
    showStatus('偏好设置已保存并立即生效')
  } catch (error) {
    showStatus(String(error), true)
  } finally {
    saving.value = false
  }
}

const handleTestCapture = async (): Promise<void> => {
  await invoke('trigger_capture_now')
}

const handleOpenDataDir = async (): Promise<void> => {
  try {
    await invoke('open_data_dir')
  } catch (error) {
    showStatus(String(error), true)
  }
}

onMounted(() => {
  loadAllSettings()
})
</script>

<template>
  <main
    class="w-screen h-screen bg-[#12151e] text-zinc-100 flex flex-col overflow-hidden select-none"
    @keydown="handleRecordKeydown"
  >
    <!-- 顶部品牌概览 -->
    <header class="px-5 py-3.5 border-b border-white/8 flex items-center justify-between bg-[#161a25]">
      <div class="flex items-center gap-3">
        <div class="w-9 h-9 rounded-xl bg-sky-500/15 border border-sky-400/30 flex items-center justify-center text-sky-400 font-bold text-base">
          V
        </div>
        <div>
          <h1 class="m-0 text-sm font-semibold text-white tracking-wide">
            FlashV 秒取 · 偏好设置
          </h1>
          <p class="m-0 mt-0.5 text-11px text-zinc-400">
            屏幕任意位置多引擎取词复制工具 · v0.1.0
          </p>
        </div>
      </div>

      <button
        type="button"
        class="px-3 py-1.5 text-xs rounded-lg bg-sky-500/20 hover:bg-sky-500/30 text-sky-300 border border-sky-400/30 transition-colors cursor-pointer"
        @click="handleTestCapture"
      >
        立即测试取词
      </button>
    </header>

    <!-- 设置表单主体 -->
    <section class="flex-1 overflow-y-auto px-5 py-4 space-y-3.5">
      <!-- 分组 1：快捷键与常规 -->
      <div class="rounded-xl bg-white/4 border border-white/8 p-3.5 space-y-3">
        <div class="text-11px font-semibold uppercase tracking-wider text-zinc-400">
          常规与快捷键
        </div>

        <div class="flex items-center justify-between gap-4">
          <div>
            <div class="text-xs font-medium text-zinc-100">全局取词快捷键</div>
            <div class="text-11px text-zinc-500 mt-0.5">在任意软件界面按下即可定格框选复制</div>
          </div>
          <button
            type="button"
            class="min-w-32 px-3 py-1.5 text-xs font-mono rounded-lg border transition-all cursor-pointer"
            :class="
              isRecordingShortcut
                ? 'bg-sky-500/20 border-sky-400 text-sky-300 animate-pulse'
                : 'bg-black/35 border-white/12 text-zinc-200 hover:border-sky-400/50'
            "
            @click="startRecordShortcut"
          >
            {{ isRecordingShortcut ? '请按下组合键...' : config.shortcut }}
          </button>
        </div>

        <div class="h-px bg-white/6" />

        <div class="flex items-center justify-between gap-4">
          <div>
            <div class="text-xs font-medium text-zinc-100">开机自动启动</div>
            <div class="text-11px text-zinc-500 mt-0.5">开机后自动静默驻留系统托盘</div>
          </div>
          <button
            type="button"
            class="w-10 h-5.5 rounded-full p-0.5 transition-colors border-0 cursor-pointer flex items-center"
            :class="autostartEnabled ? 'bg-emerald-500 justify-end' : 'bg-zinc-700 justify-start'"
            @click="handleToggleAutostart"
          >
            <span class="w-4.5 h-4.5 rounded-full bg-white shadow-sm block" />
          </button>
        </div>
      </div>

      <!-- 分组 2：三引擎 OCR 选择与配置 -->
      <div class="rounded-xl bg-white/4 border border-white/8 p-3.5 space-y-3">
        <div class="flex items-center justify-between">
          <span class="text-11px font-semibold uppercase tracking-wider text-zinc-400">
            OCR 识别引擎
          </span>
          <span
            v-if="config.ocrEngine === 'paddle'"
            class="text-11px px-2 py-0.5 rounded-full"
            :class="
              paddleModelsReady
                ? 'bg-emerald-500/15 text-emerald-300'
                : 'bg-amber-500/15 text-amber-300'
            "
          >
            {{ paddleModelsReady ? 'PP-OCRv4 离线模型已就绪' : '未检测到本地模型（将自动回退系统引擎）' }}
          </span>
        </div>

        <div class="grid grid-cols-3 gap-2">
          <button
            v-for="opt in [
              { value: 'paddle', title: 'PaddleOCR', desc: '本地高精度 · 离线免费' },
              { value: 'windows', title: 'Windows 原生', desc: '系统自带 · 零内存' },
              { value: 'vlm', title: '云端视觉模型', desc: '语义纠错 · 需联网' },
            ]"
            :key="opt.value"
            type="button"
            class="px-2.5 py-2 rounded-lg border text-left transition-all cursor-pointer"
            :class="
              config.ocrEngine === opt.value
                ? 'bg-sky-500/20 border-sky-400/60 text-white'
                : 'bg-black/25 border-white/10 text-zinc-400 hover:text-zinc-200 hover:border-white/20'
            "
            @click="config.ocrEngine = opt.value as OcrEngineType"
          >
            <div class="text-xs font-semibold">{{ opt.title }}</div>
            <div class="text-10px opacity-75 mt-0.5">{{ opt.desc }}</div>
          </button>
        </div>

        <div
          v-if="config.ocrEngine === 'paddle'"
          class="text-11px text-zinc-400 bg-black/25 rounded-lg px-3 py-2 border border-white/6 leading-relaxed"
        >
          内置 PP-OCRv4 ONNX 离线推理模型，专为中文细体字（如微信小程序、网页表格、中英混排）优化，全程本地运行不上传隐私数据。
        </div>

        <template v-else-if="config.ocrEngine === 'windows'">
          <div class="flex items-center justify-between gap-4 pt-1">
            <div class="text-xs font-medium text-zinc-100">优先识别语言</div>
            <select
              v-model="config.ocrLanguage"
              class="px-2.5 py-1.5 text-xs rounded-lg bg-[#0d1017] text-zinc-200 border border-white/12 outline-none focus:border-sky-400/60"
            >
              <option value="zh-Hans-CN">简体中文（中英混排）</option>
              <option value="en-US">英文优先</option>
              <option value="auto">跟随系统默认</option>
            </select>
          </div>

          <div class="flex items-center justify-between gap-4">
            <div class="text-xs font-medium text-zinc-100">清除中文间多余空格</div>
            <button
              type="button"
              class="w-10 h-5.5 rounded-full p-0.5 transition-colors border-0 cursor-pointer flex items-center"
              :class="config.cleanChineseSpaces ? 'bg-sky-500 justify-end' : 'bg-zinc-700 justify-start'"
              @click="config.cleanChineseSpaces = !config.cleanChineseSpaces"
            >
              <span class="w-4.5 h-4.5 rounded-full bg-white shadow-sm block" />
            </button>
          </div>

          <div class="flex items-center justify-between gap-4">
            <div class="text-xs font-medium text-zinc-100">小字与低对比度多策略增强</div>
            <button
              type="button"
              class="w-10 h-5.5 rounded-full p-0.5 transition-colors border-0 cursor-pointer flex items-center"
              :class="config.enhanceSmallText ? 'bg-sky-500 justify-end' : 'bg-zinc-700 justify-start'"
              @click="config.enhanceSmallText = !config.enhanceSmallText"
            >
              <span class="w-4.5 h-4.5 rounded-full bg-white shadow-sm block" />
            </button>
          </div>
        </template>

        <div v-else class="space-y-2.5 pt-1">
          <div>
            <label class="block text-11px text-zinc-400 mb-1">接口地址（兼容 OpenAI / 百炼 / Ollama）</label>
            <input
              v-model="config.vlmBaseUrl"
              type="text"
              placeholder="https://dashscope.aliyuncs.com/compatible-mode/v1"
              class="w-full h-8 px-2.5 text-xs text-zinc-100 bg-black/35 border border-white/12 rounded-lg outline-none focus:border-sky-400/60 box-border select-text"
            />
          </div>

          <div class="grid grid-cols-2 gap-2.5">
            <div>
              <label class="block text-11px text-zinc-400 mb-1">模型名称</label>
              <input
                v-model="config.vlmModel"
                type="text"
                placeholder="qwen-vl-ocr-latest"
                class="w-full h-8 px-2.5 text-xs text-zinc-100 bg-black/35 border border-white/12 rounded-lg outline-none focus:border-sky-400/60 box-border select-text"
              />
            </div>

            <div>
              <label class="block text-11px text-zinc-400 mb-1">API Key</label>
              <div class="relative flex items-center">
                <input
                  v-model="config.vlmApiKey"
                  :type="showApiKey ? 'text' : 'password'"
                  placeholder="sk-..."
                  class="w-full h-8 pl-2.5 pr-10 text-xs text-zinc-100 bg-black/35 border border-white/12 rounded-lg outline-none focus:border-sky-400/60 box-border select-text"
                />
                <button
                  type="button"
                  class="absolute right-1.5 text-10px text-zinc-400 hover:text-zinc-200 bg-transparent border-0 cursor-pointer"
                  @click="showApiKey = !showApiKey"
                >
                  {{ showApiKey ? '隐藏' : '显示' }}
                </button>
              </div>
            </div>
          </div>
        </div>

        <div class="h-px bg-white/6" />

        <div class="flex items-center justify-between gap-4">
          <div>
            <div class="text-xs font-medium text-zinc-100">自动合并段落强制换行</div>
            <div class="text-11px text-zinc-500 mt-0.5">专治 PDF 分栏与小程序窄窗折行（未开时按住 Shift 松手亦可临时触发）</div>
          </div>
          <button
            type="button"
            class="w-10 h-5.5 rounded-full p-0.5 transition-colors border-0 cursor-pointer flex items-center shrink-0"
            :class="config.mergeLineBreaks ? 'bg-sky-500 justify-end' : 'bg-zinc-700 justify-start'"
            @click="config.mergeLineBreaks = !config.mergeLineBreaks"
          >
            <span class="w-4.5 h-4.5 rounded-full bg-white shadow-sm block" />
          </button>
        </div>
      </div>

      <!-- 分组 3：提示浮窗主题与外观定制 -->
      <div class="rounded-xl bg-white/4 border border-white/8 p-3.5 space-y-3">
        <div class="flex items-center justify-between">
          <span class="text-11px font-semibold uppercase tracking-wider text-zinc-400">
            提示弹窗主题与外观
          </span>
          <button
            type="button"
            class="px-2 py-0.5 text-11px rounded-md bg-sky-500/18 hover:bg-sky-500/30 text-sky-300 border border-sky-400/35 cursor-pointer transition-colors"
            @click="handlePreviewToast"
          >
            预览弹窗效果
          </button>
        </div>

        <!-- 5 套主题选择网格 -->
        <div class="grid grid-cols-5 gap-1.5">
          <button
            v-for="item in THEME_OPTIONS"
            :key="item.value"
            type="button"
            class="p-1.5 rounded-lg border flex flex-col items-center gap-1.5 transition-all cursor-pointer"
            :class="
              config.toastTheme === item.value
                ? 'bg-sky-500/20 border-sky-400/70 text-white'
                : 'bg-black/25 border-white/10 text-zinc-400 hover:text-zinc-200 hover:border-white/20'
            "
            @click="config.toastTheme = item.value"
          >
            <span
              class="w-full h-5 rounded border border-white/15 block"
              :style="{ background: item.swatch }"
            />
            <span class="text-10px leading-none whitespace-nowrap">{{ item.label }}</span>
          </button>
        </div>

        <!-- 自定义图片上传与文字可读性微调区 -->
        <div
          v-if="config.toastTheme === 'custom-image'"
          class="rounded-lg bg-black/30 border border-white/8 p-3 space-y-2.5"
        >
          <input
            ref="fileInputRef"
            type="file"
            accept="image/png,image/jpeg,image/webp,image/gif"
            class="hidden"
            @change="handleBgFileChange"
          />

          <div class="flex items-center justify-between gap-3">
            <div class="flex items-center gap-2.5 min-w-0">
              <div
                v-if="customBgPreviewUrl"
                class="w-14 h-9 rounded-md border border-white/15 bg-cover bg-center shrink-0"
                :style="{ backgroundImage: `url('${customBgPreviewUrl}')` }"
              />
              <div
                v-else
                class="w-14 h-9 rounded-md border border-dashed border-white/20 flex items-center justify-center text-10px text-zinc-500 shrink-0"
              >
                未上传
              </div>
              <div class="min-w-0">
                <div class="text-xs text-zinc-200">自定义背景图 / GIF 动图</div>
                <div class="text-10px text-zinc-500 mt-0.5">支持 PNG、JPG、WebP、GIF（≤ 8MB）</div>
              </div>
            </div>

            <div class="flex items-center gap-1.5 shrink-0">
              <button
                type="button"
                :disabled="uploadingBg"
                class="px-2.5 py-1 text-11px rounded-md bg-sky-500/25 hover:bg-sky-500/35 text-sky-200 border border-sky-400/40 cursor-pointer"
                @click="triggerUploadBg"
              >
                {{ uploadingBg ? '处理中...' : customBgPreviewUrl ? '更换图片' : '上传图片' }}
              </button>
              <button
                v-if="customBgPreviewUrl"
                type="button"
                class="px-2 py-1 text-11px rounded-md bg-white/8 hover:bg-rose-500/25 text-zinc-300 hover:text-rose-300 border-0 cursor-pointer"
                @click="handleRemoveBg"
              >
                清除
              </button>
            </div>
          </div>

          <div class="grid grid-cols-2 gap-3 pt-1">
            <div class="space-y-1">
              <div class="flex items-center justify-between text-11px">
                <span class="text-zinc-400">保护蒙层浓度</span>
                <span class="font-mono text-sky-300">{{ config.toastBgOverlay }}%</span>
              </div>
              <input
                v-model.number="config.toastBgOverlay"
                type="range"
                min="0"
                max="85"
                step="5"
                class="w-full accent-sky-400 cursor-pointer"
              />
            </div>

            <div class="flex flex-col justify-between">
              <span class="text-11px text-zinc-400">前景文字颜色</span>
              <div class="flex items-center gap-1.5 mt-1">
                <button
                  type="button"
                  class="flex-1 py-1 text-11px rounded border cursor-pointer"
                  :class="
                    config.toastTextMode === 'light'
                      ? 'bg-sky-500/25 border-sky-400/50 text-white'
                      : 'bg-black/30 border-white/10 text-zinc-400'
                  "
                  @click="config.toastTextMode = 'light'"
                >
                  浅色白字
                </button>
                <button
                  type="button"
                  class="flex-1 py-1 text-11px rounded border cursor-pointer"
                  :class="
                    config.toastTextMode === 'dark'
                      ? 'bg-sky-500/25 border-sky-400/50 text-white'
                      : 'bg-black/30 border-white/10 text-zinc-400'
                  "
                  @click="config.toastTextMode = 'dark'"
                >
                  深色黑字
                </button>
              </div>
            </div>
          </div>
        </div>

        <div class="h-px bg-white/6" />

        <div class="flex items-center justify-between gap-4">
          <div class="text-xs font-medium text-zinc-100">提示出现位置</div>
          <div class="flex items-center gap-1.5">
            <button
              v-for="opt in [
                { value: 'center', label: '屏幕正中' },
                { value: 'bottom-right', label: '右下角' },
                { value: 'none', label: '不提示' },
              ]"
              :key="opt.value"
              type="button"
              class="px-2.5 py-1 text-11px rounded-md border transition-colors cursor-pointer"
              :class="
                config.toastPosition === opt.value
                  ? 'bg-sky-500/25 border-sky-400/50 text-sky-300 font-medium'
                  : 'bg-black/25 border-white/10 text-zinc-400 hover:text-zinc-200'
              "
              @click="config.toastPosition = opt.value as AppConfig['toastPosition']"
            >
              {{ opt.label }}
            </button>
          </div>
        </div>

        <div class="space-y-1.5">
          <div class="flex items-center justify-between text-xs">
            <span class="font-medium text-zinc-100">提示停留时长</span>
            <span class="font-mono text-sky-300">{{ (config.toastDurationMs / 1000).toFixed(1) }} 秒</span>
          </div>
          <input
            v-model.number="config.toastDurationMs"
            type="range"
            min="1500"
            max="6000"
            step="100"
            class="w-full accent-sky-400 cursor-pointer"
          />
        </div>
      </div>
    </section>

    <!-- 底部保存与目录操作栏 -->
    <footer class="px-5 py-3 border-t border-white/8 bg-[#161a25] flex items-center justify-between gap-3">
      <div class="flex items-center gap-2 min-w-0">
        <button
          type="button"
          class="px-2.5 py-1.5 text-11px rounded-lg bg-white/6 hover:bg-white/10 text-zinc-300 border border-white/8 cursor-pointer shrink-0"
          @click="handleOpenDataDir"
        >
          打开配置目录
        </button>
        <span
          v-if="statusMessage"
          class="text-11px truncate"
          :class="statusIsError ? 'text-rose-400' : 'text-emerald-400'"
        >
          {{ statusMessage }}
        </span>
      </div>

      <button
        type="button"
        :disabled="saving"
        class="px-4 py-1.5 text-xs font-medium rounded-lg bg-sky-500 hover:bg-sky-400 disabled:opacity-50 text-zinc-950 border-0 transition-colors cursor-pointer shrink-0"
        @click="handleSave"
      >
        {{ saving ? '保存中...' : '保存并生效' }}
      </button>
    </footer>
  </main>
</template>
