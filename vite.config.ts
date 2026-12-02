import { resolve } from 'node:path'
import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import UnoCSS from 'unocss/vite'

// Tauri 开发服务器固定端口，便于与 Rust 端通信对齐
const host = process.env.TAURI_DEV_HOST

export default defineConfig({
  plugins: [
    vue(),
    UnoCSS(),
  ],
  resolve: {
    alias: {
      '@': resolve(__dirname, 'src'),
    },
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: 'ws',
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 忽略监听 Rust 目录与本地数据目录，提升热更新性能
      ignored: ['**/src-tauri/**', '**/data/**'],
    },
  },
})
