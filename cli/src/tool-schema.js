import { zodToInputJsonSchema } from './mcp/zod-json-schema.js';
import { z } from 'zod';

// The agent SDK takes raw shapes. Retain a tool's strict parser so the MCP
// transport and direct calls cannot silently discard a misspelled selector.
const strictSchemas = new WeakMap();

export function strictToolInputSchema(shape) {
  const schema = z.strictObject(shape);
  strictSchemas.set(schema.shape, schema);
  return schema;
}

export function createToolInputSchema(inputSchema = {}) {
  return strictSchemas.get(inputSchema) ?? z.object(inputSchema || {});
}

export function validateToolInput(inputSchema = {}, params = {}) {
  return createToolInputSchema(inputSchema).safeParse(params || {});
}

export function formatValidationIssues(error) {
  if (!error?.issues || !Array.isArray(error.issues)) return [];

  return error.issues.map((issue) => ({
    code: issue.code,
    message: issue.message,
    path: Array.isArray(issue.path) ? issue.path.join('.') : '',
  }));
}

export function inputSchemaDefToJsonSchema(inputSchema = {}) {
  return zodToInputJsonSchema(createToolInputSchema(inputSchema), { target: 'draft-2020-12' });
}
