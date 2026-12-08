/**
 * Country-Specific Statutory Fiscal E-Invoicing Engine for StateSet iCommerce.
 *
 * Pure-JavaScript, zero-dependency, pure-BigInt fiscal document generators
 * covering global mandatory e-invoicing standards:
 *
 * - `ubl` / `xrechnung`: EN 16931 / UBL 2.1 / XRechnung 3.0 XML (EU / DACH)
 * - `fatturapa`:         Italy SDI FatturaPA v1.2.1 XML (FPR12)
 * - `cfdi`:              Mexico SAT CFDI 4.0 XML
 * - `nfe`:               Brazil SEFAZ NF-e 4.00 XML
 * - `india-irn`:         India NIC GST e-Invoice IRN JSON (v1.1, CGST+SGST vs IGST)
 * - `zatca-phase2`:      Saudi Arabia ZATCA Phase 2 Signed UBL 2.1 XML (PIH, ICV, Hash, TLV QR)
 */

import crypto from 'node:crypto';
import { currencyMinorDecimals, formatScaledDecimal, parseDecimalToScaled } from './storefront.js';
import {
  buildZatcaPhase1TlvBase64,
  computeIndiaGstBreakdown,
  renderUbl21EInvoiceXml,
} from './regional-compliance.js';

export const EINVOICE_FORMATS = Object.freeze({
  ubl: Object.freeze({
    id: 'ubl',
    name: 'EN 16931 / UBL 2.1',
    regions: ['eu', 'dach'],
    contentType: 'application/xml; charset=utf-8',
    extension: 'xml',
  }),
  xrechnung: Object.freeze({
    id: 'xrechnung',
    name: 'XRechnung 3.0 (Germany)',
    regions: ['dach'],
    contentType: 'application/xml; charset=utf-8',
    extension: 'xml',
  }),
  fatturapa: Object.freeze({
    id: 'fatturapa',
    name: 'Italy FatturaPA v1.2.1 (SDI)',
    regions: ['eu'],
    contentType: 'application/xml; charset=utf-8',
    extension: 'xml',
  }),
  cfdi: Object.freeze({
    id: 'cfdi',
    name: 'Mexico SAT CFDI 4.0',
    regions: ['latam'],
    contentType: 'application/xml; charset=utf-8',
    extension: 'xml',
  }),
  nfe: Object.freeze({
    id: 'nfe',
    name: 'Brazil SEFAZ NF-e 4.00',
    regions: ['latam'],
    contentType: 'application/xml; charset=utf-8',
    extension: 'xml',
  }),
  'india-irn': Object.freeze({
    id: 'india-irn',
    name: 'India NIC GST e-Invoice IRN v1.1 (JSON)',
    regions: ['india'],
    contentType: 'application/json; charset=utf-8',
    extension: 'json',
  }),
  'zatca-phase2': Object.freeze({
    id: 'zatca-phase2',
    name: 'Saudi ZATCA Phase 2 Signed UBL 2.1',
    regions: ['mena'],
    contentType: 'application/xml; charset=utf-8',
    extension: 'xml',
  }),
});

export function listEInvoiceFormats() {
  return Object.values(EINVOICE_FORMATS);
}

function escapeXml(value) {
  return String(value ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&apos;');
}

function computeExactInvoiceTotals(
  order,
  { defaultCurrency = 'EUR', taxRateBps = 0, pricesIncludeTax = true } = {},
) {
  const currency = String(order?.currency || defaultCurrency || 'EUR')
    .trim()
    .toUpperCase();
  const decimals = currencyMinorDecimals(currency);
  const rawTotal = String(order?.totalAmountExact ?? order?.totalAmount ?? '0');
  const totalScaled = parseDecimalToScaled(rawTotal, 'invoiceTotal');
  const bps = Math.max(0, Math.min(5000, Number.parseInt(String(taxRateBps || 0), 10) || 0));
  const taxScaled =
    bps > 0
      ? pricesIncludeTax
        ? (totalScaled * BigInt(bps) + (10_000n + BigInt(bps)) / 2n) / (10_000n + BigInt(bps))
        : (totalScaled * BigInt(bps) + 5_000n) / 10_000n
      : 0n;
  const netScaled = pricesIncludeTax ? totalScaled - taxScaled : totalScaled;
  const grossScaled = pricesIncludeTax ? totalScaled : totalScaled + taxScaled;
  return {
    currency,
    decimals,
    bps,
    taxPctStr: (bps / 100).toFixed(2),
    netScaled,
    taxScaled,
    grossScaled,
    net: formatScaledDecimal(netScaled, decimals),
    tax: formatScaledDecimal(taxScaled, decimals),
    gross: formatScaledDecimal(grossScaled, decimals),
  };
}

function getBuyerDisplayName(customer) {
  if (!customer) return 'Customer';
  return (
    `${customer.firstName || ''} ${customer.lastName || ''}`.trim() || customer.email || 'Customer'
  );
}

/**
 * Italy SDI FatturaPA v1.2.1 XML (`FPR12` B2B/B2C electronic invoice).
 */
export function renderItalyFatturaPaXml({
  storeName,
  sellerTaxId = 'IT01234567890',
  order,
  customer = null,
  buyerTaxId = null,
  sdiRecipientCode = '0000000',
  taxRateBps = 2200,
  pricesIncludeTax = true,
}) {
  const orderRef = String(order.orderNumber || order.id || 'INV-1');
  const issueDate = String(order.createdAt || new Date().toISOString()).slice(0, 10);
  const totals = computeExactInvoiceTotals(order, {
    defaultCurrency: 'EUR',
    taxRateBps,
    pricesIncludeTax,
  });
  const cleanVat = String(sellerTaxId || 'IT01234567890')
    .replace(/^IT/i, '')
    .replace(/[^A-Za-z0-9]/g, '')
    .slice(0, 28);
  const buyerName = getBuyerDisplayName(customer);
  const items =
    Array.isArray(order.items) && order.items.length > 0
      ? order.items
      : [{ sku: 'ITEM', name: `Order ${orderRef}`, quantity: 1, unitPrice: totals.net }];

  const linesXml = items
    .map((it, idx) => {
      const qty = Math.max(1, Number.parseInt(String(it.quantity ?? 1), 10) || 1);
      const unitScaled = parseDecimalToScaled(
        String(it.unitPriceExact ?? it.unitPrice ?? '0'),
        'unitPrice',
      );
      const lineScaled = unitScaled * BigInt(qty);
      return `      <DettaglioLinee>
        <NumeroLinea>${idx + 1}</NumeroLinea>
        <Descrizione>${escapeXml(it.name || it.sku || 'Prodotto')}</Descrizione>
        <Quantita>${qty}.00</Quantita>
        <PrezzoUnitario>${formatScaledDecimal(unitScaled, totals.decimals)}</PrezzoUnitario>
        <PrezzoTotale>${formatScaledDecimal(lineScaled, totals.decimals)}</PrezzoTotale>
        <AliquotaIVA>${totals.taxPctStr}</AliquotaIVA>
      </DettaglioLinee>`;
    })
    .join('\n');

  return `<?xml version="1.0" encoding="UTF-8"?>
<p:FatturaElettronica versione="FPR12" xmlns:ds="http://www.w3.org/2000/09/xmldsig#" xmlns:p="http://ivaservizi.agenziaentrate.gov.it/docs/xsd/fatture/v1.2">
  <FatturaElettronicaHeader>
    <DatiTrasmissione>
      <IdTrasmittente><IdPaese>IT</IdPaese><IdCodice>${escapeXml(cleanVat)}</IdCodice></IdTrasmittente>
      <ProgressivoInvio>${escapeXml(orderRef.replace(/[^A-Za-z0-9]/g, '').slice(0, 10) || '00001')}</ProgressivoInvio>
      <FormatoTrasmissione>FPR12</FormatoTrasmissione>
      <CodiceDestinatario>${escapeXml(String(sdiRecipientCode || '0000000').slice(0, 7))}</CodiceDestinatario>
    </DatiTrasmissione>
    <CedentePrestatore>
      <DatiAnagrafici>
        <IdFiscaleIVA><IdPaese>IT</IdPaese><IdCodice>${escapeXml(cleanVat)}</IdCodice></IdFiscaleIVA>
        <Anagrafica><Denominazione>${escapeXml(storeName || 'StateSet Store')}</Denominazione></Anagrafica>
        <RegimeFiscale>RF01</RegimeFiscale>
      </DatiAnagrafici>
    </CedentePrestatore>
    <CessionarioCommittente>
      <DatiAnagrafici>
        ${buyerTaxId ? `<CodiceFiscale>${escapeXml(buyerTaxId)}</CodiceFiscale>` : ''}
        <Anagrafica><Denominazione>${escapeXml(buyerName)}</Denominazione></Anagrafica>
      </DatiAnagrafici>
    </CessionarioCommittente>
  </FatturaElettronicaHeader>
  <FatturaElettronicaBody>
    <DatiGenerali>
      <DatiGeneraliDocumento>
        <TipoDocumento>TD01</TipoDocumento>
        <Divisa>${escapeXml(totals.currency)}</Divisa>
        <Data>${escapeXml(issueDate)}</Data>
        <Numero>${escapeXml(orderRef)}</Numero>
        <ImportoTotaleDocumento>${totals.gross}</ImportoTotaleDocumento>
      </DatiGeneraliDocumento>
    </DatiGenerali>
    <DatiBeniServizi>
${linesXml}
      <DatiRiepilogo>
        <AliquotaIVA>${totals.taxPctStr}</AliquotaIVA>
        <ImponibileImporto>${totals.net}</ImponibileImporto>
        <Imposta>${totals.tax}</Imposta>
        <EsigibilitaIVA>I</EsigibilitaIVA>
      </DatiRiepilogo>
    </DatiBeniServizi>
  </FatturaElettronicaBody>
</p:FatturaElettronica>
`;
}

/**
 * Mexico SAT CFDI 4.0 XML (`cfdi:Comprobante Version="4.0"`).
 */
export function renderMexicoCfdi40Xml({
  storeName,
  sellerTaxId = 'XAXX010101000',
  order,
  customer = null,
  buyerTaxId = 'XAXX010101000',
  postalCode = '06600',
  taxRateBps = 1600,
  pricesIncludeTax = true,
}) {
  const orderRef = String(order.orderNumber || order.id || 'CFDI-1');
  const issueTimestamp = String(order.createdAt || new Date().toISOString()).slice(0, 19);
  const totals = computeExactInvoiceTotals(order, {
    defaultCurrency: 'MXN',
    taxRateBps,
    pricesIncludeTax,
  });
  const taxRateDec6 = (totals.bps / 10000).toFixed(6);
  const buyerName = getBuyerDisplayName(customer).toUpperCase();
  const items =
    Array.isArray(order.items) && order.items.length > 0
      ? order.items
      : [{ sku: '01010101', name: `Pedido ${orderRef}`, quantity: 1, unitPrice: totals.net }];

  const conceptosXml = items
    .map((it) => {
      const qty = Math.max(1, Number.parseInt(String(it.quantity ?? 1), 10) || 1);
      const unitScaled = parseDecimalToScaled(
        String(it.unitPriceExact ?? it.unitPrice ?? '0'),
        'unitPrice',
      );
      const lineScaled = unitScaled * BigInt(qty);
      return `    <cfdi:Concepto ClaveProdServ="01010101" NoIdentificacion="${escapeXml(it.sku || 'SKU')}" Cantidad="${qty}" ClaveUnidad="H87" Descripcion="${escapeXml(it.name || it.sku || 'Producto')}" ValorUnitario="${formatScaledDecimal(unitScaled, totals.decimals)}" Importe="${formatScaledDecimal(lineScaled, totals.decimals)}" ObjetoImp="02" />`;
    })
    .join('\n');

  return `<?xml version="1.0" encoding="UTF-8"?>
<cfdi:Comprobante xmlns:cfdi="http://www.sat.gob.mx/cfd/4" Version="4.0" Folio="${escapeXml(orderRef)}" Fecha="${escapeXml(issueTimestamp)}" FormaPago="03" SubTotal="${totals.net}" Moneda="${escapeXml(totals.currency)}" Total="${totals.gross}" TipoDeComprobante="I" Exportacion="01" MetodoPago="PUE" LugarExpedicion="${escapeXml(postalCode)}">
  <cfdi:Emisor Rfc="${escapeXml(String(sellerTaxId || 'XAXX010101000').toUpperCase())}" Nombre="${escapeXml(String(storeName || 'STATESET STORE').toUpperCase())}" RegimenFiscal="601" />
  <cfdi:Receptor Rfc="${escapeXml(String(buyerTaxId || 'XAXX010101000').toUpperCase())}" Nombre="${escapeXml(buyerName)}" DomicilioFiscalReceptor="${escapeXml(postalCode)}" RegimenFiscalReceptor="616" UsoCFDI="S01" />
  <cfdi:Conceptos>
${conceptosXml}
  </cfdi:Conceptos>
  <cfdi:Impuestos TotalImpuestosTrasladados="${totals.tax}">
    <cfdi:Traslados>
      <cfdi:Traslado Base="${totals.net}" Impuesto="002" TipoFactor="Tasa" TasaOCuota="${taxRateDec6}" Importe="${totals.tax}" />
    </cfdi:Traslados>
  </cfdi:Impuestos>
</cfdi:Comprobante>
`;
}

/**
 * Brazil SEFAZ NF-e 4.00 XML (`NFe` / `infNFe versao="4.00"`).
 */
export function renderBrazilNfe400Xml({
  storeName,
  sellerTaxId = '12345678000195',
  order,
  customer = null,
  buyerTaxId = null,
  taxRateBps = 1800,
  pricesIncludeTax = true,
}) {
  const orderRef = String(order.orderNumber || order.id || '1');
  const nNf = orderRef.replace(/[^0-9]/g, '').slice(0, 9) || '1';
  const dhEmi = String(order.createdAt || new Date().toISOString());
  const totals = computeExactInvoiceTotals(order, {
    defaultCurrency: 'BRL',
    taxRateBps,
    pricesIncludeTax,
  });
  const cnpj = String(sellerTaxId || '12345678000195')
    .replace(/[^0-9]/g, '')
    .padStart(14, '0')
    .slice(0, 14);
  const buyerDigits = String(buyerTaxId || '').replace(/[^0-9]/g, '');
  const buyerDocTag =
    buyerDigits.length === 14
      ? `<CNPJ>${buyerDigits}</CNPJ>`
      : buyerDigits.length === 11
        ? `<CPF>${buyerDigits}</CPF>`
        : '';
  const buyerName = getBuyerDisplayName(customer);
  const items =
    Array.isArray(order.items) && order.items.length > 0
      ? order.items
      : [{ sku: 'SKU-1', name: `Pedido ${orderRef}`, quantity: 1, unitPrice: totals.gross }];

  const detXml = items
    .map((it, idx) => {
      const qty = Math.max(1, Number.parseInt(String(it.quantity ?? 1), 10) || 1);
      const unitScaled = parseDecimalToScaled(
        String(it.unitPriceExact ?? it.unitPrice ?? '0'),
        'unitPrice',
      );
      const lineScaled = unitScaled * BigInt(qty);
      return `    <det nItem="${idx + 1}">
      <prod>
        <cProd>${escapeXml(it.sku || `ITEM-${idx + 1}`)}</cProd>
        <cEAN>SEM GTIN</cEAN>
        <xProd>${escapeXml(it.name || it.sku || 'Produto')}</xProd>
        <NCM>00000000</NCM>
        <CFOP>5102</CFOP>
        <uCom>UN</uCom>
        <qCom>${qty}.0000</qCom>
        <vUnCom>${formatScaledDecimal(unitScaled, totals.decimals)}</vUnCom>
        <vProd>${formatScaledDecimal(lineScaled, totals.decimals)}</vProd>
        <indTot>1</indTot>
      </prod>
      <imposto>
        <ICMS><ICMS00><orig>0</orig><CST>00</CST><modBC>3</modBC><vBC>${formatScaledDecimal(lineScaled, totals.decimals)}</vBC><pICMS>${totals.taxPctStr}</pICMS></ICMS00></ICMS>
      </imposto>
    </det>`;
    })
    .join('\n');

  const chNfe = crypto
    .createHash('sha256')
    .update(`${cnpj}:${nNf}:${dhEmi}:${totals.gross}`)
    .digest('hex')
    .replace(/[^0-9]/g, '')
    .padEnd(44, '0')
    .slice(0, 44);

  return `<?xml version="1.0" encoding="UTF-8"?>
<NFe xmlns="http://www.portalfiscal.inf.br/nfe">
  <infNFe Id="NFe${chNfe}" versao="4.00">
    <ide>
      <cUF>35</cUF>
      <natOp>VENDA DE MERCADORIA</natOp>
      <mod>55</mod>
      <serie>1</serie>
      <nNF>${escapeXml(nNf)}</nNF>
      <dhEmi>${escapeXml(dhEmi)}</dhEmi>
      <tpNF>1</tpNF>
      <idDest>1</idDest>
      <tpAmb>2</tpAmb>
      <finNFe>1</finNFe>
      <indFinal>1</indFinal>
    </ide>
    <emit>
      <CNPJ>${cnpj}</CNPJ>
      <xNome>${escapeXml(storeName || 'StateSet Store')}</xNome>
      <CRT>3</CRT>
    </emit>
    <dest>
      ${buyerDocTag}
      <xNome>${escapeXml(buyerName)}</xNome>
    </dest>
${detXml}
    <total>
      <ICMSTot>
        <vBC>${totals.net}</vBC>
        <vICMS>${totals.tax}</vICMS>
        <vProd>${totals.gross}</vProd>
        <vNF>${totals.gross}</vNF>
      </ICMSTot>
    </total>
  </infNFe>
</NFe>
`;
}

/**
 * India NIC GST e-Invoice IRN JSON (Schema v1.1 with exact BigInt CGST+SGST vs IGST).
 */
export function buildIndiaEInvoiceIrnJson({
  storeName,
  sellerTaxId = '27AABCS1429B1Z5',
  sellerState = 'MH',
  buyerState = null,
  buyerTaxId = 'URP',
  order,
  customer = null,
  taxRateBps = 1800,
  pricesIncludeTax = true,
}) {
  const orderRef = String(order.orderNumber || order.id || 'INV-1').slice(0, 16);
  const isoDate = String(order.createdAt || new Date().toISOString()).slice(0, 10);
  const [yyyy, mm, dd] = isoDate.split('-');
  const indianDate = `${dd}/${mm}/${yyyy}`;
  const totals = computeExactInvoiceTotals(order, {
    defaultCurrency: 'INR',
    taxRateBps,
    pricesIncludeTax,
  });
  const cleanSellerGstin = String(sellerTaxId || '27AABCS1429B1Z5')
    .trim()
    .toUpperCase();
  const cleanSellerState = String(sellerState || 'MH')
    .trim()
    .toUpperCase();
  const cleanBuyerState = String(buyerState || cleanSellerState)
    .trim()
    .toUpperCase();
  const gst = computeIndiaGstBreakdown({
    taxAmount: totals.tax,
    sellerState: cleanSellerState,
    buyerState: cleanBuyerState,
    currency: 'INR',
  });
  const irn = crypto
    .createHash('sha256')
    .update(`${cleanSellerGstin}|${orderRef}|${indianDate}|${totals.gross}`)
    .digest('hex');

  const items =
    Array.isArray(order.items) && order.items.length > 0
      ? order.items
      : [{ sku: 'ITEM', name: `Order ${orderRef}`, quantity: 1, unitPrice: totals.net }];

  const itemList = items.map((it, idx) => {
    const qty = Math.max(1, Number.parseInt(String(it.quantity ?? 1), 10) || 1);
    const unitScaled = parseDecimalToScaled(
      String(it.unitPriceExact ?? it.unitPrice ?? '0'),
      'unitPrice',
    );
    const lineScaled = unitScaled * BigInt(qty);
    return {
      SlNo: String(idx + 1),
      PrdDesc: String(it.name || it.sku || 'Goods'),
      IsServc: 'N',
      HsnCd: '999999',
      Qty: qty,
      Unit: 'NOS',
      UnitPrice: formatScaledDecimal(unitScaled, 2),
      TotAmt: formatScaledDecimal(lineScaled, 2),
      AssAmt: formatScaledDecimal(lineScaled, 2),
      GstRt: Number(totals.taxPctStr),
    };
  });

  return {
    Version: '1.1',
    Irn: irn,
    TranDtls: {
      TaxSch: 'GST',
      SupTyp: buyerTaxId && buyerTaxId !== 'URP' ? 'B2B' : 'B2C',
      RegRev: 'N',
    },
    DocDtls: {
      Typ: 'INV',
      No: orderRef,
      Dt: indianDate,
    },
    SellerDtls: {
      Gstin: cleanSellerGstin,
      LglNm: String(storeName || 'StateSet Store'),
      Stcd: cleanSellerState,
    },
    BuyerDtls: {
      Gstin: String(buyerTaxId || 'URP')
        .trim()
        .toUpperCase(),
      LglNm: getBuyerDisplayName(customer),
      Pos: cleanBuyerState,
      Stcd: cleanBuyerState,
    },
    ItemList: itemList,
    ValDtls: {
      AssVal: totals.net,
      CgstVal: gst.cgstAmount,
      SgstVal: gst.sgstAmount,
      IgstVal: gst.igstAmount,
      TotInvVal: totals.gross,
      GstMode: gst.mode,
      Currency: 'INR',
    },
  };
}

/**
 * Saudi Arabia ZATCA Phase 2 Signed UBL 2.1 XML
 * (includes `UBLExtensions` cryptographic signature block, Invoice Hash, ICV, PIH, and TLV QR).
 */
export function renderZatcaPhase2UblXml({
  storeName,
  sellerTaxId = '300000000000003',
  order,
  customer = null,
  buyerTaxId = null,
  taxRateBps = 1500,
  pricesIncludeTax = true,
  icv = 1,
  previousInvoiceHash = 'NWZlY2ViNjZmZmM4NmYzOGQ5NTI3ODZjNmQ2OTZjNzljMmRiYzIzOWRkNGU5MWI0NjcyOWQ3M2EyN2ZiNTdlOQ==',
  signingKey = null,
  receiptDigest = null,
}) {
  const orderRef = String(order.orderNumber || order.id || 'INV-1');
  const issueIso = String(order.createdAt || new Date().toISOString());
  const issueDate = issueIso.slice(0, 10);
  const issueTime = issueIso.length >= 19 ? `${issueIso.slice(11, 19)}Z` : '00:00:00Z';
  const totals = computeExactInvoiceTotals(order, {
    defaultCurrency: 'SAR',
    taxRateBps,
    pricesIncludeTax,
  });
  const invoiceUuid = String(order.id || crypto.randomUUID());
  const canonicalPayload = `${sellerTaxId}|${orderRef}|${invoiceUuid}|${issueDate}|${totals.gross}|${totals.tax}|${icv}|${previousInvoiceHash}`;
  const invoiceHashB64 = crypto.createHash('sha256').update(canonicalPayload).digest('base64');
  const signatureValueB64 = signingKey
    ? crypto.createHmac('sha256', String(signingKey)).update(invoiceHashB64).digest('base64')
    : crypto
        .createHash('sha256')
        .update(`zatca-phase2-envelope:${invoiceHashB64}`)
        .digest('base64');

  const zatcaQr = buildZatcaPhase1TlvBase64({
    sellerName: storeName || 'StateSet Store',
    vatNumber: String(sellerTaxId || '300000000000003'),
    timestampIso: issueIso,
    totalWithVat: totals.gross,
    vatTotal: totals.tax,
  });

  const baseUbl = renderUbl21EInvoiceXml({
    storeName,
    sellerTaxId,
    sellerCountry: 'SA',
    order: { ...order, currency: totals.currency },
    customer,
    buyerTaxId,
    taxRateBps: totals.bps,
    pricesIncludeTax,
    receiptDigest,
  });

  const zatcaHeaderInjection = `  <ext:UBLExtensions xmlns:ext="urn:oasis:names:specification:ubl:schema:xsd:CommonExtensionComponents-2">
    <ext:UBLExtension>
      <ext:ExtensionURI>urn:oasis:names:specification:ubl:dsig:enveloped:xades</ext:ExtensionURI>
      <ext:ExtensionContent>
        <sig:UBLDocumentSignatures xmlns:sig="urn:oasis:names:specification:ubl:schema:xsd:CommonSignatureComponents-2" xmlns:sac="urn:oasis:names:specification:ubl:schema:xsd:SignatureAggregateComponents-2" xmlns:ds="http://www.w3.org/2000/09/xmldsig#">
          <sac:SignatureInformation>
            <cbc:ID>urn:oasis:names:specification:ubl:signature:1</cbc:ID>
            <ds:Signature Id="signature">
              <ds:SignedInfo>
                <ds:Reference Id="invoiceSignedData" URI="">
                  <ds:DigestMethod Algorithm="http://www.w3.org/2001/04/xmlenc#sha256" />
                  <ds:DigestValue>${escapeXml(invoiceHashB64)}</ds:DigestValue>
                </ds:Reference>
              </ds:SignedInfo>
              <ds:SignatureValue>${escapeXml(signatureValueB64)}</ds:SignatureValue>
            </ds:Signature>
          </sac:SignatureInformation>
        </sig:UBLDocumentSignatures>
      </ext:ExtensionContent>
    </ext:UBLExtension>
  </ext:UBLExtensions>
  <cbc:ProfileID>reporting:1.0</cbc:ProfileID>
  <cbc:UUID>${escapeXml(invoiceUuid)}</cbc:UUID>
  <cbc:IssueTime>${escapeXml(issueTime)}</cbc:IssueTime>
  <cac:AdditionalDocumentReference>
    <cbc:ID>ICV</cbc:ID>
    <cbc:UUID>${Math.max(1, Number.parseInt(String(icv || 1), 10) || 1)}</cbc:UUID>
  </cac:AdditionalDocumentReference>
  <cac:AdditionalDocumentReference>
    <cbc:ID>PIH</cbc:ID>
    <cac:Attachment>
      <cbc:EmbeddedDocumentBinaryObject mimeCode="text/plain">${escapeXml(previousInvoiceHash)}</cbc:EmbeddedDocumentBinaryObject>
    </cac:Attachment>
  </cac:AdditionalDocumentReference>
  <cac:AdditionalDocumentReference>
    <cbc:ID>QR</cbc:ID>
    <cac:Attachment>
      <cbc:EmbeddedDocumentBinaryObject mimeCode="text/plain">${escapeXml(zatcaQr)}</cbc:EmbeddedDocumentBinaryObject>
    </cac:Attachment>
  </cac:AdditionalDocumentReference>`;

  return baseUbl.replace(
    '  <cbc:CustomizationID>urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0</cbc:CustomizationID>',
    `${zatcaHeaderInjection}\n  <cbc:CustomizationID>urn:zatca:phase2:ubl2.1</cbc:CustomizationID>`,
  );
}

/**
 * Unified regional e-invoice dispatcher across all 7 global fiscal standards.
 */
export function renderRegionalEInvoice(format = 'ubl', params = {}) {
  const key = String(format || 'ubl')
    .trim()
    .toLowerCase();
  const orderRef = String(params.order?.orderNumber || params.order?.id || 'order').replace(
    /[^A-Za-z0-9._-]/g,
    '_',
  );

  if (key === 'ubl' || key === 'xrechnung') {
    const xml = renderUbl21EInvoiceXml(params);
    return {
      format: key,
      contentType: 'application/xml; charset=utf-8',
      extension: 'xml',
      filename: `e-invoice-${key}-${orderRef}.xml`,
      body: xml,
    };
  }
  if (key === 'fatturapa') {
    return {
      format: 'fatturapa',
      contentType: 'application/xml; charset=utf-8',
      extension: 'xml',
      filename: `fatturapa-${orderRef}.xml`,
      body: renderItalyFatturaPaXml(params),
    };
  }
  if (key === 'cfdi') {
    return {
      format: 'cfdi',
      contentType: 'application/xml; charset=utf-8',
      extension: 'xml',
      filename: `cfdi40-${orderRef}.xml`,
      body: renderMexicoCfdi40Xml(params),
    };
  }
  if (key === 'nfe') {
    return {
      format: 'nfe',
      contentType: 'application/xml; charset=utf-8',
      extension: 'xml',
      filename: `nfe400-${orderRef}.xml`,
      body: renderBrazilNfe400Xml(params),
    };
  }
  if (key === 'india-irn') {
    const jsonObj = buildIndiaEInvoiceIrnJson(params);
    return {
      format: 'india-irn',
      contentType: 'application/json; charset=utf-8',
      extension: 'json',
      filename: `india-einvoice-irn-${orderRef}.json`,
      body: `${JSON.stringify(jsonObj, null, 2)}\n`,
      json: jsonObj,
    };
  }
  if (key === 'zatca-phase2') {
    return {
      format: 'zatca-phase2',
      contentType: 'application/xml; charset=utf-8',
      extension: 'xml',
      filename: `zatca-phase2-${orderRef}.xml`,
      body: renderZatcaPhase2UblXml(params),
    };
  }

  throw new Error(
    `Unsupported e-invoice format "${format}". Expected one of: ${Object.keys(EINVOICE_FORMATS).join(', ')}.`,
  );
}
