import { lstat, readFile, realpath } from 'node:fs/promises';
import { fileHash } from './files.js';

// The receiver signs only a newly created backup of its operator-bound store.
export async function prepareBackupProof(backupPath, dbPath) {
  if (!backupPath || !dbPath) throw new Error('A scoped backup path and store are required');
  const source = await realpath(dbPath);
  const manifestPath = backupPath + '.manifest.json';
  for (const file of [backupPath, manifestPath]) {
    try {
      await lstat(file);
    } catch (error) {
      if (error.code === 'ENOENT') continue;
      throw error;
    }
    throw new Error('Backup destination must be new');
  }
  return async (outcome) => {
    const [image, sidecar] = await Promise.all([lstat(backupPath), lstat(manifestPath)]);
    if (
      !image.isFile() ||
      image.nlink !== 1 ||
      !image.size ||
      !sidecar.isFile() ||
      sidecar.nlink !== 1 ||
      sidecar.size > 65_536
    )
      throw new Error('Expected a backup file and its manifest');
    const manifest = JSON.parse(await readFile(manifestPath, 'utf8'));
    if (
      manifest.manifest_version !== 1 ||
      (await realpath(manifest.source_path)) !== source ||
      manifest.size_bytes !== image.size ||
      manifest.checksum !== outcome?.reference ||
      manifest.checksum !== outcome?.result?.checksum ||
      image.size !== outcome?.result?.sizeBytes ||
      (await fileHash(backupPath)) !== manifest.checksum
    )
      throw new Error('Backup source, size or checksum differs from its receipt');
  };
}
