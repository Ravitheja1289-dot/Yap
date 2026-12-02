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

test('Tauri config enables signed OTA updater artifacts and valid SemVer version', () => {
  const tauriConf = JSON.parse(readText('src-tauri/tauri.conf.json'));
  const uiPkg = JSON.parse(readText('ui/package.json'));
  const cargoToml = readText('src-tauri/Cargo.toml');

  assert.match(
    tauriConf.version,
    /^\d+\.\d+\.\d+$/,
    'tauri.conf.json version must be strict 3-part SemVer for tauri-plugin-updater'
  );
  assert.equal(
    uiPkg.version,
    tauriConf.version,
    'ui/package.json version must match tauri.conf.json version'
  );
  assert.match(
    cargoToml,
    new RegExp(`version\\s*=\\s*"${tauriConf.version.replaceAll('.', '\\.')}"`),
    'src-tauri/Cargo.toml version must match tauri.conf.json version'
  );

  assert.equal(
    tauriConf.bundle?.createUpdaterArtifacts,
    true,
    'bundle.createUpdaterArtifacts must be true so CI generates latest.json and .sig artifacts'
  );
  assert.ok(
    tauriConf.plugins?.updater?.pubkey && tauriConf.plugins.updater.pubkey.length > 20,
    'plugins.updater.pubkey must be configured'
  );
  assert.ok(
    Array.isArray(tauriConf.plugins?.updater?.endpoints) &&
      tauriConf.plugins.updater.endpoints.some((u) => u.includes('latest.json')),
    'plugins.updater.endpoints must include GitHub Releases latest.json'
  );
});

test('Tauri capabilities grant updater:default permission', () => {
  const cap = JSON.parse(readText('src-tauri/capabilities/default.json'));
  assert.ok(
    Array.isArray(cap.permissions) && cap.permissions.includes('updater:default'),
    'src-tauri/capabilities/default.json must include updater:default'
  );
});

test('Rust backend implements and registers live check_for_update and install_update commands', () => {
  const updaterRs = readText('src-tauri/src/commands/updater.rs');
  const libRs = readText('src-tauri/src/lib.rs');

  assert.match(updaterRs, /pub async fn check_for_update\(/);
  assert.match(updaterRs, /updater\.check\(\)\.await/);
  assert.match(updaterRs, /pub async fn install_update\(/);
  assert.match(updaterRs, /download_and_install/);

  assert.match(libRs, /commands::updater::check_for_update/);
  assert.match(libRs, /commands::updater::install_update/);
  assert.match(libRs, /tauri_plugin_updater::Builder::new\(\)\.build\(\)/);
});

test('SettingsModal exposes Software Updates with live Check for Updates action', () => {
  const settingsModal = readText('ui/src/components/studio/SettingsModal.tsx');
  const ipcClient = readText('ui/src/infrastructure/tauri/TauriIpcClient.ts');

  assert.match(settingsModal, /Software Updates/);
  assert.match(settingsModal, /Check for Updates/);
  assert.match(settingsModal, /Install Update/);
  assert.match(settingsModal, /handleCheckForUpdates/);
  assert.match(settingsModal, /defaultTauriIpc\.checkForUpdate\(\)/);
  assert.match(settingsModal, /defaultTauriIpc\.installUpdate\(\)/);

  assert.match(ipcClient, /invoke<AppUpdateInfo \| null>\('check_for_update'\)/);
  assert.match(ipcClient, /invoke\('install_update'\)/);
  assert.match(ipcClient, /getVersion\(\)/);
});
