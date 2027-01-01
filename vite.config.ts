import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ["**/src-tauri/**", "**/target/**"] } },
  // WebView2 updates itself, so only recent engines matter.
  build: { target: "chrome120", assetsInlineLimit: 0 },
  test: { include: ["{src,shared,mobile}/**/*.test.ts"] },
});
