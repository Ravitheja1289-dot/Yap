import test from 'node:test';
import assert from 'node:assert/strict';
import { execSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT_DIR = path.resolve(__dirname, '..');
const UI_DIR = path.join(ROOT_DIR, 'ui');

test('UI TypeScript typecheck (tsc --noEmit) passes with zero errors', () => {
  execSync('npm --prefix ui run typecheck', {
    cwd: ROOT_DIR,
    stdio: 'pipe',
    encoding: 'utf8',
  });
});

test('UI production build (tsc && vite build) succeeds and emits dist assets', () => {
  execSync('npm --prefix ui run build', {
    cwd: ROOT_DIR,
    stdio: 'pipe',
    encoding: 'utf8',
  });

  const distIndex = path.join(UI_DIR, 'dist', 'index.html');
  const distAssets = path.join(UI_DIR, 'dist', 'assets');

  assert.equal(fs.existsSync(distIndex), true, 'ui/dist/index.html must exist after build');
  assert.equal(fs.existsSync(distAssets), true, 'ui/dist/assets must exist after build');

  const assetFiles = fs.readdirSync(distAssets);
  assert.ok(
    assetFiles.some((f) => f.endsWith('.js')),
    'ui/dist/assets must contain compiled JS bundles'
  );
  assert.ok(
    assetFiles.some((f) => f.endsWith('.css')),
    'ui/dist/assets must contain compiled CSS bundles'
  );
});
