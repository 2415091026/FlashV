import { createApp } from 'vue'
import { createPinia } from 'pinia'
import 'virtual:uno.css'
import '@/styles/main.css'
import App from './App.vue'

// 初始化 Vue 3 应用实例与状态管理
const bootstrap = (): void => {
  const app = createApp(App)
  app.use(createPinia())
  app.mount('#app')
}

bootstrap()
