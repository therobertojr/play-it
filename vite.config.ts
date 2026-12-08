import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Porta 1420: é a porta que o Tauri 2 espera por defeito (ver
// src-tauri/tauri.conf.json > build.devUrl).
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
  build: {
    target: "es2021",
  },
});
