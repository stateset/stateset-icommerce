import { createPublicKey } from 'node:crypto';
import { mkdirSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:https';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { Commerce } from '@stateset/embedded';
import { createHostProviderHandler } from '@stateset/cli/kernel-host-provider';

// See docs/src/kernel-execution.md for the local key and certificate setup.
process.umask(0o077);
const directory = realpathSync(process.argv[2]);
const scope = { principal: 'agent:backup', tenant: 'tenant:demo', store: 'store:demo' };
const capability = 'host.backup_database';
const endpoint = 'https://127.0.0.1:14479/effects';
const signingKey = readFileSync(join(directory, 'provider.key'), 'utf8');
const fileRoots = { output: join(directory, 'backups') };
mkdirSync(fileRoots.output, { recursive: true });

// Preserve the operator's existing configuration across service restarts.
function provision(name, value) {
  try {
    writeFileSync(join(directory, name), JSON.stringify(value, null, 2) + '\n', { flag: 'wx' });
  } catch (error) {
    if (error.code !== 'EEXIST') throw error;
  }
}

provision('principal.json', {
  id: scope.principal,
  kind: 'agent',
  tenant_id: scope.tenant,
  delegated_by: 'user:backup-operator',
  capabilities: [capability],
});
provision('policy.json', {
  version: 'backup-demo-v1',
  commands: {
    [capability]: {
      required_capabilities: [capability],
      requires_approval: false,
      requires_tenant: true,
      requires_store: true,
      requires_agent_delegation: true,
      allowed_tenant_ids: [scope.tenant],
      allowed_store_ids: [scope.store],
    },
  },
});
provision('host-effects.json', {
  commands: { backup_database: { provider: 'archive' } },
  providers: {
    archive: {
      id: 'archive',
      url: endpoint,
      tokenEnv: 'ARCHIVE_PROVIDER_TOKEN',
      publicKey: createPublicKey(signingKey).export({ type: 'spki', format: 'pem' }),
    },
  },
  fileRoots: { output: './backups' },
});

const dbPath = join(directory, 'store.db');
const commerce = new Commerce(dbPath);
const respond = createHostProviderHandler({
  providerId: 'archive',
  scope,
  signingKey,
  dbPath,
  fileRoots,
  token: readFileSync(join(directory, 'provider.token'), 'utf8').trim(),
  db: new DatabaseSync(join(directory, 'provider-dispatches.db')),
  operations: {
    async backup_database({ args }) {
      const { manifest } = await commerce.maintenance.backup(args.backupPath);
      return {
        confirmed: true,
        reference: manifest.checksum,
        result: { success: true, checksum: manifest.checksum, sizeBytes: manifest.sizeBytes },
      };
    },
  },
});

createServer(
  {
    key: readFileSync(join(directory, 'tls.key')),
    cert: readFileSync(join(directory, 'tls.crt')),
  },
  async (req, res) => {
    if (req.method !== 'POST' || req.url !== '/effects') {
      res.writeHead(404).end();
      return;
    }
    try {
      const reply = await respond(
        new Request(endpoint, {
          method: 'POST',
          headers: req.headers,
          body: req,
          duplex: 'half',
        }),
      );
      res.writeHead(reply.status, { 'content-type': 'application/json' }).end(await reply.text());
    } catch {
      res.writeHead(500).end();
    }
  },
).listen(14479, '127.0.0.1', () => console.log('Backup provider listening at ' + endpoint));
