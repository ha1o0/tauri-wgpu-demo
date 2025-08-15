<script setup lang="ts">
import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
// FIX: 导入 tauri 的 webview 模块
import { WebviewWindow } from '@tauri-apps/api/webviewWindow';
import { onUnmounted } from 'vue';

// 用于停止渲染循环
let animationFrameId: number | null = null;

async function openWindow() {
  const label = `wgpu-window-${Date.now()}`;

  const webview = new WebviewWindow(label, {
    url: '/renderer.html', // 仍然使用空白透明页面
    title: 'WGPU Render Window',
    width: 800,
    height: 600,
    transparent: true,
  });

  webview.once('tauri://created', async () => {
    console.log(`Window '${label}' created.`);
    try {
      // 1. 显式调用后端进行初始化
      await invoke('init_renderer', { label });
      console.log(`Renderer for '${label}' initialized successfully.`);

      // 2. 启动渲染循环
      function renderLoop() {
        invoke('render_frame', { label });
        animationFrameId = requestAnimationFrame(renderLoop);
      }
      renderLoop();

    } catch (e) {
      console.error(`Failed to initialize or render for window '${label}':`, e);
    }
  });

  webview.once('tauri://error', (e) => {
    console.error('Failed to create window:', e);
  });
}

// 在组件卸载时确保停止渲染循环，避免内存泄漏
onUnmounted(() => {
  if (animationFrameId) {
    cancelAnimationFrame(animationFrameId);
  }
});


// async function openWindow() {
//   // 创建一个带唯一标签的窗口
//   const label = `window-${Date.now()}`;

//   // FIX: 直接在前端创建窗口
//   const webview = new WebviewWindow(label, {
//     url: '/', // 使用根路径，Tauri 会加载 index.html
//     title: 'WGPU Render Window',
//     width: 800,
//     height: 600,
//   });

//   // 窗口创建后，后端会通过 on_window_event 自动为其附加渲染器
//   webview.once('tauri://created', function () {
//     console.log(`Webview window '${label}' created successfully.`);
//   });
//   webview.once('tauri://error', function (e) {
//     console.error(`Failed to create webview window:`, e);
//   });
// }

// function openWindow() {
//   const label = `wgpu-window-${Date.now()}`;
//   new WebviewWindow(label, {
//     url: '/renderer.html',
//     title: 'WGPU Render Window',
//     width: 800,
//     height: 600,
//     transparent: true,
//     decorations: true,
//   });
// }
const greetMsg = ref("");
const name = ref("");

async function greet() {
  // Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
  greetMsg.value = await invoke("greet", { name: name.value });
}

// function openWindow() {
//   invoke("open_native_window");
// }
</script>

<template>
  <main class="container">
    <h1>Welcome to Tauri + Vue</h1>

    <div class="row">
      <a href="https://vite.dev" target="_blank">
        <img src="/vite.svg" class="logo vite" alt="Vite logo" />
      </a>
      <a href="https://tauri.app" target="_blank">
        <img src="/tauri.svg" class="logo tauri" alt="Tauri logo" />
      </a>
      <a href="https://vuejs.org/" target="_blank">
        <img src="./assets/vue.svg" class="logo vue" alt="Vue logo" />
      </a>
    </div>
    <p>Click on the Tauri, Vite, and Vue logos to learn more.</p>

    <form class="row" @submit.prevent="greet">
      <input id="greet-input" v-model="name" placeholder="Enter a name..." />
      <button type="submit">Greet</button>
    </form>
    <p>{{ greetMsg }}</p>
    <div>
      <button @click="openWindow">打开渲染窗口</button>
    </div>
  </main>
</template>

<style scoped>
.logo.vite:hover {
  filter: drop-shadow(0 0 2em #747bff);
}

.logo.vue:hover {
  filter: drop-shadow(0 0 2em #249b73);
}

</style>
<style>
:root {
  font-family: Inter, Avenir, Helvetica, Arial, sans-serif;
  font-size: 16px;
  line-height: 24px;
  font-weight: 400;

  color: #0f0f0f;
  background-color: #f6f6f6;

  font-synthesis: none;
  text-rendering: optimizeLegibility;
  -webkit-font-smoothing: antialiased;
  -moz-osx-font-smoothing: grayscale;
  -webkit-text-size-adjust: 100%;
}

.container {
  margin: 0;
  padding-top: 10vh;
  display: flex;
  flex-direction: column;
  justify-content: center;
  text-align: center;
}

.logo {
  height: 6em;
  padding: 1.5em;
  will-change: filter;
  transition: 0.75s;
}

.logo.tauri:hover {
  filter: drop-shadow(0 0 2em #24c8db);
}

.row {
  display: flex;
  justify-content: center;
}

a {
  font-weight: 500;
  color: #646cff;
  text-decoration: inherit;
}

a:hover {
  color: #535bf2;
}

h1 {
  text-align: center;
}

input,
button {
  border-radius: 8px;
  border: 1px solid transparent;
  padding: 0.6em 1.2em;
  font-size: 1em;
  font-weight: 500;
  font-family: inherit;
  color: #0f0f0f;
  background-color: #ffffff;
  transition: border-color 0.25s;
  box-shadow: 0 2px 2px rgba(0, 0, 0, 0.2);
}

button {
  cursor: pointer;
}

button:hover {
  border-color: #396cd8;
}
button:active {
  border-color: #396cd8;
  background-color: #e8e8e8;
}

input,
button {
  outline: none;
}

#greet-input {
  margin-right: 5px;
}

@media (prefers-color-scheme: dark) {
  :root {
    color: #f6f6f6;
    background-color: #2f2f2f;
  }

  a:hover {
    color: #24c8db;
  }

  input,
  button {
    color: #ffffff;
    background-color: #0f0f0f98;
  }
  button:active {
    background-color: #0f0f0f69;
  }
}

</style>
