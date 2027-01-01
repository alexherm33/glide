import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";

export default defineConfig({
  root: fileURLToPath(new URL(".", import.meta.url)),
  build: {
    outDir: "dist",
    emptyOutDir: true,
    target: ["safari15", "chrome100", "firefox100"],
    // The page's security policy does not allow inline resources.
    assetsInlineLimit: 0,
    modulePreload: false,
  },
});
