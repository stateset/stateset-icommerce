/**
 * Modular Routes: First-Party Binary Product Image Uploads & Public `/media/:file` Serving.
 */

import { MAX_MEDIA_BYTES, decodeBase64Image } from '../media-storage.js';

export async function handleMediaRoutes(req, res, pathname, method, ctx) {
  const {
    store,
    eventBus,
    mediaStorage,
    requireAuth,
    checkCommerceWriteGuards,
    readRawBody,
    readJsonBody,
    sendJson,
    SECURITY_HEADERS,
  } = ctx;

  // Public immutable raster media serving: GET /media/<24-hex>.<ext>
  const mediaGetMatch = /^\/media\/([^/]+)$/.exec(pathname);
  if (method === 'GET' && mediaGetMatch) {
    let filename;
    try {
      filename = decodeURIComponent(mediaGetMatch[1]);
    } catch {
      sendJson(res, 400, { error: 'Malformed media filename.' });
      return true;
    }
    const entry = mediaStorage.getImage(filename);
    if (!entry) {
      sendJson(res, 404, { error: 'Media asset not found.' });
      return true;
    }
    res.writeHead(200, {
      'Content-Type': entry.contentType,
      'Content-Length': String(entry.bytes),
      'Cache-Control': 'public, max-age=31536000, immutable',
      ...SECURITY_HEADERS,
    });
    res.end(entry.buffer);
    return true;
  }

  // Authenticated product image upload / removal: POST|DELETE /api/commerce/products/:sku/image
  const uploadMatch = /^\/api\/commerce\/products\/([^/]+)\/image$/.exec(pathname);
  if (uploadMatch) {
    let sku;
    try {
      sku = decodeURIComponent(uploadMatch[1]).trim();
    } catch {
      sendJson(res, 400, { error: 'Malformed SKU path parameter.' });
      return true;
    }
    if (!sku) {
      sendJson(res, 400, { error: 'SKU is required.' });
      return true;
    }

    if (method === 'DELETE') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return true;
      if (!checkCommerceWriteGuards(res)) return true;
      store.setProductMedia(sku, { imageUrl: null });
      eventBus.publish('commerce.product.media_deleted', { sku, actor: auth.principal.name });
      sendJson(res, 200, { success: true, sku, deleted: true });
      return true;
    }

    if (method === 'POST') {
      const auth = requireAuth(req, res, 'operator');
      if (!auth) return true;
      if (!checkCommerceWriteGuards(res)) return true;

      try {
        const contentType = String(req.headers['content-type'] || '')
          .split(';')[0]
          .trim()
          .toLowerCase();
        let imgBuf;
        let altText = null;

        if (contentType.startsWith('image/') || contentType === 'application/octet-stream') {
          imgBuf = await readRawBody(req, MAX_MEDIA_BYTES);
          const rawAlt = req.headers['x-image-alt'];
          if (typeof rawAlt === 'string' && rawAlt.trim()) {
            altText = rawAlt.trim().slice(0, 200);
          }
        } else {
          const body = await readJsonBody(req, Math.ceil(MAX_MEDIA_BYTES * 1.4));
          const rawB64 = body.dataBase64 || body.dataUrl || body.imageBase64 || '';
          imgBuf = decodeBase64Image(rawB64);
          if (typeof body.altText === 'string' && body.altText.trim()) {
            altText = body.altText.trim().slice(0, 200);
          }
        }

        const saved = mediaStorage.saveImage(imgBuf);
        const media = store.setProductMedia(sku, {
          imageUrl: saved.url,
          altText: altText || sku,
        });
        eventBus.publish('commerce.product.media_uploaded', {
          sku,
          image_url: saved.url,
          bytes: saved.bytes,
          content_type: saved.contentType,
          actor: auth.principal.name,
        });
        sendJson(res, 201, { success: true, media, storage: saved });
      } catch (err) {
        sendJson(res, err.statusCode || 400, {
          error: err instanceof Error ? err.message : String(err),
        });
      }
      return true;
    }
  }

  return false;
}
