import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

// The phone page: a build of its own, so nothing of it is in the app's window
// and nothing of the app's window is on the phone. Served by phone.rs, whose
// rules allow files from its own address only, so nothing is put inline.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  publicDir: false,
  build: {
    target: "es2022",
    outDir: "dist/phone",
    emptyOutDir: true,
    assetsDir: "a",
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
    rollupOptions: { input: { phone: "phone.html" } },
  },
});
