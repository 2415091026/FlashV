import { defineConfig, presetUno } from 'unocss'

// UnoCSS 原子化样式配置
export default defineConfig({
  presets: [
    presetUno(),
  ],
  shortcuts: {
    'panel-glass': 'bg-zinc-900/88 text-zinc-100 border border-white/12 rounded-xl shadow-2xl backdrop-blur-xl',
    'card-item': 'px-3 py-2.5 rounded-lg border border-transparent transition-all duration-120 cursor-pointer select-none',
    'card-item-active': 'bg-blue-500/22 border-blue-400/45 shadow-sm',
    'kbd-badge': 'inline-flex items-center justify-center min-w-5 h-5 px-1.5 text-11px font-mono rounded bg-white/10 text-zinc-300 border border-white/10',
  },
})
