import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

export default defineConfig({
  plugins: [react()],
  resolve: {
    tsconfigPaths: true,
  },
  server: {
    port: 1420,
    strictPort: true,
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    target: 'esnext',
    rolldownOptions: {
      output: {
        codeSplitting: {
          groups: [
            {
              name: 'vendor-react',
              test: /node_modules[\\/](react|react-dom|react-router(-dom)?)\//,
            },
            {
              name: 'vendor-heroui',
              test: /node_modules[\\/]@heroui\//,
            },
            {
              name: 'vendor-icons',
              test: /node_modules[\\/]react-icons\//,
            },
          ],
        },
      },
    },
  },
})
