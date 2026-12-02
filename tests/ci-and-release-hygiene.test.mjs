import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT_DIR = path.resolve(__dirname, '..');

function readText(relPath) {
  return fs.readFileSync(path.join(ROOT_DIR, relPath), 'utf8');
}

test('GitHub release and CI workflows exist and validate UI before build', () => {
  const releaseYmlPath = path.join(ROOT_DIR, '.github/workflows/release.yml');
  const ciYmlPath = path.join(ROOT_DIR, '.github/workflows/ci.yml');

  assert.equal(fs.existsSync(releaseYmlPath), true, '.github/workflows/release.yml must exist');
  assert.equal(fs.existsSync(ciYmlPath), true, '.github/workflows/ci.yml must exist');

  const releaseYml = readText('.github/workflows/release.yml');
  assert.match(releaseYml, /tauri-apps\/tauri-action@v0/);
  assert.match(releaseYml, /TAURI_SIGNING_PRIVATE_KEY/);

  const ciYml = readText('.github/workflows/ci.yml');
  assert.match(ciYml, /npm --prefix ui run typecheck/);
  assert.match(ciYml, /npm --prefix ui run build/);
  assert.match(ciYml, /node --test/);
});

test('Pre-push git hook script exists to block broken commits from being pushed', () => {
  const hookPath = path.join(ROOT_DIR, '.githooks/pre-push');
  assert.equal(fs.existsSync(hookPath), true, '.githooks/pre-push must exist');
  const hook = readText('.githooks/pre-push');
  assert.match(hook, /typecheck/);
  assert.match(hook, /node --test/);
});

test('Removed legacy tab identifiers do not appear in active Hub or Studio views', () => {
  const hub = readText('ui/src/components/hub/YapHubWindow.tsx');
  const subViews = readText('ui/src/components/studio/StudioSubViews.tsx');

  assert.doesNotMatch(hub, /activeTab\s*===\s*['"]audio['"]/);
  assert.doesNotMatch(hub, /activeTab\s*===\s*['"]hotkeys['"]/);
  assert.doesNotMatch(subViews, /activeTab\s*===\s*['"]notetaker['"]/);
  assert.doesNotMatch(subViews, /activeTab\s*===\s*['"]scratchpad['"]/);
});

test('Main window opens in fullscreen on startup and onboarding completion is persisted', () => {
  const tauriConf = JSON.parse(readText('src-tauri/tauri.conf.json'));
  const mainWin = tauriConf.app.windows.find((w) => w.label === 'main');
  assert.ok(mainWin, 'main window must be defined in tauri.conf.json');
  assert.equal(mainWin.visible, true, 'main window must be visible on startup');
  assert.equal(mainWin.fullscreen, true, 'main window must launch in fullscreen mode');

  const appTsx = readText('ui/src/App.tsx');
  assert.match(appTsx, /setItem\(ONBOARDING_COMPLETE_KEY,\s*['"]true['"]\)/);
});
