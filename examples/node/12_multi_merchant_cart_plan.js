#!/usr/bin/env node
/**
 * StateSet iCommerce - Multi-Merchant Cart Plan
 *
 * A buyer needs 250 specific bolts. No single retailer stocks them all at a
 * good price, so the useful work is the cart construction itself:
 *
 *   1. Ask five independent retailers what they sell (each is its own store).
 *   2. Match each listing against an exact spec, refusing near-misses.
 *   3. Check live stock and price, including pack sizes.
 *   4. Find the cheapest split once volume discounts and shipping are counted.
 *   5. Build the carts and stop. Nothing is reserved, nothing is checked out.
 *
 * Every price, stock level, discount and cart total below comes from the
 * engine; the planner only decides who gets which line. It is deterministic:
 * no model and no API key.
 *
 * Run with: node 12_multi_merchant_cart_plan.js
 */

const { Commerce } = require('@stateset/embedded');

// ---------------------------------------------------------------------------
// Money: integer cents inside the planner, decimal strings at the engine edge.
// ---------------------------------------------------------------------------

function cents(decimalString) {
  const [whole, fraction = ''] = String(decimalString).split('.');
  return Number(whole) * 100 + Number((fraction + '00').slice(0, 2));
}

function dollars(amountInCents) {
  return `$${(amountInCents / 100).toFixed(2)}`;
}

// ---------------------------------------------------------------------------
// The five retailers. Each names, packs and prices the same bolt differently,
// and each has its own stock, volume discount and shipping policy.
// ---------------------------------------------------------------------------

const RETAILERS = [
  {
    name: 'BoltBarn',
    shipping: '9.00',
    freeShippingOver: '75.00',
    volumeTiers: [
      { min_value: '50', percentage_off: '0.05' },
      { min_value: '100', percentage_off: '0.10' },
    ],
    catalog: [
      { product: 'Hex Bolt M8 x 30mm, Class 8.8, Zinc Plated', sku: 'BB-M8-30', variant: 'Each', price: '0.48', stock: 90 },
      { product: 'Hex Bolt M8 x 50mm, Class 8.8, Zinc Plated', sku: 'BB-M8-50', variant: 'Each', price: '0.62', stock: 200 },
      { product: 'Hex Bolt M10 x 40mm, Class 10.9, Zinc Plated', sku: 'BB-M10-40', variant: 'Each', price: '1.10', stock: 12 },
    ],
  },
  {
    name: 'FastenAll',
    shipping: '12.00',
    freeShippingOver: '100.00',
    catalog: [
      { product: 'M8-1.25x30 HEX CAP SCREW CL8.8 ZP', sku: 'FA-83025', variant: 'Box of 25', price: '9.50', stock: 3 },
      { product: 'M8-1.25x50 HEX CAP SCREW CL8.8 ZP', sku: 'FA-85025', variant: 'Box of 25', price: '13.75', stock: 4 },
      { product: 'M10-1.5x40 HEX CAP SCREW CL10.9 ZP', sku: 'FA-104025', variant: 'Box of 25', price: '24.00', stock: 1 },
    ],
  },
  {
    name: 'MetricMart',
    shipping: '15.00',
    catalog: [
      { product: 'Bolt, hex, M8×30, grade 8.8, BZP', sku: 'MM-1001', variant: '100 pk', price: '32.00', stock: 1 },
      { product: 'Bolt, hex, M8×50, grade 8.8, BZP', sku: 'MM-1002', variant: '100 pk', price: '49.00', stock: 1 },
      { product: 'Bolt, hex, M8×30, A2 stainless', sku: 'MM-2001', variant: '100 pk', price: '29.00', stock: 8 },
    ],
  },
  {
    name: 'TorqueSupply',
    shipping: '6.50',
    freeShippingOver: '40.00',
    catalog: [
      { product: 'Hex Bolt M10x40 10.9 zinc', sku: 'TS-M10-40-109', variant: 'Single', price: '0.92', stock: 60 },
      { product: 'Hex Bolt M8x30 4.6 zinc', sku: 'TS-M8-30-46', variant: 'Single', price: '0.25', stock: 1000 },
      { product: 'Hex Bolt M8x35 8.8 zinc', sku: 'TS-M8-35-88', variant: 'Single', price: '0.40', stock: 400 },
    ],
  },
  {
    name: 'HexHaus',
    shipping: '20.00',
    freeShippingOver: '150.00',
    volumeTiers: [{ min_value: '100', percentage_off: '0.08' }],
    catalog: [
      { product: 'Zinc Hex Bolt 8.8 - M8 x 30', sku: 'HH-0830', variant: 'Each', price: '0.55', stock: 500 },
      { product: 'Zinc Hex Bolt 8.8 - M8 x 50', sku: 'HH-0850', variant: 'Each', price: '0.70', stock: 500 },
      { product: 'Zinc Hex Bolt 10.9 - M10 x 40', sku: 'HH-1040', variant: 'Each', price: '1.25', stock: 500 },
    ],
  },
];

/** What the buyer needs: 250 bolts across three exact specs. */
const BILL_OF_MATERIALS = [
  { label: 'M8 x 30 hex bolt, class 8.8, zinc', quantity: 120, spec: { thread: 'M8', length: 30, grade: '8.8', finish: 'zinc' } },
  { label: 'M8 x 50 hex bolt, class 8.8, zinc', quantity: 80, spec: { thread: 'M8', length: 50, grade: '8.8', finish: 'zinc' } },
  { label: 'M10 x 40 hex bolt, class 10.9, zinc', quantity: 50, spec: { thread: 'M10', length: 40, grade: '10.9', finish: 'zinc' } },
];

const SHIP_TO = {
  firstName: 'Ben',
  lastName: 'Builder',
  line1: '500 Workshop Lane',
  city: 'Austin',
  state: 'TX',
  postalCode: '78701',
  country: 'US',
};

/** Stand up one retailer as its own in-memory store. */
async function openRetailer(config) {
  const store = new Commerce(':memory:');
  for (const item of config.catalog) {
    const product = await store.products.create({
      name: item.product,
      variants: [{ sku: item.sku, name: item.variant, priceExact: item.price }],
    });
    await store.products.activate(product.id);
    await store.inventory.createItem({ sku: item.sku, name: item.product, initialQuantity: item.stock });
  }
  if (config.volumeTiers) {
    const promo = await store.promotions.create({
      name: 'Volume discount',
      promotionType: 'tiered_discount',
      trigger: 'automatic',
      target: 'order',
      tiers: JSON.stringify(config.volumeTiers),
      currency: 'USD',
    });
    await store.promotions.activate(promo.id);
  }
  if (config.freeShippingOver) {
    const promo = await store.promotions.create({
      name: `Free shipping over $${config.freeShippingOver}`,
      promotionType: 'free_shipping',
      trigger: 'automatic',
      target: 'shipping',
      conditions: [{ conditionType: 'minimum_subtotal', operator: 'greater_than_or_equal', value: config.freeShippingOver }],
      currency: 'USD',
    });
    await store.promotions.activate(promo.id);
  }
  // The flat rate is the retailer's published rate card; whether it is waived
  // is decided by the retailer's own promotion rules when a basket is quoted.
  return { name: config.name, store, shippingRate: config.shipping };
}

// ---------------------------------------------------------------------------
// Spec matching: read a retailer's own wording into a structured spec.
// ---------------------------------------------------------------------------

function readListing(productName, variantName) {
  const text = `${productName} ${variantName}`;
  const size = text.match(/M(\d+)(?:-[\d.]+)?\s*[x×]\s*(\d+)/i);
  const grade = text.match(/(?:^|[^\d.])(4\.6|8\.8|10\.9|12\.9)(?![\d.])/);
  const pack = text.match(/(?:box|pack|pk) of (\d+)/i) || text.match(/(\d+)\s*(?:pk|pack|pcs)\b/i);
  let finish = null;
  if (/stainless|\bA[24]\b/i.test(text)) finish = 'stainless';
  else if (/zinc|\bB?ZP\b/i.test(text)) finish = 'zinc';
  return {
    isHexBolt: /hex/i.test(text),
    thread: size ? `M${size[1]}` : null,
    length: size ? Number(size[2]) : null,
    grade: grade ? grade[1] : null,
    finish,
    packSize: pack ? Number(pack[1]) : 1,
  };
}

/** Why a listing does not satisfy a spec, or null when it does. */
function mismatch(listing, spec) {
  if (!listing.isHexBolt) return 'not a hex bolt';
  if (listing.thread !== spec.thread) return null; // a different size entirely: not a near-miss worth reporting
  if (listing.length !== spec.length) return `length is ${listing.length}mm, need ${spec.length}mm`;
  if (listing.finish !== spec.finish) return `${listing.finish || 'unknown finish'}, need ${spec.finish}`;
  if (listing.grade !== spec.grade) return `class ${listing.grade || 'unknown'}, need ${spec.grade}`;
  return null;
}

/** Ask one retailer for everything it lists, with live stock. Read-only. */
async function readCatalog(retailer) {
  const listings = [];
  for (const product of await retailer.store.products.list()) {
    for (const variant of await retailer.store.products.getVariants(product.id)) {
      const stock = await retailer.store.inventory.getStock(variant.sku);
      listings.push({
        retailer: retailer.name,
        productId: product.id,
        sku: variant.sku,
        title: `${product.name} (${variant.name})`,
        packPrice: cents(variant.priceExact),
        packsInStock: stock ? Math.floor(Number(stock.totalAvailable)) : 0,
        ...readListing(product.name, variant.name),
      });
    }
  }
  return listings;
}

// ---------------------------------------------------------------------------
// Planning
// ---------------------------------------------------------------------------

/**
 * Cheapest way to cover `quantity` units from `offers`, respecting stock and
 * pack sizes. Exact (a small bounded knapsack), merchandise price only.
 * Returns null when the offers cannot cover the quantity.
 */
function cheapestCover(quantity, offers) {
  // best[q] = cheapest known way to hold at least q units.
  let best = Array(quantity + 1).fill(null);
  best[0] = { cost: 0, picks: [] };
  for (const offer of offers) {
    const next = best.slice();
    const maxPacks = Math.min(offer.packsInStock, Math.ceil(quantity / offer.packSize));
    for (let q = 0; q <= quantity; q++) {
      if (!best[q]) continue;
      for (let packs = 1; packs <= maxPacks; packs++) {
        const covered = Math.min(quantity, q + packs * offer.packSize);
        const cost = best[q].cost + packs * offer.packPrice;
        if (!next[covered] || cost < next[covered].cost) {
          next[covered] = { cost, picks: [...best[q].picks, { offer, packs }] };
        }
      }
    }
    best = next;
  }
  return best[quantity];
}

/** Ask a retailer's engine to price a basket: discounts and shipping included. */
async function quoteBasket(retailer, picks) {
  const lineItems = picks.map((pick, index) => ({
    id: String(index + 1),
    productId: pick.offer.productId,
    sku: pick.offer.sku,
    quantity: pick.packs,
    unitPrice: pick.offer.packPrice / 100,
    lineTotal: (pick.packs * pick.offer.packPrice) / 100,
  }));
  const subtotal = picks.reduce((sum, pick) => sum + pick.packs * pick.offer.packPrice, 0);
  const quote = await retailer.store.promotions.apply({
    lineItems,
    subtotal: subtotal / 100,
    shippingAmount: Number(retailer.shippingRate),
    shippingCountry: SHIP_TO.country,
    shippingState: SHIP_TO.state,
    currency: 'USD',
  });
  return {
    total: cents(quote.grandTotalExact),
    applied: quote.appliedPromotions.map((p) => p.promotionName),
  };
}

/**
 * Price the best plan that buys only from `allowed` retailers.
 * Returns null when those retailers cannot cover the whole bill of materials.
 */
async function planWith(allowed, retailers, offersByLine) {
  const baskets = new Map(); // retailer name -> picks
  for (const line of BILL_OF_MATERIALS) {
    const offers = offersByLine.get(line).filter((offer) => allowed.has(offer.retailer));
    const cover = cheapestCover(line.quantity, offers);
    if (!cover) return null;
    for (const pick of cover.picks) {
      if (!baskets.has(pick.offer.retailer)) baskets.set(pick.offer.retailer, []);
      baskets.get(pick.offer.retailer).push({ ...pick, line });
    }
  }
  const carts = [];
  for (const retailer of retailers) {
    const picks = baskets.get(retailer.name);
    if (!picks) continue;
    carts.push({ retailer, picks, quote: await quoteBasket(retailer, picks) });
  }
  return { carts, total: carts.reduce((sum, cart) => sum + cart.quote.total, 0) };
}

/** Every non-empty combination of retailers, smallest first. */
function combinations(names) {
  const all = [];
  for (let mask = 1; mask < 1 << names.length; mask++) {
    all.push(names.filter((_, index) => mask & (1 << index)));
  }
  return all.sort((a, b) => a.length - b.length);
}

// ---------------------------------------------------------------------------

async function main() {
  console.log('=== StateSet iCommerce - Multi-Merchant Cart Plan ===\n');

  const retailers = [];
  for (const config of RETAILERS) retailers.push(await openRetailer(config));
  console.log(`[Setup] ${retailers.length} independent retailer stores: ${retailers.map((r) => r.name).join(', ')}\n`);

  console.log('[1] The order: 250 bolts');
  for (const line of BILL_OF_MATERIALS) console.log(`    ${String(line.quantity).padStart(4)} x ${line.label}`);
  console.log('');

  // ---- 2. Ask every retailer what it has (read-only) ----------------------
  console.log('[2] Asking each retailer for listings and live stock...');
  const listings = [];
  for (const retailer of retailers) {
    const found = await readCatalog(retailer);
    listings.push(...found);
    console.log(`    ${retailer.name.padEnd(13)} ${found.length} listings`);
  }
  console.log('');

  // ---- 3. Match listings to the spec --------------------------------------
  console.log('[3] Matching listings to the exact spec...');
  const offersByLine = new Map();
  for (const line of BILL_OF_MATERIALS) {
    const offers = [];
    const refused = [];
    for (const listing of listings) {
      if (listing.thread !== line.spec.thread) continue;
      const reason = mismatch(listing, line.spec);
      if (reason) refused.push({ listing, reason });
      else if (listing.packsInStock > 0) offers.push(listing);
    }
    offers.sort((a, b) => a.packPrice / a.packSize - b.packPrice / b.packSize);
    offersByLine.set(line, offers);

    console.log(`    ${line.label} (need ${line.quantity})`);
    for (const offer of offers) {
      const each = (offer.packPrice / offer.packSize / 100).toFixed(3);
      const pack = offer.packSize > 1 ? `pack of ${offer.packSize} at ${dollars(offer.packPrice)}` : 'sold singly';
      const units = offer.packsInStock * offer.packSize;
      console.log(`      match   ${offer.retailer.padEnd(13)} $${each} each, ${pack}, ${units} in stock`);
    }
    for (const { listing, reason } of refused) {
      console.log(`      refused ${listing.retailer.padEnd(13)} ${listing.title}: ${reason}`);
    }
  }
  console.log('');

  // ---- 4. Find the cheapest split -----------------------------------------
  console.log('[4] Pricing every combination of retailers (discounts and shipping included)...');
  const names = retailers.map((r) => r.name);
  let best = null;
  const bestBySize = new Map();
  for (const combo of combinations(names)) {
    const plan = await planWith(new Set(combo), retailers, offersByLine);
    if (!plan) continue;
    // A combination may leave a retailer unused; count the ones actually bought from.
    const size = plan.carts.length;
    if (!bestBySize.has(size) || plan.total < bestBySize.get(size).total) bestBySize.set(size, plan);
    if (!best || plan.total < best.total) best = plan;
  }
  if (!best) throw new Error('No combination of retailers can fill this order.');
  for (let size = 1; size <= names.length; size++) {
    const plan = bestBySize.get(size);
    if (!plan) continue; // no cheapest split buys from exactly this many
    const label = `${size} retailer${size === 1 ? ' ' : 's'}`;
    const who = plan.carts.map((cart) => cart.retailer.name).join(' + ');
    console.log(`    ${label}  ${dollars(plan.total).padStart(8)}  ${who}${plan === best ? '   <- cheapest' : ''}`);
  }
  console.log('');

  // ---- 5. Build the carts, and stop ---------------------------------------
  console.log('[5] Building the carts (no reservation, no checkout)...\n');
  let grandTotal = 0;
  for (const { retailer, picks, quote } of best.carts) {
    const cart = await retailer.store.carts.create({
      customerEmail: 'ben@example.com',
      customerName: `${SHIP_TO.firstName} ${SHIP_TO.lastName}`,
      currency: 'USD',
    });
    for (const pick of picks) {
      await retailer.store.carts.addItemExact(cart.id, {
        productId: pick.offer.productId,
        sku: pick.offer.sku,
        name: pick.offer.title,
        quantity: pick.packs,
        unitPrice: (pick.offer.packPrice / 100).toFixed(2),
        requiresShipping: true,
      });
    }
    await retailer.store.carts.setShipping(cart.id, {
      shippingAddress: SHIP_TO,
      shippingMethod: 'ground',
      shippingAmount: Number(retailer.shippingRate),
    });
    const priced = await retailer.store.promotions.applyToCart(cart.id);
    // applyToCart writes merchandise discounts onto the cart but not a waived
    // shipping charge, so carry the shipping it priced back onto the cart.
    if (cents(priced.finalShippingExact) !== cents(retailer.shippingRate)) {
      await retailer.store.carts.setShipping(cart.id, {
        shippingAddress: SHIP_TO,
        shippingMethod: 'ground',
        shippingAmount: Number(priced.finalShippingExact),
      });
    }
    const built = await retailer.store.carts.get(cart.id);

    // The cart the retailer's engine built must cost what the plan quoted.
    if (cents(built.grandTotalExact) !== quote.total) {
      throw new Error(`${retailer.name}: cart total ${built.grandTotalExact} does not match the quote ${dollars(quote.total)}`);
    }
    grandTotal += cents(built.grandTotalExact);

    console.log(`    ${retailer.name}  ${built.cartNumber}  status: ${built.status}`);
    for (const pick of picks) {
      const units = pick.packs * pick.offer.packSize;
      const packs = pick.offer.packSize > 1 ? `${pick.packs} x pack of ${pick.offer.packSize}` : `${pick.packs} singles`;
      console.log(`      ${String(units).padStart(4)} x ${pick.line.label}  (${pick.offer.sku}, ${packs})  ${dollars(pick.packs * pick.offer.packPrice)}`);
    }
    console.log(`      merchandise ${dollars(cents(built.subtotalExact))}, discount -${dollars(cents(built.discountAmountExact))}, shipping ${dollars(cents(built.shippingAmountExact))}`);
    if (quote.applied.length) console.log(`      applied: ${quote.applied.join(', ')}`);
    console.log(`      cart total ${dollars(cents(built.grandTotalExact))}\n`);

    // Building a cart must not have taken stock off the shelf.
    for (const pick of picks) {
      const stock = await retailer.store.inventory.getStock(pick.offer.sku);
      if (Number(stock.totalAllocated) !== 0) throw new Error(`${retailer.name}: ${pick.offer.sku} was reserved`);
    }
    if ((await retailer.store.orders.count()) !== 0) throw new Error(`${retailer.name}: an order was created`);
  }

  // ---- Summary -------------------------------------------------------------
  console.log('[6] Result');
  for (const line of BILL_OF_MATERIALS) {
    const got = best.carts
      .flatMap((cart) => cart.picks)
      .filter((pick) => pick.line === line)
      .reduce((sum, pick) => sum + pick.packs * pick.offer.packSize, 0);
    const extra = got > line.quantity ? ` (${got - line.quantity} spare, from pack sizes)` : '';
    console.log(`    ${line.label}: ${got} of ${line.quantity}${extra}`);
  }
  console.log(`    ${best.carts.length} carts ready for approval, ${dollars(grandTotal)} delivered`);
  console.log('    Orders placed: 0. Stock reserved: 0. Nothing has been paid.');

  console.log('\n=== Multi-Merchant Cart Plan Example Complete ===');
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
