// Tests for the UI's logic (`npm test`). jsdom stands in for the browser where a module needs one (the console's
// sanitiser); the rest runs in plain Node.
import { defineConfig } from 'vitest/config';

export default defineConfig({
  test: {
    include: ['ui/src/**/*.test.ts'],
    environment: 'node',
  },
});
