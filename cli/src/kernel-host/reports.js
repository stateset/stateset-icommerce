import { createHash } from 'node:crypto';
import { mkdir, lstat, open, realpath } from 'node:fs/promises';
import path from 'node:path';

const exportsData = new Set([
  'a2a_list_webhook_dlq',
  'audit_export',
  'export_audit_trail',
  'export_gdpr_data',
  'generate_1099k',
  'soc2_evidence',
]);
export const writesReport = (name) => exportsData.has(name);

export async function writeReport(result, folder, execution) {
  if (!folder || !path.isAbsolute(folder))
    throw new Error('Configure an absolute reports directory for this store');
  if (!/^[0-9a-f-]{36}$/i.test(execution.commandId)) throw new Error('Invalid report claim');
  await mkdir(folder, { mode: 0o700, recursive: true });
  const d = await lstat(folder);
  if (
    !d.isDirectory() ||
    d.isSymbolicLink() ||
    (d.mode & 0o077) !== 0 ||
    (await realpath(folder)) !== path.resolve(folder)
  )
    throw new Error('Report storage must be a private operator-owned directory');
  const json = JSON.stringify(result);
  const name = execution.commandId + '.json';
  const file = path.join(folder, name);
  const handle = await open(file, 'wx', 0o600);
  try {
    await handle.writeFile(json);
    await handle.sync();
  } finally {
    await handle.close();
  }
  return {
    file,
    sha256: createHash('sha256').update(json).digest('hex'),
    bytes: Buffer.byteLength(json),
    mediaType: 'application/json',
  };
}
