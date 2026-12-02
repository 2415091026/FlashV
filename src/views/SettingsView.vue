<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'

type OcrEngineType = 'paddle' | 'windows' | 'vlm'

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
}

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
})

const autostartEnabled = ref<boolean>(false)
const paddleModelsReady = ref<boolean>(false)
const showApiKey = ref<boolean>(false)
const isRecordingShortcut = ref<boolean>(false)
const saving = ref<boolean>(false)
const statusMessage = ref<string>('')
const statusIsError = ref<boolean>(false)

// 展示临时操作反馈文案
const showStatus = (msg: string, isError = false): void => {
  statusMessage.value = msg
  statusIsError.value = isError
  setTimeout(() => {
    if (statusMessage.value === msg) {
      statusMessage.value = ''
    }
  }, 3200)
}

// 从后端加载真实持久化配置、开机自启状态与离线模型就绪状态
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

// 切换开机自启动
const handleToggleAutostart = async (): Promise<void> => {
  const next = !autostartEnabled.value
  try {
    autostartEnabled.value = await invoke<boolean>('set_autostart_enabled', { enabled: next })
    showStatus(autostartEnabled.value ? '已开启开机自动启动' : '已关闭开机自动启动')
  } catch (error) {
    showStatus(`设置开机自启失败: ${String(error)}`, true)
  }
}

// 将浏览器 KeyboardEvent.code 映射为 Tauri 全局快捷键标准按键名
const mapEventCodeToKey = (code: string): string | null => {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3)
  if (/^Digit[0-9]$/.test(code)) return code.slice(5)
  if (/^F([1-9]|1[0-2])$/.test(code)) return code
  if (code === 'Space') return 'Space'
  return null
}

// 开始录制全局快捷键
const startRecordShortcut = (): void => {
  isRecordingShortcut.value = true
  statusMessage.value = ''
}

// 监听按键组合完成录制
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

// 保存所有偏好设置并热更新快捷键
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

// 立即隐藏设置页并触发一次框选取词测试
const handleTestCapture = async (): Promise<void> => {
  await invoke('trigger_capture_now')
}

// 打开本地配置文件所在目录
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

        <!-- 三引擎分段切换 -->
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

        <!-- PaddleOCR 说明 -->
        <div
          v-if="config.ocrEngine === 'paddle'"
          class="text-11px text-zinc-400 bg-black/25 rounded-lg px-3 py-2 border border-white/6 leading-relaxed"
        >
          内置 PP-OCRv4 ONNX 离线推理模型，专为中文细体字（如微信小程序、网页表格、中英混排）优化，全程本地运行不上传隐私数据。
        </div>

        <!-- Windows 原生 OCR 专属参数 -->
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

        <!-- 云端视觉大模型专属参数 -->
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

      <!-- 分组 3：提示浮窗定制 -->
      <div class="rounded-xl bg-white/4 border border-white/8 p-3.5 space-y-3">
        <div class="text-11px font-semibold uppercase tracking-wider text-zinc-400">
          复制结果轻提示
        </div>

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

        <div class="h-px bg-white/6" />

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
