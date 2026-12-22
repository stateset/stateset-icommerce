import fs from 'node:fs';
import path from 'node:path';

const TEXT_EXTENSIONS = new Set([
  '.ts',
  '.tsx',
  '.js',
  '.jsx',
  '.json',
  '.md',
  '.css',
  '.html',
  '.yml',
  '.yaml',
  '.mjs',
  '.cjs',
  '.toml',
  '.sh',
  '.sql',
  '.conf',
  '.txt',
]);

// Files with no extension that are text
const TEXT_NAMES = new Set([
  '.gitignore',
  '.dockerignore',
  '.editorconfig',
  '.env',
  '.env.example',
  '.nvmrc',
  'Dockerfile',
  'Makefile',
  'Caddyfile',
]);

function isTextFile(filename) {
  if (TEXT_NAMES.has(filename)) return true;
  const ext = path.extname(filename).toLowerCase();
  return TEXT_EXTENSIONS.has(ext);
}

const SKIPPED_NAMES = new Set(['node_modules', '.next', '.turbo', '.DS_Store']);

function shouldSkipEntry(filename) {
  return SKIPPED_NAMES.has(filename) || filename.endsWith('.tsbuildinfo');
}

export function copyTemplate(templateDir, targetDir, replacements) {
  const entries = fs.readdirSync(templateDir, { withFileTypes: true });

  for (const entry of entries) {
    if (shouldSkipEntry(entry.name)) {
      continue;
    }
    const srcPath = path.join(templateDir, entry.name);
    const destPath = path.join(targetDir, entry.name);

    if (entry.isDirectory()) {
      fs.mkdirSync(destPath, { recursive: true });
      copyTemplate(srcPath, destPath, replacements);
    } else if (isTextFile(entry.name)) {
      let content = fs.readFileSync(srcPath, 'utf8');
      for (const [placeholder, value] of Object.entries(replacements)) {
        content = content.replaceAll(placeholder, value);
      }
      fs.writeFileSync(destPath, content, 'utf8');
      const mode = fs.statSync(srcPath).mode;
      if (mode & 0o111) {
        fs.chmodSync(destPath, mode & 0o777);
      }
    } else {
      fs.copyFileSync(srcPath, destPath);
    }
  }
}
