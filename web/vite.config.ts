// L'interface de Strata Extract. `npm run dev` : avec strata-extract lancé à côté (EXTRACT, sinon
// http://127.0.0.1:8112). `npm run build` : dist/, embarqué dans le binaire strata-extract.
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

const extract = process.env.EXTRACT ?? 'http://127.0.0.1:8112';

export default defineConfig({
  plugins: [react()],
  resolve: { dedupe: ['react', 'react-dom', 'zustand', 'lucide-react'] },
  build: { assetsDir: 'assets' },
  server: { proxy: { '/api': { target: extract, ws: true } } },
});
