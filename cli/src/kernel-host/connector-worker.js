import { parentPort, workerData } from 'node:worker_threads';
import { executePreverifiedConnectorAction } from '../connectors/wasm-marketplace.js';

try {
  const result = await executePreverifiedConnectorAction(workerData);
  parentPort.postMessage({ result });
} catch {
  parentPort.postMessage({ error: 'Connector execution failed' });
}
