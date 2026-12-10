// Contract operations use a signer supplied to the provider, never a caller-selected private key.
// Purchase and bank off-ramp need the operator's provisioned VES demo and payout bridge.
import { keccak256, toUtf8Bytes, getAddress, Contract, Interface } from 'ethers';
import { hostEffectDigest } from '../kernel-host-digest.js';

const abi = [
  'function dispute(bytes32 orderId,bytes32 reasonHash)',
  'function resolveDispute(bytes32 orderId,bool inFavorOfSeller)',
  'function release(bytes32 orderId)',
  'function refund(bytes32 orderId)',
  'function sweepYield(address token,address recipient)',
  'function statusOf(bytes32 id) view returns(uint8)',
  'event YieldSwept(address indexed token,address indexed recipient,uint256 amount)',
  'function yieldAvailable(address token) view returns(uint256)',
  'function orders(bytes32 id) view returns(address buyer,address seller,address token,uint128 amount,uint64 lockedAt,uint64 deliveredAt,uint64 deliveryDeadline,uint64 confirmationWindow,bytes32 deliveryReceiptHash,uint8 status)',
];
const escrowEvents = new Interface(abi);
const actionByName = {
  agent_receipt_dispute: ['buyer', 'dispute', 3],
  agent_receipt_refund: ['buyer', 'refund', 5],
  agent_receipt_release: ['seller', 'release', 4],
  agent_receipt_resolve: ['operator', 'resolveDispute', null],
  agent_receipt_sweep_yield: ['operator', 'sweepYield', null],
};
export function agentReceiptHostOperations({
  escrowAddress,
  chainId,
  signers,
  tokenAddress,
  allowedRecipients = [],
  contractFactory = (address, signer) => new Contract(address, abi, signer),
}) {
  const escrow = getAddress(escrowAddress),
    token = getAddress(tokenAddress);
  const recipients = new Set(allowedRecipients.map(getAddress));
  const registered = {};
  for (const [command, [role, method, status]] of Object.entries(actionByName)) {
    const signer = signers?.[role];
    if (!signer) continue;
    registered[command] = async ({ args }) => {
      if (String((await signer.provider.getNetwork()).chainId) !== String(chainId))
        throw new Error('Signer network mismatch');
      const sender = getAddress(await signer.getAddress()),
        contract = contractFactory(escrow, signer);
      let values;
      if (method === 'sweepYield') {
        if (getAddress(args.token_address) !== token || !recipients.has(getAddress(args.recipient)))
          throw new Error('Yield destination outside delegated scope');
        const before = await contract.yieldAvailable(token);
        if (before === 0n)
          return {
            confirmed: true,
            reference: 'no-surplus-' + hostEffectDigest([chainId, escrow, token]).slice(0, 24),
            result: { success: true, swept: false },
          };
        values = [token, getAddress(args.recipient)];
      } else {
        const order = await contract.orders(args.order_id_hash);
        if (
          getAddress(order.token) !== token ||
          (role !== 'operator' && getAddress(order[role]) !== sender)
        )
          throw new Error('Escrow order is outside signer scope');
        values = [args.order_id_hash];
        if (method === 'dispute') values.push(keccak256(toUtf8Bytes(args.reason)));
        if (method === 'resolveDispute') values.push(args.in_favor_of_seller);
      }
      const sent = await contract[method](...values);
      const mined = await sent.wait();
      if (
        mined?.status !== 1 ||
        !mined.hash ||
        getAddress(mined.to) !== escrow ||
        getAddress(mined.from) !== sender ||
        !Number.isInteger(mined.blockNumber)
      )
        return { confirmed: false };
      if (
        method !== 'sweepYield' &&
        Number(await contract.statusOf(args.order_id_hash, { blockTag: mined.blockNumber })) !==
          (status ?? (args.in_favor_of_seller ? 4 : 5))
      )
        return { confirmed: false };
      if (
        method === 'sweepYield' &&
        !mined.logs?.some((log) => {
          if (getAddress(log.address) !== escrow) return false;
          const event = escrowEvents.parseLog(log);
          return (
            event?.name === 'YieldSwept' &&
            getAddress(event.args.token) === token &&
            getAddress(event.args.recipient) === getAddress(args.recipient) &&
            event.args.amount > 0n
          );
        })
      )
        return { confirmed: false };
      return {
        confirmed: true,
        reference: mined.hash,
        result: {
          success: true,
          transaction: mined.hash,
          block: mined.blockNumber,
          chainId: String(chainId),
          contract: escrow,
        },
      };
    };
  }
  return registered;
}
