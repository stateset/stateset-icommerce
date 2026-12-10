import { createHash } from 'node:crypto';
import { createReadStream } from 'node:fs';
import { lstat, realpath, stat } from 'node:fs/promises';
import path from 'node:path';

const inputs = {
  load_policy_file: ['filePath'],
  import_full_data: ['importPath'],
  restore_database: ['backupPath'],
  import_csv: ['filePath'],
  import_json: ['filePath'],
  import_shopify_data: ['filePath'],
  import_shopify_shadow_data: ['filePath'],
  publish_wasm_connector: ['wasmPath'],
};
const outputs = {
  export_full_data: ['exportPath'],
  backup_database: ['backupPath'],
  restore_database: ['targetPath'],
};
const inside = (root, file) => {
  const rel = path.relative(root, file);
  return rel !== '' && rel !== '..' && !rel.startsWith('..' + path.sep) && !path.isAbsolute(rel);
};
export async function fileHash(file) {
  const hash = createHash('sha256');
  for await (const block of createReadStream(file)) hash.update(block);
  return hash.digest('hex');
}
async function existing(file) {
  try {
    return await lstat(file);
  } catch (e) {
    if (e.code === 'ENOENT') return null;
    throw e;
  }
}
async function checkOutput(file, dbPath) {
  const stats = await existing(file);
  if (stats && (!stats.isFile() || stats.isSymbolicLink() || stats.nlink !== 1))
    throw new Error('Unsafe host output file');
  if (dbPath && !dbPath.startsWith(':memory:')) {
    const db = await realpath(dbPath);
    if ([db, db + '-wal', db + '-shm', db + '-journal'].includes(file))
      throw new Error('The live commerce database cannot be a host effect destination');
    if (stats) {
      const live = await stat(db);
      if (live.dev === stats.dev && live.ino === stats.ino)
        throw new Error('Host effect destination is the live database');
    }
  }
}

// File arguments resolve under private, operator-provisioned roots. Inputs bind content;
// output parents and sibling manifests are checked again immediately before invocation.
export async function prepareFiles(tool, args, roots, dbPath) {
  const reads = inputs[tool] ?? [],
    writes = outputs[tool] ?? [];
  const changes = {},
    inputsByField = {},
    bindings = {};
  const snapshots = [];
  for (const field of [...reads, ...writes]) {
    if (args[field] === undefined) continue;
    const read = reads.includes(field);
    const configured = read ? roots?.input : roots?.output;
    if (!configured || !path.isAbsolute(configured))
      throw new Error(
        `An absolute operator ${read ? 'input' : 'output'} root is required for ${tool}`,
      );
    const root = await realpath(configured);
    const rootStat = await stat(root);
    if (!rootStat.isDirectory() || (rootStat.mode & 0o022) !== 0)
      throw new Error('Host file roots must be directories writable only by their owner');
    const candidate = path.resolve(root, args[field]);
    if (!inside(root, candidate)) throw new Error('File argument is outside its authorized root');
    const parent = await realpath(path.dirname(candidate));
    if (parent !== path.dirname(candidate))
      throw new Error('Host effect paths cannot pass through symlinked directories');
    for (let dir = parent; dir !== root; dir = path.dirname(dir)) {
      const d = await stat(dir);
      if ((d.mode & 0o022) !== 0)
        throw new Error('Host effect directories must be writable only by their owner');
    }
    bindings[field] = root;
    if (read) {
      const check = async (f) => {
        const s = await lstat(f);
        if (!s.isFile() || s.nlink !== 1 || s.isSymbolicLink() || !inside(root, await realpath(f)))
          throw new Error('Expected a regular input file within its authorized root');
        if ((s.mode & 0o022) !== 0)
          throw new Error('Host effect input is writable outside its owner');
        return fileHash(f);
      };
      const sum = await check(candidate);
      inputsByField[field] = sum;
      snapshots.push(async () => {
        if ((await check(candidate)) !== sum)
          throw new Error('Host effect input changed after authorization');
      });
      if (tool === 'restore_database') {
        const manifest = candidate + '.manifest.json',
          hash = await check(manifest);
        inputsByField.manifest = hash;
        snapshots.push(async () => {
          if ((await check(manifest)) !== hash)
            throw new Error('Backup manifest changed after authorization');
        });
      }
    } else {
      const refresh = async () => {
        if ((await realpath(path.dirname(candidate))) !== parent)
          throw new Error('Host effect output parent changed');
        await checkOutput(candidate, dbPath);
        if (tool === 'backup_database') await checkOutput(candidate + '.manifest.json', dbPath);
      };
      await refresh();
      snapshots.push(refresh);
    }
    changes[field] = candidate;
  }
  return {
    changes,
    inputs: inputsByField,
    bindings,
    async recheck() {
      for (const check of snapshots) await check();
    },
  };
}
