# Formal specifications

- **TLA+** specifications of the engine's concurrent protocols, model-checked
  with TLC in CI (`TLA+ Model Checking`, run by `formal/tla/check.sh`).
- **Lean 4** proofs about its money arithmetic, checked in CI (`Lean Proofs`,
  run by `formal/lean/check.sh`).

The Lean suite also proves inventory ledger safety by induction over arbitrary
finite executions. Run both suites and their focused implementation links with:

```bash
bash formal/lean/check.sh
bash formal/tla/check.sh
cargo test -p stateset-core --lib matches_the_
cargo test -p stateset-core --test reservation_formal_conformance
cargo test -p stateset-db --lib releasing_fulfilled_reservation_does_not_free_another_hold
cargo test -p stateset-db --lib sqlite::inventory::formal_tests
cargo test -p stateset-db --test sqlite_reservation_split_atomicity
cargo test -p stateset-db --test sqlite_reservation_preview
cargo test -p stateset-db --lib kernel::replay::
cargo test -p stateset-db --lib reserved_stock_selection_matches_lean_ownership
cargo test -p stateset-db --test sqlite_receipt_promotion
cargo test -p stateset-db --test sqlite_lazy_expiry
cargo test -p stateset-db --test sqlite_shipment_atomicity
# Requires an isolated PostgreSQL test database in POSTGRES_URL:
cargo test -p stateset-db --features postgres --lib postgres_inventory_transitions_match_lean
cargo test -p stateset-db --features postgres --test postgres_reservation_preview
cargo test -p stateset-db --features postgres --test postgres_receipt_promotion
cargo test -p stateset-db --features postgres --test postgres_lazy_expiry
cargo test -p stateset-db --features postgres --test postgres_shipment_atomicity
cargo test -p stateset-db --features postgres --test postgres_migrations
```

These are proofs and model checks of specified abstractions, with selected
conformance tests. They are **not a machine-checked verification of the entire
Rust engine**, its SQL backends, external payment providers, or every API path.

The Lean runner discovers every `.lean` module and builds it in a fresh directory
in dependency order. `Audit.lean` inspects every kernel-safe compiled declaration,
including private theorems, unused helpers, definitions and unused axioms. It
rejects dependencies outside `propext`, `Classical.choice` and `Quot.sound` directly
through Lean's environment API. Unsafe compiler IR helpers are excluded because
they are not kernel proofs. The runner also treats compiler warnings as errors
and tests that private proof holes, definition holes and unused axioms are rejected.
There is no manually curated theorem list or parsing of `#print` messages.

The TLA+ runner checks an isolated source snapshot and gives Java a private
temporary directory, so overlapping runs cannot delete each other's state,
extracted standard modules, or logs. TLC extracts files such as `FiniteSets.tla`
and deletes them at JVM exit; sharing `/tmp` caused a reproduced intermittent
parser failure even with separate source snapshots. Guarded runs must finish exhaustive
checking of a nonempty state space. Broken runs must exit with TLC's invariant
violation code **and** name the intended invariant. Failed runs retain their
temporary workspace and per-configuration logs; `TLA_WORKERS` overrides the
default worker count.

## Why a model has to be able to fail

A proof about a model says nothing about code the model does not match, and a
model that cannot find a bug proves nothing at all. Every TLA+ spec therefore
checks a guarded configuration and requires a counterexample from a broken
one. The payment lifecycle has a transition golden file shared with Rust;
the inventory, x402, escrow and returns models are connected to the focused Rust
regressions named below. These are different strengths of model-to-code link.

1. **The implementation's configuration satisfies every invariant**, across
   every interleaving TLC can reach.
2. **A deliberately broken configuration violates one.** If the model ever
   stops finding the bug it was built to find, it has stopped saying anything,
   and `check.sh` reports that as a failure.
3. **Rust tests exercise the corresponding behavior.** A shared golden file
   compares the payment transition relation exactly; the newer models use
   scenario tests for their critical guards and races. Those tests do not
   establish equivalence between the models and every Rust path.

## `tla/payments/PaymentRefunds.tla` — refund reservation

A payment's refunds are separate records, and creating one **reserves**
money: its amount must fit within `amount − amount_refunded − in-flight
refunds`. That is a read-check-then-insert, so it is only safe if concurrent
creators are serialized.

| Spec action | Code |
|---|---|
| `CreateLocked` | `create_refund` — SQLite `BEGIN IMMEDIATE`; Postgres `SELECT … FROM payments WHERE id = $1 FOR UPDATE`. Also the returns path, which locks the order's payments before `create_refund_pg_tx`. |
| `ReadRemaining` + `InsertRefund` | the same check with **no** lock — what a code path that forgot it would do |
| `CompleteRefund` | `complete_refund` — refund row locked, idempotent on an already-completed refund; the payment update is guarded by `WHERE status IN (…)` and a zero-row update rolls the transaction back |
| `StartRefund`, `FailRefund`, `CancelRefund` | the refund's own lifecycle |
| `PaymentStep` | authorization, capture and dispute, via `can_transition_to` |
| `CanTransition` | `PaymentTransactionStatus::can_transition_to`, clause for clause |

**Properties** — `NoOverRefund` (completed plus reserved never exceeds the
capture), `RefundedIsSumOfCompleted`, `StatusMatchesBalance`, `TypeOK`, and
the action property `TransitionsLegal`.

**Result.** With `Locked = TRUE`, TLC explores all 3,655 reachable states
(two concurrent callers, up to three refunds, the payment lifecycle and
disputes) and finds no violation. With `Locked = FALSE` it finds an
over-refund in five steps:

```
capture 3 → w2 reads "3 remaining" → w1 reads "3 remaining"
          → w2 reserves 1 → w1 reserves 3 against its stale read
          → 4 in flight against a capture of 3
```

So the protocol as implemented is safe, and the lock is load-bearing rather
than incidental.

**Bounds.** `Amount = 3`, `MaxRefunds = 3`, two workers. TLC's result is
exhaustive *within those bounds*; the protocol has no behaviour that depends
on the specific numbers, which is the usual argument for small-scope model
checking, but it is an argument, not a proof for all sizes.

**What it does not cover.** The payment provider (a refund completes when the
code says it does); a chargeback that moves a dispute to `refunded` without a
refund record; idempotency keys; and liveness. One liveness observation the
model makes plain: a partial refund still in flight when its payment moves
`disputed → cancelled` can never complete — `cancelled` cannot reach
`partially_refunded` — so it holds its reservation until someone fails or
cancels it. That is safe (no money moves), but it is a record that needs
cleaning up.

## `tla/inventory/InventoryReservations.tla` — stock holds

One item/location starts with five units and two reservation records of two
and three units. The model interleaves reserve, confirm, partial/full fulfill,
release and expiry. `AllocatedMatchesOpen` requires the balance's allocated
quantity to equal the sum of open holds; `StockBounds` prevents overselling.
With terminal guards, TLC checks all 176 reachable states. `StockConserved`
also requires on-hand plus cumulative fulfilled units to equal initial stock.
Independent negative controls disable each guard: unsafe confirmation allows
`fulfilled → confirmed`, making a consumed row look like a live hold; unsafe
release subtracts its retained quantity from allocated stock again; unsafe
fulfilment ships a fulfilled row again. Release and fulfilment require enough
allocated stock for the subtraction, so these negative controls must consume
another hold without entering the engine's negative-delta repair or clamp.
All three must produce an `AllocatedMatchesOpen` counterexample for the runner
to pass.

The release counterexample reserves three units for `r2` and two for `r1`,
fulfills `r1`, then incorrectly releases `r1`: allocated becomes one while
`r2` still holds three. The resulting balance is nonnegative, so negative-delta
repair would not catch this error.

SQLite and Postgres use `ReservationStatus::holds_stock()` in their release
and confirm guards. The mutation-tested SQLite regression
`releasing_fulfilled_reservation_does_not_free_another_hold` checks both
terminal paths while another reservation remains live. The TLA+ result is
bounded to these two records, integral units and one location. It does not
model database repair from previously drifted balances or prove the SQL
transaction implementation.

### Unbounded Lean companion: `lean/InventoryReservations.lean`

`reachable_safe` proves, for **every** natural-number capacity, finite
reservation ledger, and finite execution admitted by `Step`:

- allocated units equal the sum of quantities in stock-holding rows;
- allocated units never exceed on-hand units;
- on-hand plus cumulative fulfilled units equals initial capacity.

`reachable_stock_bounds` derives on-hand ≤ capacity. The proof handles atomic
reserve, confirm, partial confirmation with row splitting, partial/full
fulfillment, release, expiry, and stuttering
(refused/idempotent calls). Full fulfillment retains the row's quantity but
removes its contribution to the live ledger. Separate theorems prove that
reopening a positive fulfilled row breaks the ledger, and releasing it breaks
the ledger when another allocation covers its quantity. Every kernel-safe
declaration is included in the CI axiom audit; no unfinished proof or extra
axiom is accepted.

The shared `tla/inventory/holds_stock.golden` table links Lean's `Status.isOpen`,
TLA+'s `Open`, and Rust's `ReservationStatus::holds_stock()` for all seven
current statuses. Both formal runners emit and compare the table; the Rust
`reservation_holds_stock_matches_lean_and_tla` test consumes it. This is exact
predicate conformance, not a proof of complete transition equivalence.

The executable `confirmQuantity`, `expireIfDue` and `fulfilQuantity` functions
are proved to refine `Step` and preserve `Safe`.
`InventoryTransitionsGolden.lean` computes 1,575 deterministic before/after
cases from those functions, with a proof that their starting fixtures are safe.
The matrix covers all seven statuses,
quantities 1–3, another live hold of 1–3 units, zero/partial/full/excess
confirmation amounts, and expiry before/equal to/after the supplied clock or
absent. It also includes 315 fulfilment cases with negative, zero, partial,
full and excessive quantities. SQLite and PostgreSQL run the same cases through
their actual transaction helpers at scales 0, 2 and 6:
**4,725 checks per backend**. PostgreSQL migration
080 makes inventory quantities unconstrained `NUMERIC`, preserving these finer
units. The checks compare balances,
row quantities/statuses, source identity and return outcomes. This is bounded
transition conformance, not universal Rust/SQL refinement or a concurrency test.

`lean/InventoryFulfilment.lean` models signed requests and proves the exact
acceptance condition: positive quantity, an open row, and no more than the held
quantity. It proves that refusals leave state unchanged and that fulfilment
preserves available stock for arbitrary safe starting ledgers. The database
checks compare rejection categories as well as state. For accepted calls they
also require one version increment, one exact negative shipment ledger entry,
and one fulfilment outbox event whose ID is returned by the helper. Event payloads
must carry the exact shipped and remaining quantities, reservation and location,
and new balance version. Refused calls must write no shipment or event and leave
the version unchanged. These cases start with no spare stock on open holds and
no expiry timestamp; expiry policy, already-corrupt balances, caller rollback
after SQL failures, and concurrent fulfilment are not established by this matrix.

These checks reproduced two implementation defects before the guards were fixed
in both backends: partial confirmation could split a fulfilled row into an
unbacked confirmed hold, and expiry-by-ID could subtract an already consumed
row's quantity from another hold. SQLite failed 135 confirmation cases and
27 expiry cases before the fixes. The PostgreSQL CI parity lane explicitly runs
the shared matrix; a local run without a database URL skips that live test and
must not be counted as PostgreSQL evidence.

**Abstraction boundary.** Lean appends fresh rows rather than modeling UUIDs or
TLA+'s two initially absent slots. Quantities use a common exact integral scale;
decimal parsing, overflow and rounding are outside the proof. Each step assumes
an atomic, serialized commit and initially consistent balances. Expiry selection
abstracts wall-clock time. Restocking, arbitrary stock adjustments, multiple
locations, crash recovery, and liveness are not modeled. `allocated` and
`cancelled` are represented for predicate/fixture conformance, but no transition
creates either status from the empty initial ledger.

### Reservation ownership: `lean/ReservationOwnership.lean`

The shared `plan_reserved_stock` planner selects stock by order-line ID, even
when several lines have the same SKU. The Lean executable `select` follows its
ordered greedy selection, reducing only the selected row owner's outstanding
request. `selected_per_owner` proves, for any finite row list, line ID, request
map, and natural quantities, that each line receives exactly the lesser of its
request and its own total holds. Consequences include no overship, complete
selection when a request is covered, and no consumption for an unrequested line.
`rows_bounded` preserves each row's owner and bounds its selected quantity.
`sibling_surplus_cannot_cover` establishes that another line's surplus cannot
compensate for a shortage, regardless of the shared SKU total.

`ReservationOwnershipGolden.lean` generates 2,160 fixtures: quantities 1–3,
zero through excessive requests, scales 0/2/6, whole/split/reversed holds,
same-SKU redistribution to a sibling, and foreign owners. Rust runs the actual
shared planner against all cases both before and after a prior partial shipment,
and with single or repeated line requests: **8,640 comparisons**. Selected
reservation IDs, quantities, and order must match exactly. Lean retains zero
selections to preserve row positions; the fixture consumer omits those entries
as Rust does. CI regenerates and compares the fixture file.

The `line_owned_fractional_splits_preserve_same_sku_sibling` integration tests
in both shipment-atomicity test files exercise the governed SQL path. A line's
hold is split into one micro-unit and a remainder; shipping one unit consumes
both rows exactly and leaves the same-SKU sibling untouched. Replay returns the
same receipt. Moving a micro-unit from the remaining target hold to the sibling
preserves aggregate SKU coverage but makes the next shipment refuse cleanly,
without changing the order or stock balance.

`tla/inventory/ReservationOwnership.tla` checks atomic portions against two
same-SKU lines and three holds, including a split hold, for every request pair
from 0–3. All 150 reachable guarded states satisfy the invariants.
`OwnerConservation` ties each line's shipped units to its own consumed
holds. A negative configuration allows borrowing another line's hold and must
violate that invariant even while `NoOvership` remains enforced.

These prove the selection algorithm under supplied ownership and quantity
evidence. The unbounded Lean proof does not establish every planner admission
guard, SQL locking, UUID uniqueness, receipt provenance/authenticity, expiry,
legacy unkeyed holds, decimal overflow, or liveness. The shared fixture admission
checks cover a bounded subset of those guards; the database tests establish
selected integration scenarios, not universal backend refinement.

### Shipment versus release: `lean/ShipmentRelease.lean`

Two operations on the same reservation must serialize and reread both its
status and its remaining quantity. The Lean companion to `InventoryFulfilment`
proves safety for both orders: a release after a shipment frees only the
remainder (or does nothing after full fulfilment), while fulfilment after a
release has no effect. For arbitrary natural quantities and surrounding row
lists, `ship_then_release_preserves_other_holds` leaves precisely the other
rows' live allocation. `stale_partial_release_steals_sibling` demonstrates why
reusing the original quantity can consume sibling stock even without making
the allocation negative.

`tla/inventory/ShipmentRelease.tla` explicitly interleaves reads and commits
for shipment and release, with partial/full requests and a same-SKU sibling.
All **18 reachable locked states** preserve owner allocation, total stock,
at-most-once effects, and types. Disabling the row lock must produce an
`OwnerConservation` counterexample.

`shipment_racing_release_uses_current_hold_and_preserves_sibling` in
`postgres_shipment_atomicity` queues real governed shipment and public release
calls behind a held reservation lock. Named worker connections and observed
database lock waits force each execution order, for both partial and full
target-line shipments: **four scenarios**. Assertions cover order quantities,
reservation status/quantity, unchanged sibling holds, balance/ledger agreement,
fulfilment/release events, and durable receipt replay after the competing
operation. The existing PostgreSQL parity lane includes this test file.

This test also exposed a startup pool starvation bug: migrations held the
advisory-lock connection while requesting another connection from a size-one
pool. Migrations now execute on the lock-owning connection. The PostgreSQL
migration test checks size-one startup and reopen; this is a regression test,
not a formal proof of migration correctness.

The shipment proofs assume initially consistent ledgers, exact common-scale
units, atomic commits, and fresh locked reads. They do not prove PostgreSQL's
lock implementation, scheduling fairness, deadlock freedom, or expiry races.
The database tests cover selected execution orders, not universal refinement.

### Shipment versus expiry: `lean/ShipmentExpiry.lean`

Shipment admission checks the deadline after acquiring the reservation locks.
`shipBeforeDeadline_safe` links that check to the proved inventory transition;
`expired_deadline_refuses` and `shipment_effect_requires_live_deadline` exclude
effects admitted at or after the deadline. The expiry companion proves that
closing a partially shipped hold frees precisely its remaining units, preserves
every other row's live allocation, and does nothing to a fully fulfilled hold.
An already expired hold cannot be fulfilled. These statements quantify over
arbitrary natural quantities, finite surrounding row lists, and timestamps.

`tla/inventory/ShipmentExpiry.tla` separates admission from commit and allows
the deadline to pass while a shipment holds its locks. The sweeper can skip that
row and revisit it after commit. All **30 guarded reachable states** preserve
live admission, owner allocation, total stock, and types. Independent negative
configurations must violate `LiveAtAdmission` when the deadline check is omitted
and `OwnerConservation` when the sweeper ignores shipment locks.

`shipment_expiry_interleavings_preserve_stock_and_recheck_deadlines` adds
**six PostgreSQL scenarios**: partial/full target-line shipment crossed with
shipment-first, expiry-first, and a deadline changed during the lock wait.
A scoped trigger pauses an admitted shipment at its ledger insert; a balance
lock pauses a sweeper after reservation selection. Observable worker lock waits
establish the interleavings. A competing sweep must finish while skipping the
locked target, and a subsequent sweep expires only the unshipped remainder.
In the deadline case, `clock_timestamp()` installs the new deadline after the
shipment is already waiting, so a check against command start would be stale.
Assertions cover reservation rows, sibling allocation, stock, order quantities,
shipment ledger, exact expiry quantities/events, repeated sweeps, and receipt
replay without further effects.

The public sweeper takes an explicit cutoff. The first two scenarios pass a
cutoff beyond a future deadline to represent expiry after admission without
timing sleeps; they do not test wall-clock scheduling. The logical admission
instant is the locked deadline check, not transaction commit. Lean assumes
atomic commits and fresh locked reads; TLC abstracts lock ownership and uses
bounded quantities. Neither proves SQL refinement, clock monotonicity, decimal
overflow, deadlock freedom, or eventual processing of skipped rows. These tests
require an isolated PostgreSQL test database because the sweep is global.

### Reservation and balance lock order: `lean/ReservationLockOrder.lean`

The reserved-shipment join originally locked both reservation and balance rows
as it traversed its results. With two holds on one balance, that could acquire
`reservation 1 → balance → reservation 2`. A release or expiry owning reservation
2 and requesting the balance would complete a circular wait.

The PostgreSQL executor now acquires **all reservation locks before any balance
lock**. It then locks distinct balances in item/location order and reloads their
quantities before planning; the earlier unlocked join values are not used as
authoritative balance evidence. Each distinct balance requires one additional
locking query, shared by all its reservation rows.

`shipment_locks_all_reservations_before_balances` holds the later reservation,
waits until the real shipment query blocks, and attempts its balance lock with
`NOWAIT`. Before the fix PostgreSQL returned `55P03`, demonstrating the closing
edge of a possible wait cycle without relying on deadlock victim selection.
After the fix the balance can be locked, and opening the gate allows shipment
to complete with the expected stock. The release/expiry interleavings, ownership,
and shipment rollback tests also pass with the revised query sequence.

Lean models waiting threads by held resource ranks and a requested rank.
`wait_path_increases` proves that every edge of a finite wait chain increases
the requested rank when all participants acquire resources in strict order;
`no_circular_wait` excludes a nonempty finite cycle. Supporting lemmas place
every reservation before every balance and preserve balance index order. The
old interleaved shipment violates that ranking.

`tla/inventory/ReservationLockOrder.tla` checks a two-reservation shipment against
a close operation holding the later reservation and needing the shared balance.
All **16 reachable phased states** satisfy `NoCircularWait` and `TypeOK`.
The old interleaved order must produce a `NoCircularWait` counterexample.

The blocking lazy-expiry scan must also agree with shipment on reservation
order. It previously sorted by expiry timestamp, which can place a larger
reservation ID before a smaller one. It now sorts by ID within its fixed
item/location. Lazy expiry closes every eligible row in that scope, so this
does not change which rows qualify. The background batch sweeper retains
deadline priority and `SKIP LOCKED`; it does not wait on reservation owners.

`lazy_expiry_locks_reservations_in_shipment_identity_order` deliberately gives
two holds opposing deadline/ID orders. While a real `reserve_async` call waits
on the smaller ID, that row's owner probes the larger ID with `NOWAIT`. The old
query returned `55P03`; the identity-ordered scan leaves the larger row free.
At scales 0 and 6, the test also checks both expiry events and their exact
quantities, the new allocation, total live holds, and an unchanged third hold.
The probe represents the next lock a shipment would request; it does not rely
on an actual deadlock or the database's choice of victim.

The model's `CloseOrder = "identity"` configuration lets lazy expiry acquire
both reservations before their balance. Its **16 reachable states** satisfy
the same invariants; the deadline-ordered configuration must find a circular
wait. Lean's `ordered_waiter_advance` proves that acquiring a requested rank
and then requesting a strictly larger rank preserves the ordering premise.
An empty acquisition sequence starts ordered, and reversed reservation IDs
violate the premise independently of the reservation/balance phase ordering.

This establishes the identified reservation/balance locking rule under stable
resource identities and a common acquisition order. It does **not** establish
deadlock freedom across all engine paths: other reservation ordering schemes,
order/idempotency locks, changing lock sets, database-internal locks, starvation,
and crash recovery are outside this model. The SQL regression demonstrates this
specific locking window rather than universally refining PostgreSQL into Lean.

### Shipment transaction boundaries: `lean/ShipmentAtomicity.lean`

The quantity proofs assume atomic commits. This companion makes that assumption
explicit for five effect groups: inventory balances/reservations, shipment ledger,
outbox, order, and receipt. Counts represent one logical dispatch batch, not units
or rows. `attempt_safe` and `reachable_safe` prove that complete publication keeps
all groups together across arbitrarily many attempts. Separate theorems establish
that rollback restores every group, incomplete work cannot publish, and a retry
after success has no further effect. `partial_publication_breaks_coherence` proves
that publishing any nonempty proper prefix separates inventory from its receipt.

`tla/inventory/ShipmentAtomicity.tla` explores two callers, a durable preview,
private writes, aborts at every stage, commit, and retries serialized by the
command lock. All 14 reachable guarded states satisfy `Coherent`, `ReceiptBacked`,
`AtMostOnce`, and `TypeOK`. Independent broken configurations must expose a `Coherent`
counterexample when writes become visible early or rollback retains staged writes.
The five stages abstract effect groups; they do not reproduce the interleaved SQL
statement order within a multi-line dispatch.

`sqlite_shipment_atomicity` and `postgres_shipment_atomicity` each run 16 scenarios:
four failure sites × direct apply/preview promotion × full/partial dispatch.
Every order has two tracked items with separate balances. Scoped triggers fail
the second item's shipment-ledger insert or inventory-event insert, the order
update, or the final receipt insert. Each trigger first requires the first item's
shipment entry to exist inside the transaction, proving a prefix has run.
After the error, snapshots of balances, reservations, shipment ledger, order and
lines, outbox, and receipts must equal the pre-attempt snapshots, including the
durable preview when present. Retrying the same key must succeed with exactly two
inventory facts, one order fact, and two shipment ledger entries. A further retry
with a new command ID must return the identical stored receipt and change none of
those rows. PostgreSQL fixtures and trigger predicates are isolated by generated
IDs, and CI discovers that live test automatically.

This is evidence for the kernel's transaction boundary under injected SQL errors,
not a proof of the database's recovery implementation. OS crashes, lost commit
acknowledgements, outbox delivery, arbitrary triggers, multiple commands/keys, and
external carrier side effects remain outside this model. Serialization and
receipt authenticity are assumptions, with separate receipt-promotion checks.

### Preview/apply agreement: `lean/InventoryPreview.lean`

`confirm_prediction` and `release_prediction` prove the exact allocation result
for every modeled state, row quantity, confirmation amount and expiry decision.
`releaseRow_step` connects the executable release function to the ledger-safe
transition relation. A separate arithmetic theorem proves that removing a
positive hold covered by the allocation actually changes that allocation.
The corresponding Rust helper, `reservation_changes_balance`, is shared by both
kernel executors: only an open hold can change the balance, and confirming an
already-confirmed row is a no-op even when its expiry timestamp is past.

The Lean generator emits all **42 status/operation/expiry combinations**.
`sqlite_reservation_preview` and `postgres_reservation_preview` consume this
table through the public governed executors. Each test checks preview stock/row
immutability, expected rejection behavior, predicted and applied versions,
the final allocation, and event-free terminal no-ops. Both backends reproduced
the old prediction of version 11 when applying an overdue confirmed reservation
actually retained version 10. Fulfilled confirmations and releases had the same
class of prediction error. The PostgreSQL parity runner discovers its test
automatically; an unset database URL skips it and is not live verification.

`tla/inventory/ReservationPreview.tla` checks the preview/apply protocol over all
32 accepted combinations (**96 reachable states**). Its negative control uses
the former prediction rule and must violate `PredictionMatchesApply`.

These claims assume an unchanged reservation/balance snapshot and expiry
decision between preview and apply. A preview does not reserve a future result:
concurrent changes or crossing an expiry boundary can legitimately change it.
Balance-version overflow, arbitrary initial balance corruption and full SQL
refinement are outside this proof. The tests use distinct command keys so apply
executes independently of the preview receipt.

### Split confirmation and expiry: `tla/inventory/ReservationSplits.tla`

One source hold of two units and a second hold of two units share four on-hand
units. The source may be confirmed, fulfilled in parts, split into a one-unit
confirmed child, or expired as the abstract clock advances. The guarded model
checks 21 reachable states. Three independent negative configurations require
ledger-drift counterexamples from splitting a fulfilled row, expiring a fulfilled
row, and exposing the source decrement before inserting the split child. The
expiry counterexample stays on the nonnegative arithmetic path, outside database
repair. This model has one child slot, keeps the other hold fixed, and does not
model a database crash or concurrent transaction internals.
The SQLite `split_confirmation_rolls_back_on_child_or_receipt_failure` regression
injects failures at both the child insert and the final kernel receipt insert.
It checks that source quantity, allocation, child rows, events and receipts roll
back together, and that retrying the same command succeeds after removing the
fault. This exercises the governed transaction boundary used by the engine.

### Concurrent lazy expiry: `tla/inventory/LazyExpiry.tla`

Two reservers discover the same expired two-unit hold while another reservation
holds three units. Each caller then reserves one new unit. The model separates
candidate selection from the transaction that expires and reserves stock. With
candidate row locks, all six reachable states satisfy `AllocatedMatchesOpen`
and `ExpiryAtMostOnce`. Without
the locks, both workers can cache the open row and expire it independently:
allocated becomes three while the live ledger holds five, and two expiry events
are emitted. The balance remains nonnegative, so negative-allocation repair
cannot detect this corruption.

`postgres_lazy_expiry` reproduced that exact `(allocated=3, held=5, events=2)`
failure before the fix. It holds the balance row, starts two dedicated worker
connections, and waits until `pg_stat_activity` shows both waiting for a real
database lock before releasing the gate. The fixed lazy-expiry query selects
candidates `FOR UPDATE`, ordered by reservation ID within the item/location
to match shipment's blocking lock order (see the lock-order section above). A waiting
locking read rechecks the candidate after the prior transaction commits,
preventing the second release. The regression runs at scales 0 and 6 and checks
the other hold remains intact. `sqlite_lazy_expiry` checks the same final ledger
and event counts with concurrent callers; SQLite already serializes the whole
write transaction with `BEGIN IMMEDIATE`. PostgreSQL CI discovers the new live
test automatically.

`lean/InventoryExpiry.lean` proves expiry is idempotent when the second call
uses the refreshed row, for arbitrary quantities and surrounding ledgers. It
also proves that subtracting a stale expired row's positive quantity breaks the
ledger even when another allocation covers the subtraction. The existing
`expireIfDue_step` theorem connects fresh-row expiry to the ledger-safe transition
relation. These are algebraic guarantees under a fresh-read/serialization
assumption, not a proof of PostgreSQL's lock implementation. TLC covers two
workers, one expiry candidate and one fixed live hold; liveness, deadlock freedom,
other isolation levels and arbitrary multi-row workloads are outside the model.

## `tla/x402/X402Claims.tla` — one claim per cart

Two intents compete for one cart. `NoDuplicateClaim` counts `created`,
`signed`, `sequenced`, `batched` and `settled` as claiming states. Atomic
creation explores 56 states without a violation. Splitting the claim check
from insert yields two `created` intents for the same cart. SQLite's
`BEGIN IMMEDIATE` and both backends' unique claim-key indexes implement the
atomic case; the SQLite and Postgres
`*_x402_concurrent_creates_for_one_cart_leave_exactly_one_claim` tests
exercise the race. This model covers one cart and two intents. It does not
prove on-chain settlement, signatures, expiry timing or the database indexes.

## `tla/x402/EscrowSettlement.tla` — one terminal allocation

One escrow of three integral units may be funded, disputed, released,
refunded or resolved with a buyer/seller split. `NoDoubleSettlement` and
`TerminalAllocated` require a terminal outcome to allocate the amount once
and exactly once. The guarded model explores 18 reachable states. A split
read/commit lets a stale refund follow a release or dispute resolution and
allocate value twice; dropping the split-balance check also violates
conservation. The kernel executors use serialized write transactions and
status-conditional updates, and validate split allocations exactly. The
SQLite tests `kernel_a2a_escrow_create_fund_and_refund_are_exact_atomic_and_replayable`
and `kernel_a2a_escrow_release_validates_conditions_previews_applies_and_replays`
also check that the opposite settlement is rejected after a terminal result;
`kernel_a2a_formal_dispute_is_scoped_exact_atomic_and_replayable` checks an
unbalanced split is rejected before a valid exact split succeeds.
The modeled amounts are **kernel settlement allocations**, not proof of an
external asset transfer. The model omits the payment rail, dispute evidence,
release-condition evaluation and idempotency receipts.

## `tla/returns/ShippedReturns.tla` — shipped-unit claims

An order line ships up to three units, possibly in parts; two workers create
returns against its shipped quantity. `NoOverReturn` prevents live or
completed returns from claiming more than shipped. A dispositioned return
must keep its claim (`DispositionClaimsPersist`), because returned or scrapped
goods cannot become returnable again through rejection or cancellation.
The guarded model explores 382 states. A split read/insert over-returns;
allowing rejection after disposition breaks claim persistence. SQLite tests
`concurrent_full_returns_on_one_line_admit_exactly_one` and
`reject_after_restock_is_refused_and_over_return_guard_holds` exercise those
guards; Postgres has a concurrent-create counterpart. The model covers one
line, at most two returns and integral quantities. It does not model refund
amounts, warehouse disposition details or the full order state machine.

## `tla/finance/PeriodClose.tla` — close versus late postings

Two ordinary entries may post before close. The model makes the close snapshot
and status transition atomic with the posting guard. `ClosedBalanceFrozen`
requires that a closed or locked period retain exactly the total it had when
closed; TLC explores all nine guarded states. A split check/commit lets a
pending posting land after close and supplies the required counterexample.
The SQLite and Postgres `kernel_journal_post_rejects_closed_period_durably`
tests exercise the status guard. This model does not cover reopening, closing
entry arithmetic, multiple periods, or the SQL transaction implementation.

## `tla/subscriptions/BillingClaim.tla` — one cycle key

Two workers compete for the same subscription and cycle number. A worker may
hold or lose a lease, but only atomic creation with the unique cycle key may
commit. `OneCyclePerKey` holds in all six guarded states; a split key check and
insert permits two cycles. SQLite's
`claim_due_for_billing_hands_disjoint_batches_to_concurrent_workers` and
`create_billing_cycle_refuses_a_subscription_leased_to_another_worker` tests
exercise leasing and reject duplicate cycle numbers, backed by the unique
`cycle_key` index.
The model is for one key and two workers. It does not prove exactly-once
external charging, invoice generation or liveness.

## `tla/subscriptions/ChargeRetry.tla` — one live charge attempt

A cycle may be scheduled, processing, failed, then retried, or paid. Retrying
after failure may create a second **historical** payment attempt, but at most
one may be live at a time; replaying a receipt creates none. Atomic charge
creation preserves `AtMostOneLivePayment`, while split eligibility check and
payment insert lets two workers create live attempts. SQLite's
`kernel_subscription_charge_previews_applies_and_replays_pending_collection`
and `kernel_subscription_receipt_failure_rolls_back_payment_cycle_and_event`
exercise the transaction, same-key replay and distinct-key rejection while a
charge is processing. The model omits external
processor execution and eventual success/failure callbacks.

## `tla/warehouse/LocationMove.tla` — atomic stock movement

One SKU/lot has three source units (one reserved) and one destination unit.
Atomic unit moves preserve total on-hand stock and never consume the reserved
source unit. TLC checks all three guarded states. Exposing a source decrement
before the destination increment immediately violates `StockConserved`.
SQLite's `move_inventory_is_atomic_when_destination_write_fails` checks
rollback; Postgres's `postgres_move_inventory_never_over_transfers_under_concurrency`
checks competing movers. This model covers two locations and integral unit
moves; it does not prove the database transaction or lot genealogy.

## `tla/warehouse/LotGenealogy.tla` — complete merge ancestry

Two source lots are composed by a split followed by a merge. The merged lot
must retain a path to the split source and a direct edge to the other source.
All three guarded states satisfy `TraceComplete`; dropping one merge-parent
edge gives a counterexample. SQLite's `merge_records_genealogy_for_every_source`
and the Postgres traceability composition tests exercise the graph shape.
This model covers four lots and one split/merge; it does not prove recursive
trace traversal, cycle rejection or provenance of supplier records.

## `tla/kernel/ReceiptGate.tla` — governed idempotent writes

Two workers share one idempotency key and may submit different request
fingerprints. With a fixed operator-owned policy decision and atomic business
mutation and receipt insert, only the first authorized request has an effect;
exact replay and
different-payload conflict have none. The guarded model has three states.
Splitting the key check from commit causes two effects; dropping the policy
check admits an unauthorized effect. SQLite's
`kernel_rejects_idempotency_key_reuse_for_different_work` and
`kernel_policy_denial_is_a_durable_non_mutating_receipt` exercise these
guards. The model abstracts policy evaluation to an operator decision and
does not prove every command handler or distributed side effects.

### Durable preview promotion: `lean/ReceiptPromotion.lean`

The executable `decide` function models the actual replay decision order:
verify the receipt seal, reject a different semantic fingerprint, promote an
intact matching preview on apply, otherwise return the stored receipt.
`promotion_requires` proves all promotion preconditions; `tamper_precedes_conflict`
ensures a conflicting request cannot hide a corrupted receipt. The table covers all five stored statuses.
An outstanding host claim replays its pending receipt.

`invoke` models atomic receipt/mutation commits, fresh invocations and preview
promotion, with current policy/version/deadline checks abstracted as a guard.
Induction proves `at_most_once` for arbitrary fingerprint values and arbitrary
finite invocation sequences on one key. `denial_has_no_effect` and
`terminal_is_stable` prove that denied invocations do not add effects and a
terminal receipt cannot be reopened by retries or a restored policy.

The generated `receipt_promotion.golden` covers all **40 replay decisions**.
`kernel::replay::formal_tests::receipt_replay_matches_lean` runs the actual Rust
resolver and audit-hash verifier for those decisions, expanding invalid seals
into altered-body, missing-audit and forged-hash cases for **80 checks**. Replayed
receipts must retain every serialized field, including identity and seal.

`sqlite_receipt_promotion` and `postgres_receipt_promotion` exercise the public
kernel executors with a real reservation split:

- Two concurrent same-key promotions must return the same sealed receipt and
  create exactly one child reservation and one confirmation event.
- Policy revocation and a changed balance version must be checked again at
  promotion. Rejections remain durable; recovery requires a new key. Editing
  the expected version under the old key must produce an idempotency conflict.
- A reservation that expires after preview must expire on apply even when its
  balance version has not changed. Retrying the applied command must replay
  the receipt without confirming any units.

The expiry scenario exposed a defect in both backends: expiry changed the
balance and reservation status without emitting the event that the kernel
executor already expected to attach to the receipt. Both expiry helpers now
append `inventory.reservation_expired.v1` inside the same transaction, including
the exact quantity and resulting balance version. The test verifies the event's
command/key attribution and receipt reference, injects an outbox-insert failure
to require rollback of the stock/row/receipt changes, and then retries the same
key successfully. SQLite's helper signatures require a transaction rather than
a bare connection. This event-atomicity check is executable fault injection;
the Lean receipt model does not prove the outbox implementation.

The tests move expiry into the past directly to make the boundary deterministic;
they do not sleep or depend on scheduler timing. The PostgreSQL parity script
automatically discovers its integration test and requires a database URL.

`tla/kernel/ReceiptPromotion.tla` checks all 22 reachable guarded states with
two competing promoters while policy,
version and seal validity can change after the durable preview. Independent
negative controls split the atomic commit, skip guard rechecks, or skip seal
verification. They must violate `AtMostOnce`, `NoStaleOrDeniedEffect`, and
`NoUnverifiedEffect`, respectively.

These models assume transaction atomicity, collision-free semantic fingerprints
and a correct seal-verification predicate; they do not prove SHA-256, database
crash recovery, external effects, policy evaluation internals or liveness.
The concurrency regressions exercise real transactions but are not an exhaustive
proof of SQL interleavings. A balance version is not a reservation-row version:
row-only changes and expiry must still be checked during promotion.

## `tla/kernel/OutboxLease.tla` — owned acknowledgement

One event may be claimed, expire, be reclaimed, fail into dead letter, or be
redriven. `AckOwned` permits publication acknowledgement only by its current
lease owner, including after reassignment. The guarded model has 19 states;
allowing an arbitrary worker to acknowledge yields a counterexample. SQLite's
`outbox_leases_prevent_double_delivery_and_dead_letter_exhausted_events` and
Postgres's `postgres_outbox_leases_retry_dead_letter_redrive_and_ack_are_durable`
exercise the guard. **A lease does not provide exactly-once external delivery**:
a stale worker may already have sent the event before losing the lease, so
consumers still need idempotency.

## `tla/kernel/SagaRollback.tla` — recorded compensation order

For two completed steps, rollback records compensation in reverse order and
skips a step whose `rollback_at` is already set. The guarded model has three
states; forward order and repeated recorded compensation each yield a
counterexample. `rollback_saga` now filters already marked steps, and
`postgres_saga_smoke` checks that a repeated call does not invoke the handler.
This is a **durable-marker** property under serialized rollback calls, not
exactly-once external compensation. The handler must be idempotent under its
compensation-step ID: a crash after the handler succeeds but before the marker
commits, or concurrent rollback callers, can still invoke it again.

## `tla/checkout/CommitCheckout.tla` — atomic order handoff

The cart, order, stock hold and pending payment record commit together. A
completed order must have both a stock hold and payment record; the guarded
model has two states. Making the order visible before the other writes gives
an immediate `OrderBacked` counterexample. SQLite's
`kernel_checkout_strict_stock_rejects_preview_and_apply_without_effects`,
`kernel_checkout_strict_stock_concurrent_buyers_cannot_oversell` and
`kernel_checkout_preview_applies_and_replays_one_atomic_commit` exercise the
transaction and replay boundaries. The model omits payment settlement,
shipment, multiple carts and stock quantities.

## `tla/promotions/ExclusiveStacking.tla` — exclusive application

An exclusive promotion may apply only before any other promotion, and no
stackable promotion may apply after it. The four guarded states satisfy
`ExclusiveStandsAlone`; dropping the latter guard lets both apply. The core
test `exclusive_stacking_is_order_independent` checks candidate order. The
model abstracts eligibility, priority tie-breaking and discount arithmetic.

## `lean/Allocation.lean` — allocating rounded money

`allocate_rounded` (`crates/stateset-core/src/models/tax.rs`) is how both tax
engines round per line and per rate while keeping the lines summing to the
total: round everything, then hand the residue out one minor unit at a time
to the parts with the largest remainders. Its doc comment promised the sum is
exact. The file proves it, for **all seven** rounding strategies the tax
settings can select, with no bound on the number of parts or their size:

| Theorem | Says |
|---|---|
| `round_within` | every strategy lands strictly within one unit of the exact value — the only fact about rounding the rest needs |
| `residue_le_length` | when the total is the sum of the parts, the residue is at most one unit per part — so the Rust loop's `order.len() * 1000` cap is never reached |
| `allocate_sum` | **the allocated parts sum exactly to the rounded total** |
| `allocate_near` | no part moves more than one unit from its own rounding |

Amounts are integers in fine units (4 places) rounded by a scale `f > 0` (to 2
places, `f = 100`); that is exact for the finite decimals the engine stores.
The model picks "largest remainder first, lowest index on ties" as repeatedly
marking the first unmarked part holding the best remainder, which is what
Rust's stable sort then in-order walk picks.

**Held to the code** the same way as the TLA+ specs: `Golden.lean` runs the
proved model on 490 cases (7 strategies × 70 inputs: the documented three
`$1.11` lines at 8.25%, exact midpoints of both signs, remainder ties,
refunds, mixed signs, and 60 seeded random ones), `check.sh` fails if that
output differs from the committed `allocate_rounded.golden.json`, and the
Rust test `allocate_rounded_matches_the_lean_model` holds `allocate_rounded`
to the file. More than a quarter of the cases reach the residue loop, and
the test asserts that they do. Reversing the sort for a positive residue
fails it. `check.sh` also fails if any theorem depends on an axiom beyond
`propext`, `Classical.choice` and `Quot.sound`, so a `sorry` cannot slip in.

**What it does not cover.** The precondition matters: `allocate_rounded` is
`pub` and gives no guarantee when `total` is not the sum of `parts`, where
the residue can exceed one unit per part and the loop cap can bind. The only
production caller (`apply_rates`) passes the sum. And the golden vectors link
the model to the code on the cases they contain — a strong check, not a
proof about the Rust.

## `lean/MerklePath.lean` — command inclusion paths

`stateset-sync` verifies a command settlement leaf against a retained remote
root by combining one sibling at each Merkle level. The verifier now requires
exactly `ceil(log₂ total_leaves)` siblings (zero for one leaf), in addition to
requiring `leaf_index < total_leaves`. A sibling subtree beyond the declared
leaf count must also equal the canonical padding subtree. The depth check closes a malformed
proof that previously accepted the leaf hash itself as the root while claiming
a larger tree. Rust tests cover that case, an extra level, and a valid padded
three-leaf path, plus a four-leaf root falsely described as a three-leaf tree.

`leaf_binding` proves that two paths of the same length at the same index
cannot produce the same root from different leaves when node hashing is
modeled as a collision-free constructor. `index_exhausted` proves that a
path whose width covers the index consumes all of its index bits. The Lean
check rejects unfinished proofs and unexpected axioms.

**Limit.** SHA-256 collision resistance is an assumption, not a Lean theorem.
The model covers path combination and leaf binding; it does not prove that a
remote root was generated from a particular leaf set or that the root was
authenticated. The Rust tests connect the path shape and direction to the
implementation on their cases.

## `lean/RevenueSchedule.lean` — recognition conservation

`ratable_sum` proves that a capped normal-period amount plus a final plug
sums to the original amount for **any** positive number of periods, any
nonnegative amount and any nonnegative normal-period amount. The cap prevents
an early period from exhausting more than remains. `recognized_add_deferred`
proves that marking entries recognized or deferred partitions that same
money without changing its total. The Rust test
`ratable_schedule_matches_lean_minor_unit_model` checks 1,440 amount/period
cases against an independently rounded integer-cent model and verifies the
recognized/deferred partition. The proof assumes `per` has already been
rounded; it does not prove `rust_decimal` division, calendar-month dates or
the Rust implementation beyond those test cases.

## `lean/LedgerRevaluation.lean` — balanced FX journals

Signed adjustments are split into positive one-sided debit or credit lines;
zero adjustments are omitted. `journal_balanced` proves that the net FX
offset makes total debits equal total credits for **any list** of signed
adjustments. `journal_lines_valid` proves every emitted line is single-sided
and positive on that side. `reversal_balanced` proves that swapping debit
and credit on every line preserves balance. The Rust test
`revaluation_journal_matches_lean_signed_model` checks 1,000 combinations
of signs, zeros and debit/credit normal balances against the modeled line
amounts. The proof takes adjustments and their orientation as inputs; it
does not prove exchange-rate calculation, account selection, SQL posting or
the database reversal workflow.

## `lean/PromotionCaps.lean` — item-discount budgets

For any subtotal and list of already-rounded nonnegative item-discount
requests, `stack_bounded` proves that consuming each request up to the
remaining budget never discounts more than the subtotal. Each step is
monotonic and grants no more than requested. The Rust test
`stacked_item_discounts_match_lean_budget_model` compares 8,820 two-promotion
cases in exact minor units, including reversed candidate order. Eligibility,
percentage calculation, banker rounding and shipping discounts are outside
this arithmetic model.

## `lean/LedgerPosting.lean` — balanced posting

For any list of debit/credit minor-unit pairs, equal aggregate debits and
credits imply zero net posting change. Appending balanced journals and
swapping debit/credit for reversal preserve balance. The Rust test
`posting_gate_matches_lean_debit_credit_model` compares the actual posting
gate to the arithmetic condition for 3,600 three-line cases. The proof takes
validated lines as input; it does not prove line validation, account routing,
SQL posting, period status or an external trial-balance report.

## `lean/Depreciation.lean` — salvage-preserving final plug

For any nonnegative cost and salvage with salvage no greater than cost, any
positive useful life, and any already-rounded normal-period amount, the
capped schedule sums to cost minus salvage and ends at exactly salvage.
`straight_line_matches_lean_minor_unit_schedule` compares the actual Rust
builder with independently rounded minor-unit amounts over 9,840 cases.
The proof does not cover rate multiplication, `rust_decimal` division or
the database posting of depreciation entries.

## `lean/CreditAllocation.lean` — credit memo conservation

For any list of nonnegative requested applications, a capped mathematical
model preserves the memo's available-plus-applied amount and never increases
invoice due. `accepted_matches_cap` proves this model agrees with the Rust
mutation when the request fits both balances; Rust rejects oversized requests
rather than silently capping them. SQLite's
`partial_credit_applications_preserve_memo_and_invoice_balances` and
`apply_credit_memo_is_atomic_under_concurrency` exercise persistence and the
concurrent over-application guard. The proof models exact minor units and
does not prove the SQL transaction, invoice status checks, or cross-invoice
allocation.

## AP payment runs — `tla/finance/PaymentRun.tla` and `lean/PayableAllocation.lean`

Two workers may process one approved run. The guarded TLA+ model commits the
status claim, payment insertion and bill-balance update together; the split
model finds a double disbursement. Lean proves that a sequence of allocations
cannot increase the bill's total due-plus-paid amount or pay more than the
remaining due amount. The Rust regressions
`process_payment_run_concurrent_double_process_pays_each_bill_once` and
`process_payment_run_skips_bill_paid_after_run_creation` exercise the actual
transaction and bill re-read. The Lean model caps requests, whereas Rust
rejects an oversized direct allocation. Neither model proves bank settlement
or every SQL statement in the transaction.

## Pick waves — `tla/warehouse/PickWave.tla` and `lean/PickQuantity.lean`

The TLA+ model interleaves two pick finalizations and wave completion.
`CompletedOnlyWhenFinal` holds when completion checks the actual pick rows;
removing the guard completes a wave with open work. Lean proves that the
quantity guard (`picked <= requested` and `short <= requested - picked`)
is equivalent to a non-overclaiming total, for nonnegative quantities at a
common fixed scale.
Both SQLite and Postgres now reject negative or excessive picked/short
quantities in `complete_pick` and `report_short`. SQLite's
`pick_quantity_claims_cannot_exceed_or_reverse_the_request`, Postgres's
`postgres_pick_quantity_claims_cannot_exceed_or_reverse_the_request`, and
`complete_wave_refuses_while_picks_are_open` exercise these guards. Partial
picks may leave an unclaimed remainder; the proof does **not** say every
requested unit must be picked or short. It also does not prove stock movement.

## Subscription price snapshots — `tla/subscriptions/PriceSnapshot.tla`

A subscription price may change before or after a cycle is inserted. The
cycle must use the subscription price observed at *insert time*; it is not
retroactively repriced by a later update. A split read/insert produces a
stale cycle after a concurrent price update. SQLite's
`billing_cycle_snapshots_price_and_discount_at_insert` checks the pricing
snapshot and that an earlier cycle stays unchanged. The model covers one
subscription, one new cycle and two prices. It does not model proration or
guarantee that a previously seeded upcoming cycle is repriced on a plan
change. `lean/SubscriptionBilling.lean` separately proves that a rounded
discount capped at the subtotal leaves a nonnegative total and conserves
the subtotal. Decimal rounding itself is outside that proof.

## Sync conflict pull — `tla/sync/PullConflict.tla`

For one local/remote conflict, the remote cursor must advance only after
applying the chosen resolution. The guarded model checks remote-wins and
local-wins; an
advance-first mutation finds a cursor that would skip unresolved work.
`pull_conflict_resolution` and
`pull_does_not_advance_cursor_when_conflict_resolution_cannot_persist`
exercise the real ordering and storage-failure path. This is an in-process
ordering model, **not** a proof of crash-atomic persistence across the outbox,
buffer and runtime-state files, nor of distributed convergence.

## Order-to-cash — `tla/payments/OrderCapture.tla` and `lean/CashReconciliation.lean`

Two workers each try to capture two units against a three-unit order. The
atomic order-capacity check and payment insert admit only one; a split
read/insert counterexample captures four. SQLite and Postgres
`*_concurrent_captures_cannot_exceed_one_order_total` test the real race.
For any sequence of completed refunds, a capped exact-minor-unit model
preserves `captured = refundable + refunded`; `refunds_conserve_capture`
holds for an arbitrary list. Rust rejects an oversized refund rather than
silently capping it. The existing `tla/payments/PaymentRefunds.tla` checks the
concurrent reservation/complete protocol, while
`two_partial_refunds_sum_to_exact_decimal_and_flip_to_refunded` and
`postgres_concurrent_refunds_do_not_over_refund` connect it to both backends.
This covers the payment refund ledger. There is no proven automatic link from
payments to general-ledger journal entries, so it does **not** establish a
cross-system order-to-cash reconciliation invariant.

## Manufacturing material consumption — tla/manufacturing/MaterialConsumption.tla

Two workers each request two units from a three-unit reservation. With the
read, cap check and write serialized, at most one succeeds; the split version
shows four units consumed. SQLite consume_material now uses one immediate
transaction, and Postgres uses a guarded arithmetic UPDATE. Both reject
nonpositive and over-reservation consumption. SQLite uses checked addition
so an out-of-range request returns a validation error instead of panicking.
The SQLite material_consumption_is_bounded_and_serialized and
material_consumption_overflow_returns_validation_error regressions exercise
concurrent consumers and the Decimal maximum; Postgres
postgres_material_consumption_is_bounded_and_serialized runs the same race
against a live database in the parity matrix. lean/CommerceQuantities.lean
proves that an accepted increment stays within the reservation and leaves an exact
remainder. Lean uses unbounded naturals; the Decimal-maximum regression
covers the finite representation boundary. The model does not establish that
material is deducted from inventory: this repository records work-order
material quantities.

## Stored value — tla/stored_value/StoredValueSpend.tla

The model interleaves two charges of two units against a three-unit balance
and subsequent full refunds. Atomic charging keeps the balance nonnegative;
both workers passing a stale balance check produces the counterexample.
SQLite gift-card concurrent_charges_cannot_overspend and store-credit
concurrent_applies_cannot_overspend exercise the actual serialized charges.
The Lean equations preserve opening value through accepted charges and
refunds. Expiry, partial refunds, manual adjustments, cross-account transfers
and payment-provider effects are outside this model.

## Receiving put-away — tla/warehouse/ReceivingPutAway.tla

Two workers race to complete one two-unit task. The guarded task transition,
stock increment and movement insert form one effect; a split version adds
stock twice. SQLite's competing_put_away_completions_record_one_receipt
checks that one completion succeeds and the receipt records two units.
The Lean proof covers a task bounded by received quantity and the arithmetic
for a fixed-size sequence of movements. It does not prove the warehouse and
location balance tables agree in every possible operation.

## Backorder allocation — tla/inventory/BackorderAllocation.tla

Two two-unit allocations compete for a three-unit remainder, with a separate
fulfillment transition. An atomic allocation cap avoids over-allocation; stale
reads permit four units to be allocated. The SQLite and Postgres
inventory_round5 tests exercise allocation bounds and partial fulfillment.
Lean proves that accepted fulfillment preserves ordered = fulfilled +
remaining. This model abstracts the underlying stock reservations and
locations, which are checked separately.

## Receivable settlement — tla/finance/ReceivableSettlement.tla

Two payments, a credit and a write-off compete over a three-unit invoice.
Atomic updates conserve invoice value and prevent the combined settlement
from exceeding it; stale payment approval violates the cap. SQLite
apply_payment_to_invoice_is_atomic_under_concurrency,
apply_credit_memo_is_atomic_under_concurrency, and
write_off_is_atomic_and_guards_double_write_off exercise the key guards.
Lean proves conservation for any accepted payment, credit or full write-off
step. The model does not cover invoice reversals, payment allocation across
multiple invoices or the general-ledger posting link.

These five TLC checks exhaust their stated small bounds, and each requires
its broken configuration to fail. The Lean results cover arbitrary natural
quantities at a common exact scale. The Rust tests connect critical paths to
the models, but do not prove implementation equivalence.

## Credit exposure — tla/finance/CreditExposure.tla

Two two-unit reservations compete against a three-unit line. The guarded
transaction keeps balance plus outstanding holds within the limit; a stale
read permits four units of holds. SQLite `reserve_credit` uses `BEGIN IMMEDIATE`
and Postgres locks the account row. The
`concurrent_reservations_cannot_exceed_available_credit` and
`two_reservations_keep_hold_amount_exact` tests exercise the relevant path.
Lean proves available-credit arithmetic and the conversion of a charge's own
hold into balance for arbitrary exact units. Limit reductions that deliberately
put an account over its line are outside this reservation model.

## Serial quarantine — tla/warehouse/SerialQuarantine.tla

Lot quarantine and the change to its available serials must commit together.
The split configuration exposes a quarantined lot with an available serial;
the guarded configuration prevents that state. SQLite's
`quarantine_lot_on` calls `quarantine_for_lot_on` in the same transaction, and
`quarantine_is_atomic_with_its_serials` exercises rollback. Lean proves the
sellable-to-blocked quantity transfer. This does **not** prove recall
propagation: generic lot `update` can set `Recalled` without updating serials.
That is an outstanding cross-record contract to define and implement.

## Manufacturing yield — tla/manufacturing/YieldAccounting.tla

The bounded model records one good and one scrapped unit in a single yield
report; racing reports must not exceed the three-unit plan. Splitting the
approval from the quantity update violates the cap. Lean proves conservation
of good, scrap and remaining quantities for any accepted report. Current
`WorkOrder::complete` records good units only; this change enforces its
`quantity_completed <= quantity_to_build` contract in both backends and tests
rejection at the boundary. A persisted scrap report tied to the same work
order is still needed before the combined yield model describes an entire
production operation.

## Credit payment ledger — tla/finance/PaymentLedger.tla

The account balance and its credit-transaction running balance move together
for a payment. The split model exposes a recorded payment with a stale ledger
balance. SQLite `credit::apply_payment` uses one IMMEDIATE transaction; Postgres
uses a row lock and one transaction. Lean proves balance subtraction and
zero-clamping. This is the **credit transaction ledger**, not the general
ledger or an external payment processor; those links remain outside the spec.

## Return disposition — tla/returns/ReturnDisposition.tla

Recording a restock disposition and adding its units to on-hand stock is one
transaction. The split model exposes a dispositioned item with no stock
receipt. SQLite `set_item_disposition` uses `BEGIN IMMEDIATE` and Postgres uses
a transaction; existing return disposition tests exercise the stock and
serial effects. Lean proves restock increases sellable stock and quarantine
increases on-hand and allocated equally. The model covers one return item and
one restock; it does not cover bins, lot genealogy or refund settlement.

Each of these five TLC models requires a counterexample in its deliberately
broken configuration. The Lean proofs concern exact-unit transition equations,
and the Rust tests establish behavior only for the cases they exercise.

## Cycle-count completion — tla/warehouse/CycleCountCompletion.tla

Two workers try to complete one count with a +1 variance. The guarded status
transition and stock adjustment admit one completion; splitting the status
check from the write applies the variance twice. SQLite uses an IMMEDIATE
transaction and Postgres locks the count header. The
`competing_cycle_count_completions_apply_variance_once` SQLite regression
exercises the race. Lean proves the exact `current + counted - expected`
equation when the result is nonnegative. The model has one line and does not
cover concurrent writes to the underlying stock outside the count.

## Transfer receipts — tla/warehouse/TransferReceipt.tla

Shipment establishes the units a line can receive. Two clerks then compete
for a three-unit shipped line with two-unit receipts. The guarded transaction
keeps received at or below shipped; a stale approval admits four. The SQLite
and Postgres `*_concurrent_receipts_respect_over_receipt_cap` tests exercise
the race. Both backends now reject receipts before shipment and refuse to
ship a completed or cancelled transfer order; the new lifecycle regressions
check those guards. Lean proves receipt headroom and line-total arithmetic.
The model does not account for physical source/destination inventory movement.

## Warranty claim slots — tla/warranties/WarrantyClaimSlots.tla

Two claims compete for one available slot. The guarded increment and claim
insert are one transaction; a stale slot check admits two. SQLite's
`create_claim_enforces_max_claims_at_record_time` and the Postgres
`postgres_competing_claims_consume_one_available_slot` regression exercise
the cap. Lean proves the used-plus-remaining slot equation. The model does not
cover expiry, eligibility, claim resolution or coverage amounts.

## Vendor credit applications — tla/finance/VendorCreditApplication.tla

Two applications of two units race against a three-unit credit. Atomic
balance updates conserve original = remaining + active applications while
keeping remaining nonnegative; stale approval makes remaining negative.
`competing_applications_cannot_exceed_vendor_credit`
checks the SQLite path, and the Postgres regression exercises the same race;
existing reversal tests ensure a reversed
application cannot restore value twice. Lean proves application and reversal
conservation. The model omits the target bill/payment obligation and currency
conversion.

## x402 credit debits — tla/x402/X402CreditDebit.tla

Two debits of two units race against a three-unit balance, with one possible
additional credit. The guarded write
keeps the balance nonnegative and appends a transaction in the same commit;
a stale debit drives the balance negative. SQLite and Postgres
`*_x402_credit_concurrent_debits_never_go_negative` tests exercise this guard.
Lean proves credit/debit conservation for accepted exact-unit operations.
The model assumes one payer, asset and network; integer range checks and
external x402 settlement are separate concerns.

## HTTP idempotency — tla/http/HttpIdempotency.tla

Two writers compete for a tenant/key response; the first successful insert
owns the response until expiry, after which a new generation can begin. A
split check and write overwrites the first response. The SQLite
`concurrent_puts_preserve_one_first_response` regression and existing expiry
boundary tests exercise the repository. SQLite and Postgres bulk expiry now
delete rows at the same inclusive cutoff as lazy lookup; exact-cutoff
regressions verify key reuse. Lean proves the pure first-write and
generation-reset choices. The model does not cover the HTTP handler's request
fingerprint comparison or atomicity of the business mutation with response
recording; the kernel receipt gate is modeled separately.

## Loyalty points — tla/loyalty/LoyaltyPoints.tla

Two two-point redemptions compete for a three-point account. A guarded
balance and transaction insert permit at most one; stale reads overdraw. The
SQLite `concurrent_redemptions_cannot_overdraw` regression exercises the race.
Lean proves the accounting equations for arbitrary accepted earns and
redemptions. Both backends now check `i64` overflow in lifetime-earned points
before changing either counter or inserting a transaction;
`lifetime_points_overflow_preserves_balance_and_ledger` and its Postgres twin
exercise that finite-range boundary. Tier changes and expiry remain outside
this bounded model.

## Prepayment settlement — tla/finance/PrepaymentSettlement.tla

Two applications compete against a three-unit prepayment while a refund may
close the remaining balance. Atomic transitions preserve original = remaining
+ active applications + refunded and prevent a negative remainder; stale
approval can overapply or apply after refund. The SQLite
`competing_applications_cannot_exceed_prepayment` regression and existing
reversal/refund tests exercise the repository. Lean proves application and
refund conservation in exact units. The model omits bill settlement and
currency conversion.

## Quality hold release — tla/quality/QualityHoldRelease.tla

Two operators compete to release one hold. A conditional update accepts one
release and preserves its audit owner; splitting the active check from the
write admits two. SQLite's `release_hold_only_releases_once` and
`competing_hold_releases_preserve_first_audit_record` regressions exercise
these properties. Lean proves the one-release bound. The model does not claim
that every inventory allocation path consults quality holds.

## EDI terminal status — tla/edi/EdiTerminalStatus.tla

Two processors compete to finish one pending document. A conditional status
write makes `processed` and `acknowledged` immutable, so one result wins;
stale approval can overwrite it. SQLite and Postgres now guard terminal
updates, tested by `terminal_status_cannot_be_replaced` and
`postgres_competing_edi_terminal_updates_choose_one_result`. Lean proves the
one-write bound. This model covers terminal immutability, not the complete
direction-specific EDI workflow or external partner acknowledgement.

Each model checks a small bounded state space and requires a counterexample
from its broken configuration. The Lean proofs cover arbitrary natural-unit
amounts under their explicit preconditions. Rust regressions test the named
paths, not full equivalence between model and implementation.

## Subscription cancellation and settlement — tla/subscriptions/CancelSettlement.tla

Cancelling clears the billing schedule under the same SQLite write lock used to
settle an existing cycle. The guarded model never restores a billing date;
settlement based on a stale pre-cancellation read does. The regression
`settling_an_existing_cycle_after_cancel_does_not_restore_billing` checks the
repository boundary. A cycle created before cancellation may still settle;
the claim is about future scheduling, not reversal of an existing payment.
Lean proves that the schedule selection returns no date for a cancelled
subscription, for any paid period end.

## Purchase-order receiving — tla/warehouse/PurchaseOrderReceipt.tla

Two workers race to receive the last ordered unit while cancellation is also
possible. The immediate transaction rechecks status and remaining quantity,
so accepted receipts never exceed the order; stale prechecks can overreceive.
The SQLite regressions `receive_accumulates_concurrent_partial_receipts_without_lost_updates`
and `cancel_transitions_status` cover the quantity and terminal guards. Lean
proves remaining quantity conservation for arbitrary accepted units. The model
uses one line and does not cover supplier acknowledgements or invoice matching.

## Fixed-asset disposal — tla/finance/AssetDisposal.tla

Depreciation posting and disposal compete for the same asset. An immediate
transaction takes the disposal book-value snapshot and prevents a subsequent
post; a stale posting decision changes accumulated depreciation after disposal.
The `full_lifecycle_with_schedule_totals_exact` regression checks the terminal
post guard and frozen book value. Lean proves the book-value and proceeds split
equations in arbitrary nonnegative units. The model omits useful-life schedule
generation and GL account configuration.

## Revenue recognition posting — tla/finance/RevenuePosting.tla

Two recognizers can observe the same deferred entry, while cancellation can
stop new recognition. The SQLite transaction changes the entry, accumulated
recognized amount and GL journal together; a split read and commit can post
twice. `recognize_is_idempotent_for_recognized_entries` and
`recognize_on_draft_or_cancelled_contract_conflicts` exercise both guards.
Lean proves recognized plus deferred conservation and a balanced journal in
arbitrary units. One entry represents the bounded model; tax and multi-period
scheduling are outside it.

## Gift-card expiry and refund — tla/stored_value/GiftCardExpiry.tla

Expiry removes spendability even when a refund restores balance. The guarded
model keeps an expired card nonspendable; a refund that ignores expiry
resurrects it. `refund_to_date_expired_card_does_not_restore_spendability`
checks the Rust charge guard after a refund. Lean proves refund conservation
and zero spendability after expiry. The model assumes a valid refund to a prior
charge; it does not prove refund authorization or cap refund size in the public
repository API.

## Exchange-rate publication — tla/finance/RatePublication.tla

The current rate and its history entry are one published fact. The guarded
model keeps them together; a split upsert exposes a current rate without its
history. SQLite and Postgres `set_rate` now write both inside one transaction.
The SQLite `failed_history_insert_rolls_back_current_rate` regression injects
a history failure. Lean proves that a published rate is recorded and that
fixed-point division decomposes a scaled value into quotient and bounded
remainder. The model covers one pair and one publication, not rate-source
selection or exchange-rate market correctness.

## Payment-obligation settlement — tla/finance/ObligationSettlement.tla

Two payments compete for one obligation while cancellation or a manual status
change may occur. Serialized payments stay within the amount owed, and a
cancelled obligation cannot be reopened. Both backends now restrict manual
status changes to scheduling/cancellation, leaving payment progress to
`record_payment`. The SQLite
`manual_status_cannot_forge_payment_or_reopen_terminal_obligation` regression
checks that guard. Lean proves the outstanding-balance equation for arbitrary
accepted amounts. The model does not link an obligation to the AP bill it may
reference.

## Cost-layer issues — tla/finance/CostLayerIssue.tla

Two workers compete for the same remaining layer. Under the repository write
lock, accepted issues cannot exceed the layer and quantity is conserved; stale
reads can overissue. FIFO and LIFO now reject nonpositive request quantities
on both backends, tested by `cost_layer_issue_requires_positive_quantity`.
Existing `issue_fifo_consumes_oldest_layer_first` and
`issue_lifo_consumes_newest_layer_first` tie the layer-order choice to Rust.
Lean proves one- and two-layer conservation in arbitrary units. This bounded
model uses one layer and does not cover physical stock movements.

## Inbound shipment cancellation — tla/warehouse/InboundCancelReceipt.tla

A final receipt and cancellation race. The guarded model makes exactly one
terminal result possible; a stale receipt decision can resurrect a cancelled
shipment. The existing `cancel_racing_a_full_receipt_admits_exactly_one`
regression exercises the SQLite implementation. Lean proves expected =
received + outstanding after an accepted partial receipt. The model represents
one line and omits carrier events.

## Vendor-return decision — tla/returns/VendorReturnDecision.tla

Processing and cancellation race for one pending return. A transaction allows
only one terminal decision; split reads let both complete. The new
`processing_and_cancellation_choose_one_terminal_result` regression checks
the SQLite repository. Lean proves that total line credit is additive across
line lists. `credit_generated` is currently a status flag; this model does not
claim that an external supplier credit or vendor-credit row was created.

## Running it

```
formal/tla/check.sh                      # downloads and verifies tla2tools.jar
TLA2TOOLS=/path/to/tla2tools.jar formal/tla/check.sh
```

The checker pins the stable TLA+ Tools v1.7.4 jar by SHA-256. Upstream's
v1.8.0 prerelease replaces the jar at its tag URL, so that URL cannot serve
as a reproducible CI dependency.

Requires Java 11+. The Rust half is
`cargo test -p stateset-core --lib can_transition_to_matches_the_tla_spec`;
the other Rust regressions are named in their sections above.

```
formal/lean/check.sh                     # needs Lean 4.15.0 (elan picks it from lean-toolchain)
cargo test -p stateset-core --lib allocate_rounded_matches_the_lean_model
cargo test -p stateset-core --lib ratable_schedule_matches_lean_minor_unit_model
cargo test -p stateset-core --lib revaluation_journal_matches_lean_signed_model
cargo test -p stateset-core --lib stacked_item_discounts_match_lean_budget_model
cargo test -p stateset-core --lib posting_gate_matches_lean_debit_credit_model
cargo test -p stateset-core --lib straight_line_matches_lean_minor_unit_schedule
cargo test -p stateset-db --lib partial_credit_applications_preserve_memo_and_invoice_balances
cargo test -p stateset-db --lib pick_quantity_claims_cannot_exceed_or_reverse_the_request
cargo test -p stateset-db --lib billing_cycle_snapshots_price_and_discount_at_insert
cargo test -p stateset-db --lib material_consumption_is_bounded_and_serialized
cargo test -p stateset-db --lib material_consumption_overflow_returns_validation_error
cargo test -p stateset-db --lib completion_cannot_exceed_planned_quantity
cargo test -p stateset-db --lib payment_ledger_running_balance_matches_account
cargo test -p stateset-db --lib competing_cycle_count_completions_apply_variance_once
cargo test -p stateset-db --lib receipt_requires_shipment_and_shipping_cannot_resurrect_terminal_order
cargo test -p stateset-db --lib competing_applications_cannot_exceed_vendor_credit
cargo test -p stateset-db --lib concurrent_puts_preserve_one_first_response
cargo test -p stateset-db --lib purge_expired_includes_exact_cutoff_and_frees_key
cargo test -p stateset-db --lib concurrent_redemptions_cannot_overdraw
cargo test -p stateset-db --lib lifetime_points_overflow_preserves_balance_and_ledger
cargo test -p stateset-db --lib competing_applications_cannot_exceed_prepayment
cargo test -p stateset-db --lib competing_hold_releases_preserve_first_audit_record
cargo test -p stateset-db --lib terminal_status_cannot_be_replaced
cargo test -p stateset-db --lib settling_an_existing_cycle_after_cancel_does_not_restore_billing
cargo test -p stateset-db --lib receive_accumulates_concurrent_partial_receipts_without_lost_updates
cargo test -p stateset-db --lib full_lifecycle_with_schedule_totals_exact
cargo test -p stateset-db --lib recognize_is_idempotent_for_recognized_entries
cargo test -p stateset-db --lib refund_to_date_expired_card_does_not_restore_spendability
cargo test -p stateset-db --lib failed_history_insert_rolls_back_current_rate
cargo test -p stateset-db --lib manual_status_cannot_forge_payment_or_reopen_terminal_obligation
cargo test -p stateset-db --lib cost_layer_issue_requires_positive_quantity
cargo test -p stateset-db --lib cancel_racing_a_full_receipt_admits_exactly_one
cargo test -p stateset-db --lib processing_and_cancellation_choose_one_terminal_result
cargo test -p stateset-db --no-default-features --features postgres --test postgres_formal_settlement
cargo test -p stateset-db --lib competing_put_away_completions_record_one_receipt
cargo test -p stateset-db --test inventory_round5_sqlite sqlite_competing_backorder_allocations_cannot_exceed_remaining
cargo test -p stateset-db --no-default-features --features postgres --test postgres_work_order_concurrency
cargo test -p stateset-db --features postgres --test postgres_transfer_order_receipt_race postgres_receipt_requires_shipment_and_ship_preserves_terminal_status
cargo test -p stateset-db --features postgres --test postgres_warranty_claim_guards postgres_competing_claims_consume_one_available_slot
cargo test -p stateset-db --features postgres --test postgres_vendor_credit_race
cargo test -p stateset-db --features postgres --test postgres_edi_terminal_race
cargo test -p stateset-db --features postgres --test postgres_loyalty_overflow
cargo test -p stateset-db --features postgres --test postgres_http_idempotency_expiry
cargo test -p stateset-sync pull_does_not_advance_cursor_when_conflict_resolution_cannot_persist
cargo test -p stateset-db --test sqlite_payment_order_guards concurrent_captures_cannot_exceed_one_order_total
cargo test -p stateset-embedded --test ap_money_guards_test process_payment_run_concurrent_double_process_pays_each_bill_once
```
