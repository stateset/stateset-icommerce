import { Commerce } from '@stateset/embedded';

let commerce: Commerce | null = null;

export function getCommerce() {
  if (!commerce) {
    commerce = new Commerce(process.env.STATESET_DB_PATH || './store.db');
  }
  return commerce;
}

export async function getProducts(
  opts: {
    search?: string;
    category?: string;
    limit?: number;
    includeInactive?: boolean;
  } = {},
) {
  const c = getCommerce();
  const visible = opts.includeInactive
    ? await c.products.list()
    : await c.products.listActive();

  let filtered: any[] = visible;

  if (opts.search) {
    const q = opts.search.toLowerCase();
    filtered = filtered.filter(
      (p: any) => p.name?.toLowerCase().includes(q) || p.description?.toLowerCase().includes(q),
    );
  }

  if (opts.category) {
    const cat = opts.category.toLowerCase();
    filtered = filtered.filter(
      (p: any) =>
        p.category?.toLowerCase() === cat || p.tags?.some((t: string) => t.toLowerCase() === cat),
    );
  }

  const sliced = filtered.slice(0, opts.limit || 20);
  const enriched: any[] = await Promise.all(
    sliced.map(async (product) => ({
      ...product,
      variants: await c.products.getVariants(product.id),
    })),
  );

  return { products: enriched };
}

export async function getProductBySlug(slug: string) {
  const c = getCommerce();
  const activeProducts = await c.products.listActive();
  const match = activeProducts.find(
    (p: any) => p.slug === slug || p.name?.toLowerCase().replace(/\s+/g, '-') === slug,
  );
  if (!match) return null;
  return {
    ...match,
    variants: await c.products.getVariants(match.id),
  };
}
