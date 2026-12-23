/**
 * StateSet iCommerce × Superlogical Rex Blocks public integration entrypoint.
 */

export {
  OSC_7501_MAX_BYTES,
  OSC_7501_MAX_ID_BYTES,
  OSC_7501_MAX_ID_DEPTH,
  OSC_7501_MAX_TITLE_BYTES,
  OSC_7501_MAX_MSG_BYTES,
  OSC_7501_STATES,
  OSC_7501_BLOCKED_KINDS,
  OSC_7577_TOKEN_ENV,
  OSC_7577_MAX_BYTES,
  OSC_7577_MAX_ARGV,
  truncateUtf8Bytes,
  sanitizeOsc7501Text,
  sanitizeOsc7501Segment,
  isValidOsc7501Id,
  buildOsc7501Id,
  formatOsc7501,
  ProgramStatusReporter,
  isValidOsc7577Token,
  stripOsc7577FromEnv,
  sanitizeResumeArgv,
  isValidResumeCommand,
  computeOsc7577Mac,
  formatOsc7577,
  ProgramResumeReporter,
  resolveRexConfigPaths,
  detectRexEnvironment,
  checkRexCli,
  runRexCommand,
} from './protocols.js';

export {
  REX_TERMINAL_FLAVOR,
  WORKSPACE_PRESETS,
  luaString,
  luaStringArray,
  buildWorkspacePlan,
  generateWorkspaceLuaScript,
  generateStatesetLuaModule,
  generateWatchCommerceLuaScript,
  generateInitLuaSnippet,
} from './lua-plugin.js';

export { attachServerRexStatus, createRexBlockLifecycle } from './server-bridge.js';

export {
  installRexPlugin,
  launchRexWorkspace,
  listRexApprovals,
  decideRexApproval,
  getRexOutboxHealth,
  listRexDeadLetters,
  redriveRexDeadLetter,
  listRexOrders,
  getRexAttention,
  sumDecimalStrings,
  buildRexSupportDossier,
  verifyRexAuditChain,
  diagnoseRexIntegration,
} from './bridge.js';

export {
  REX_DATA_DATASETS,
  REX_DATA_GROUPS,
  serializeCsv,
  resolveRexViewsDir,
  exportRexDataViews,
  callRexApi,
  listRexBlockCreators,
  openInRexBlock,
  resolveActiveRexSession,
  parseX12SelectionReferences,
  inspectRexNeighborBlocks,
  hydrateCommerceEntitiesFromSelection,
  formatRexContextPrompt,
} from './context.js';

export {
  REX_VALID_PICK_ICONS,
  REX_PLAYBOOK_CATEGORIES,
  REX_PLAYBOOKS,
  listRexPlaybooks,
  getRexPlaybook,
  buildRexPlaybookPrompt,
  runRexPlaybook,
} from './playbooks.js';
