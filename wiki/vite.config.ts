import { fileURLToPath } from 'node:url';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

const repo = fileURLToPath(new URL('..', import.meta.url));

export default defineConfig({
  plugins: [react()],
  // The unit file and the AI's measurements are read from the repository, not copied.
  resolve: { alias: { '@repo': repo.replace(/\/$/, '') } },
  server: { fs: { allow: [repo] } },
});
