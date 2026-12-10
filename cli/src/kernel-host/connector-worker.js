import { parentPort, workerData } from 'node:worker_threads';
import { executeInstalledConnectorAction } from '../connectors/wasm-marketplace.js';

try {
  const result = await executeInstalledConnectorAction(workerData);
  parentPort.postMessage({ result });
} catch {
  parentPort.postMessage({ error: 'Connector execution failed' });
}
