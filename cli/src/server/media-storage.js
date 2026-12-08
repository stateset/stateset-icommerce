/**
 * First-Party Binary Product Media Storage for StateSet iCommerce Server.
 *
 * Stores merchant-uploaded product photography under `<stateDir>/media/` (or in-memory
 * when running against `:memory:`), validates exact image magic bytes (JPEG/PNG/WebP/GIF
 * only — rejecting SVG/HTML to eliminate stored XSS), enforces a 5 MiB ceiling, and
 * emits immutable SHA-256 content-addressed URLs (`/media/<hash>.<ext>`).
 */

import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

export const MAX_MEDIA_BYTES = 5 * 1024 * 1024; // 5 MiB

const SAFE_MEDIA_FILENAME_RE = /^[a-f0-9]{24}\.(jpg|png|gif|webp)$/;

const EXT_TO_CONTENT_TYPE = Object.freeze({
  jpg: 'image/jpeg',
  png: 'image/png',
  gif: 'image/gif',
  webp: 'image/webp',
});

/**
 * Inspect binary magic bytes to identify a safe raster image format.
 * Rejects SVG, HTML, XML, executables, and truncated files.
 *
 * @param {Buffer} buf
 * @returns {{ ext: 'jpg' | 'png' | 'gif' | 'webp', contentType: string } | null}
 */
export function detectSafeImageFormat(buf) {
  if (!Buffer.isBuffer(buf) || buf.length < 12) return null;

  // JPEG: FF D8 FF
  if (buf[0] === 0xff && buf[1] === 0xd8 && buf[2] === 0xff) {
    return { ext: 'jpg', contentType: 'image/jpeg' };
  }

  // PNG: 89 50 4E 47 0D 0A 1A 0A
  if (
    buf[0] === 0x89 &&
    buf[1] === 0x50 &&
    buf[2] === 0x4e &&
    buf[3] === 0x47 &&
    buf[4] === 0x0d &&
    buf[5] === 0x0a &&
    buf[6] === 0x1a &&
    buf[7] === 0x0a
  ) {
    return { ext: 'png', contentType: 'image/png' };
  }

  // GIF87a / GIF89a
  const gifSig = buf.subarray(0, 6).toString('ascii');
  if (gifSig === 'GIF87a' || gifSig === 'GIF89a') {
    return { ext: 'gif', contentType: 'image/gif' };
  }

  // WebP: RIFF....WEBP
  if (
    buf.subarray(0, 4).toString('ascii') === 'RIFF' &&
    buf.subarray(8, 12).toString('ascii') === 'WEBP'
  ) {
    return { ext: 'webp', contentType: 'image/webp' };
  }

  return null;
}

/**
 * Decode a base64 string (with or without `data:image/...;base64,` prefix) into a Buffer.
 *
 * @param {string} raw
 * @returns {Buffer}
 */
export function decodeBase64Image(raw) {
  const str = String(raw || '').trim();
  if (!str) throw new Error('Image data is required.');
  const stripped = str.startsWith('data:') ? str.slice(str.indexOf(',') + 1) : str;
  const cleaned = stripped.replace(/\s+/g, '');
  if (!/^[A-Za-z0-9+/]+=*$/.test(cleaned)) {
    throw new Error('Invalid base64 image payload.');
  }
  // Pre-check decoded byte upper bound before allocating full buffer.
  const approxBytes = Math.floor((cleaned.length * 3) / 4);
  if (approxBytes > MAX_MEDIA_BYTES + 1024) {
    throw new Error(`Image exceeds maximum size of ${MAX_MEDIA_BYTES} bytes (5 MiB).`);
  }
  return Buffer.from(cleaned, 'base64');
}

export class ProductMediaStorage {
  /**
   * @param {{ mediaDir?: string | null }} [options]
   */
  constructor({ mediaDir = null } = {}) {
    this.mediaDir = mediaDir ? path.resolve(mediaDir) : null;
    /** @type {Map<string, { buffer: Buffer, contentType: string, bytes: number }>} */
    this._memory = new Map();
    if (this.mediaDir) {
      fs.mkdirSync(this.mediaDir, { recursive: true, mode: 0o755 });
    }
  }

  /**
   * Validate and persist a raster image buffer, returning its immutable `/media/<file>` URL.
   *
   * @param {Buffer} buffer
   */
  saveImage(buffer) {
    if (!Buffer.isBuffer(buffer) || buffer.length === 0) {
      throw new Error('Image payload is empty.');
    }
    if (buffer.length > MAX_MEDIA_BYTES) {
      throw new Error(`Image exceeds maximum size of ${MAX_MEDIA_BYTES} bytes (5 MiB).`);
    }
    const format = detectSafeImageFormat(buffer);
    if (!format) {
      throw new Error(
        'Unsupported or invalid image format. Upload a valid JPEG, PNG, WebP, or GIF image (SVG is disallowed).',
      );
    }
    const hash = crypto.createHash('sha256').update(buffer).digest('hex').slice(0, 24);
    const filename = `${hash}.${format.ext}`;
    if (this.mediaDir) {
      const targetPath = path.join(this.mediaDir, filename);
      if (!fs.existsSync(targetPath)) {
        fs.writeFileSync(targetPath, buffer, { mode: 0o644 });
      }
    } else {
      this._memory.set(filename, {
        buffer: Buffer.from(buffer),
        contentType: format.contentType,
        bytes: buffer.length,
      });
    }
    return {
      filename,
      url: `/media/${filename}`,
      contentType: format.contentType,
      bytes: buffer.length,
      sha256Prefix: hash,
    };
  }

  /**
   * Retrieve a previously stored raster image by safe content-addressed filename.
   *
   * @param {string} filename
   */
  getImage(filename) {
    const clean = String(filename || '').trim();
    if (!SAFE_MEDIA_FILENAME_RE.test(clean)) {
      return null;
    }
    const ext = clean.split('.').pop();
    const contentType = EXT_TO_CONTENT_TYPE[ext] || 'application/octet-stream';
    if (this.mediaDir) {
      const targetPath = path.join(this.mediaDir, clean);
      if (!fs.existsSync(targetPath)) return null;
      const buffer = fs.readFileSync(targetPath);
      return { filename: clean, buffer, contentType, bytes: buffer.length };
    }
    const entry = this._memory.get(clean);
    if (!entry) return null;
    return { filename: clean, ...entry };
  }
}
