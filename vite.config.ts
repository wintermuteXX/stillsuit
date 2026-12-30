import { fileURLToPath } from 'node:url';
import { defineConfig, type Plugin } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// A component's styles exist only once the component is compiled. The app's webview can ask for the styles first (from
// what it remembers of the last start); the Svelte plugin then hands out the source as CSS, and keeps doing so until
// the server ends: huge section titles, an empty room view. So the component is compiled first, always.
const componentBeforeStyles = (): Plugin => ({
  name: 'stillsuit:component-before-styles',
  apply: 'serve',
  configureServer(server) {
    server.middlewares.use((req, _res, next) => {
      const component = /^(\/.*\.svelte)\?(?:.*&)?svelte&type=style/.exec(req.url ?? '')?.[1];
      if (!component) return next();
      // An error in the component shows when the component itself is asked for.
      server.transformRequest(component).catch(() => null).then(() => next());
    });
  },
});

export default defineConfig({
  root: 'ui',
  plugins: [componentBeforeStyles(), svelte()],
  clearScreen: false,
  server: { port: 1430, strictPort: true, host: '127.0.0.1' },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    target: 'es2022',
    // No inlining: PixiJS loads small SVGs inlined as `data:image/svg+xml,…` as text, not as textures.
    assetsInlineLimit: 0,
    chunkSizeWarningLimit: 4000,
    rollupOptions: {
      input: {
        main: fileURLToPath(new URL('./ui/index.html', import.meta.url)),
        fishbowl: fileURLToPath(new URL('./ui/fishbowl.html', import.meta.url)),
      },
    },
  },
});
