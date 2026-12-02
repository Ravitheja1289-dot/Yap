import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import path from 'path';

// https://vitejs.dev/config/
export default defineConfig({
  plugins: [react()],
  resolve: {
    alias: {
      '@': path.resolve(__dirname, './src'),
    },
  },
  // Prevent Vite from obscuring Rust compile errors
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    host: false,
  },
  envPrefix: ['VITE_', 'TAURI_ENV_*'],
  build: {
    // Modern target for WebView2 on Windows 10/11
    target: process.env.TAURI_ENV_PLATFORM === 'windows' ? 'chrome105' : 'es2020',
    // Produce clean source maps in debug builds
    sourcemap: !!process.env.TAURI_ENV_DEBUG,
    minify: !process.env.TAURI_ENV_DEBUG ? 'esbuild' : false,
    outDir: 'dist',
    rollupOptions: {
      output: {
        /**
         * Split large third-party runtime dependencies into deterministic vendor chunks
         * so cold-start #widget WebView parses minimal code and browser/WebView2 caches
         * stay warm across incremental app updates.
         */
        manualChunks(id: string) {
          const normalized = id.replace(/\\/g, '/');
          if (!normalized.includes('/node_modules/')) {
            return undefined;
          }
          if (
            normalized.includes('/node_modules/react/') ||
            normalized.includes('/node_modules/react-dom/') ||
            normalized.includes('/node_modules/scheduler/')
          ) {
            return 'vendor-react';
          }
          if (normalized.includes('/node_modules/lucide-react/')) {
            return 'vendor-icons';
          }
          if (normalized.includes('/node_modules/@tauri-apps/')) {
            return 'vendor-tauri';
          }
          return undefined;
        },
      },
    },
  },
});
