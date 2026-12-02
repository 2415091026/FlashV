<script setup lang="ts">
import { computed } from 'vue'
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'
import OverlayCapture from '@/views/OverlayCapture.vue'
import ToastPopup from '@/views/ToastPopup.vue'
import SettingsView from '@/views/SettingsView.vue'

// 按当前 Tauri 窗口标签挂载对应独立视图
const windowLabel = computed<string>(() => {
  if (typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window) {
    return getCurrentWebviewWindow().label
  }
  return 'settings'
})
</script>

<template>
  <ToastPopup v-if="windowLabel === 'toast'" />
  <SettingsView v-else-if="windowLabel === 'settings'" />
  <OverlayCapture v-else />
</template>
