import test from 'node:test';
import { execSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT_DIR = path.resolve(__dirname, '..');

function hasLibclang() {
  if (process.env.LIBCLANG_PATH && fs.existsSync(process.env.LIBCLANG_PATH)) {
    return true;
  }
  const candidates = [
    'C:\\Program Files\\LLVM\\bin\\libclang.dll',
    'C:\\LLVM\\bin\\libclang.dll',
  ];
  return candidates.some((p) => fs.existsSync(p));
}

test('Rust core crates pass all unit and integration tests', () => {
  const cmd = hasLibclang()
    ? 'cargo test --workspace'
    : 'cargo test -p yap-audio -p yap-hotkey -p yap-context -p yap-injector -p yap-postprocess';

  execSync(cmd, {
    cwd: ROOT_DIR,
    stdio: 'pipe',
    encoding: 'utf8',
  });
});
