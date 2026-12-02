//! Behavioral mutation-evidence contracts for the Governed Kernel & Agentic
//! Economy repositories: kernel economic budgets, agent cards, agent identities,
//! agent reputation, agent validation, A2A quotes & purchases, A2A credit terms,
//! A2A messaging, x402 credit accounts, and x402 payment intents.
#![cfg(feature = "sqlite")]

use chrono::{Duration, Utc};
use rust_decimal_macros::dec;
use stateset_core::{
    A2ACommerceRepository, A2ACreditMovement, A2ACreditTermsRepository, A2AMessagingRepository,
    A2ASkill, AgentCardRepository, AgentIdentityRepository, AgentMetadataEntry,
    AgentReputationRepository, AgentValidationRepository, AgentWalletProofType, CartAddress,
    CreateA2ACreditTerms, CreateA2APurchase, CreateA2AQuote, CreateAgentCard, CreateAgentFeedback,
    CreateAgentFeedbackResponse, CreateAgentIdentity, CreateAgentValidationRequest,
    CreateAgentValidationResponse, CreateX402PaymentIntent, CurrencyCode, EconomicBudget,
    ItemAvailability, KernelPolicy, Money, PurchaseStatus, QuoteStatus, QuotedItem,
    SendA2AAgentMessage, SignX402PaymentIntent, TrustLevel, UpdateAgentCard, UpdateAgentIdentity,
    X402Asset, X402BatchInclusion, X402CreditAdjustment, X402CreditDirection, X402CreditRepository,
    X402Network, X402PaymentIntentRepository, X402SignatureScheme,
};
use stateset_db::{DatabaseConfig, SqliteDatabase};
use uuid::Uuid;

fn list_outbox_events(db: &SqliteDatabase) -> Vec<(String, String, String)> {
    let conn = db.pool().get().expect("conn");
    let mut stmt = conn
        .prepare("SELECT event_type, aggregate_id, payload FROM kernel_outbox ORDER BY id ASC")
        .expect("prepare");
    stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .expect("query")
        .collect::<std::result::Result<Vec<_>, _>>()
        .expect("collect")
}

fn install_abort_trigger(db: &SqliteDatabase) {
    let conn = db.pool().get().expect("conn");
    conn.execute_batch(
        "CREATE TRIGGER block_outbox_abort BEFORE INSERT ON kernel_outbox
         BEGIN
             SELECT RAISE(ABORT, 'injected outbox failure');
         END;",
    )
    .expect("abort trigger");
}

fn install_ignore_trigger(db: &SqliteDatabase) {
    let conn = db.pool().get().expect("conn");
    conn.execute_batch(
        "CREATE TRIGGER block_outbox_ignore BEFORE INSERT ON kernel_outbox
         BEGIN
             SELECT RAISE(IGNORE);
         END;",
    )
    .expect("ignore trigger");
}

fn drop_triggers(db: &SqliteDatabase) {
    let conn = db.pool().get().expect("conn");
    conn.execute_batch(
        "DROP TRIGGER IF EXISTS block_outbox_abort;
         DROP TRIGGER IF EXISTS block_outbox_ignore;",
    )
    .expect("drop triggers");
}

#[test]
fn agentic_economy_mutations_emit_facts_redact_secrets_and_suppress_noops() {
    let db = SqliteDatabase::new(&DatabaseConfig::in_memory()).expect("db");
    let now = Utc::now();

    // 1. Governed Kernel Economic Budget (idempotent replay must emit nothing)
    let executor = db.kernel_executor(KernelPolicy::new("policy-v1"));
    let budget = EconomicBudget::new(
        "budget:agentic-audit-1",
        "agent:buyer-1",
        Money::new(dec!(500.00), CurrencyCode::USD),
        now - Duration::minutes(1),
        now + Duration::days(1),
    )
    .for_scope("tenant:1", "store:1");
    executor.provision_economic_budget(&budget).expect("provision budget");
    let count_after_budget = list_outbox_events(&db).len();
    executor.provision_economic_budget(&budget).expect("idempotent replay");
    assert_eq!(
        list_outbox_events(&db).len(),
        count_after_budget,
        "idempotent budget provisioning must not emit a duplicate fact"
    );

    // 2. Agent Cards (create, update, verify, suspend, reactivate, delete, batch atomic)
    let buyer_card = db
        .agent_cards()
        .create(CreateAgentCard {
            name: "Buyer Agent".into(),
            description: Some("SECRET_CARD_DESCRIPTION".into()),
            wallet_address: "0xbuyer0000000000000000000000000000000001".into(),
            public_key: "SUPER_SECRET_PUBKEY_BUYER".into(),
            a2a_skills: Some(vec![A2ASkill::Buy, A2ASkill::RequestQuote]),
            endpoint_url: Some("https://secret-buyer.internal/hook".into()),
            metadata: Some(r#"{"api_secret":"SECRET_CARD_METADATA"}"#.into()),
            ..Default::default()
        })
        .expect("buyer card");
    let seller_card = db
        .agent_cards()
        .create(CreateAgentCard {
            name: "Seller Agent".into(),
            wallet_address: "0xseller00000000000000000000000000000002".into(),
            public_key: "SUPER_SECRET_PUBKEY_SELLER".into(),
            a2a_skills: Some(vec![A2ASkill::Sell, A2ASkill::Quote]),
            ..Default::default()
        })
        .expect("seller card");
    db.agent_cards()
        .update(
            seller_card.id,
            UpdateAgentCard {
                description: Some("SECRET_UPDATED_DESC".into()),
                ..Default::default()
            },
        )
        .expect("update card");
    db.agent_cards().verify(seller_card.id, TrustLevel::Verified, "kyb-v1").expect("verify card");
    let temp_card = db
        .agent_cards()
        .create(CreateAgentCard {
            name: "Temp Agent".into(),
            wallet_address: "0xtemp0000000000000000000000000000000003".into(),
            public_key: "SUPER_SECRET_PUBKEY_TEMP".into(),
            ..Default::default()
        })
        .expect("temp card");
    db.agent_cards().suspend(temp_card.id, "SECRET_SUSPENSION_PROSE").expect("suspend card");
    db.agent_cards().reactivate(temp_card.id).expect("reactivate card");
    db.agent_cards().delete(temp_card.id).expect("delete card");
    db.agent_cards()
        .create_batch_atomic(vec![
            CreateAgentCard {
                name: "Batch Agent 1".into(),
                wallet_address: "0xbatch100000000000000000000000000000004".into(),
                public_key: "SECRET_BATCH_PUBKEY_1".into(),
                ..Default::default()
            },
            CreateAgentCard {
                name: "Batch Agent 2".into(),
                wallet_address: "0xbatch200000000000000000000000000000005".into(),
                public_key: "SECRET_BATCH_PUBKEY_2".into(),
                ..Default::default()
            },
        ])
        .expect("batch atomic cards");

    // 3. Agent Identities (ERC-8004)
    db.agent_identities()
        .register(CreateAgentIdentity {
            agent_registry: "eip155:8453:0xreg".into(),
            agent_id: "agent-42".into(),
            agent_uri: "ipfs://bafy-agent-42".into(),
            agent_wallet: Some("0xwallet42".into()),
            owner_address: Some("0xowner42".into()),
            agent_card_id: Some(buyer_card.id),
            registration: Some(r#"{"secret":"SECRET_REGISTRATION_JSON"}"#.into()),
            registration_hash: Some("0xreghash".into()),
            wallet_proof_type: Some(AgentWalletProofType::Eip712),
            wallet_proof: Some("SECRET_WALLET_PROOF_SIG".into()),
            wallet_proof_chain_id: Some(8453),
            wallet_proof_deadline: None,
            active: Some(true),
        })
        .expect("register identity");
    db.agent_identities()
        .update(
            "eip155:8453:0xreg",
            "agent-42",
            UpdateAgentIdentity { active: Some(true), ..Default::default() },
        )
        .expect("update identity");
    db.agent_identities()
        .set_agent_wallet(
            "eip155:8453:0xreg",
            "agent-42",
            "0xwallet42-v2",
            Some(AgentWalletProofType::Erc1271),
            Some("SECRET_ROTATED_WALLET_PROOF"),
            Some(8453),
            None,
        )
        .expect("set wallet");
    db.agent_identities().clear_agent_wallet("eip155:8453:0xreg", "agent-42").expect("clear");
    db.agent_identities()
        .set_metadata(
            "eip155:8453:0xreg",
            "agent-42",
            AgentMetadataEntry {
                metadata_key: "capability_token".into(),
                metadata_value: b"SUPER_SECRET_RAW_BYTES".to_vec(),
            },
        )
        .expect("set metadata");
    db.agent_identities()
        .delete_metadata("eip155:8453:0xreg", "agent-42", "capability_token")
        .expect("delete metadata");
    let count_after_meta_del = list_outbox_events(&db).len();
    db.agent_identities()
        .delete_metadata("eip155:8453:0xreg", "agent-42", "capability_token")
        .expect("repeat delete metadata");
    assert_eq!(
        list_outbox_events(&db).len(),
        count_after_meta_del,
        "repeat delete_metadata must not emit a duplicate fact"
    );

    // 4. Agent Reputation (ERC-8004)
    let fb = db
        .agent_reputation()
        .give_feedback(CreateAgentFeedback {
            agent_registry: "eip155:8453:0xreg".into(),
            agent_id: "agent-42".into(),
            client_address: "0xclient1".into(),
            value: 95,
            value_decimals: 0,
            tag1: Some("speed".into()),
            tag2: None,
            endpoint: Some("https://secret-feedback-endpoint.internal".into()),
            feedback_uri: Some("ipfs://SECRET_FEEDBACK_URI".into()),
            feedback_hash: Some("0xfbhash".into()),
        })
        .expect("give feedback");
    db.agent_reputation()
        .append_response(CreateAgentFeedbackResponse {
            agent_registry: "eip155:8453:0xreg".into(),
            agent_id: "agent-42".into(),
            client_address: "0xclient1".into(),
            feedback_index: fb.feedback_index,
            responder_address: "0xresponder1".into(),
            response_uri: "ipfs://SECRET_FEEDBACK_RESPONSE_URI".into(),
            response_hash: Some("0xresphash".into()),
        })
        .expect("append feedback response");
    db.agent_reputation()
        .revoke_feedback("eip155:8453:0xreg", "agent-42", "0xclient1", fb.feedback_index)
        .expect("revoke feedback");

    // 5. Agent Validation (ERC-8004)
    db.agent_validation()
        .request_validation(CreateAgentValidationRequest {
            request_hash: "0xvalreq01".into(),
            agent_registry: "eip155:8453:0xreg".into(),
            agent_id: "agent-42".into(),
            validator_address: "0xvalidator1".into(),
            request_uri: "https://secret-validation-request.internal".into(),
        })
        .expect("request validation");
    db.agent_validation()
        .respond_validation(
            "0xvalreq01",
            CreateAgentValidationResponse {
                response: 98,
                response_uri: Some("https://secret-validation-response.internal".into()),
                response_hash: Some("0xvalresphash".into()),
                tag: Some("tee".into()),
            },
        )
        .expect("respond validation");

    // 6. A2A Quotes & Purchases (including idempotent link_purchase_to_order)
    let quoted_item = QuotedItem {
        line_number: 1,
        sku: Some("SKU-AI-1".into()),
        name: "Compute Pack".into(),
        quantity: 2,
        unit_price: dec!(25.00),
        total: dec!(50.00),
        availability: ItemAvailability::InStock,
        lead_time_days: None,
    };
    let quote = db
        .a2a_quotes()
        .create_quote(CreateA2AQuote {
            buyer_agent_id: buyer_card.id,
            seller_agent_id: seller_card.id,
            items: vec![quoted_item.clone()],
            subtotal: dec!(50.00),
            tax_amount: None,
            shipping_amount: None,
            discount_amount: None,
            total: dec!(50.00),
            currency: Some(CurrencyCode::USD),
            payment_network: Some(X402Network::SetChain),
            payment_asset: Some(X402Asset::Usdc),
            shipping_address: Some(CartAddress {
                first_name: "SecretFirst".into(),
                last_name: "SecretLast".into(),
                company: None,
                line1: "999 SECRET AVENUE".into(),
                line2: None,
                city: "San Francisco".into(),
                state: Some("CA".into()),
                postal_code: "94107".into(),
                country: "US".into(),
                phone: None,
                email: None,
            }),
            valid_until: now + Duration::hours(24),
            notes: Some("SECRET_QUOTE_NOTE".into()),
            metadata: Some("SECRET_QUOTE_META".into()),
        })
        .expect("create quote");
    db.a2a_quotes().update_quote_status(quote.id, QuoteStatus::Quoted).expect("quote status");
    let purchase = db
        .a2a_purchases()
        .create_purchase(CreateA2APurchase {
            buyer_agent_id: buyer_card.id,
            seller_agent_id: seller_card.id,
            quote_id: Some(quote.id),
            payment_intent_id: None,
            items: vec![quoted_item],
            total: dec!(50.00),
            currency: Some(CurrencyCode::USD),
            fulfillment_type: Some("digital".into()),
            notes: Some("SECRET_PURCHASE_NOTE".into()),
            metadata: Some("SECRET_PURCHASE_META".into()),
        })
        .expect("create purchase");
    let order_id = Uuid::new_v4();
    db.a2a_purchases().link_purchase_to_order(purchase.id, order_id).expect("link order");
    let count_after_link = list_outbox_events(&db).len();
    db.a2a_purchases()
        .link_purchase_to_order(purchase.id, order_id)
        .expect("idempotent link order");
    assert_eq!(
        list_outbox_events(&db).len(),
        count_after_link,
        "idempotent link_purchase_to_order must not emit a duplicate fact"
    );
    db.a2a_purchases()
        .update_purchase_status(purchase.id, PurchaseStatus::PaymentPending)
        .expect("payment pending");
    db.a2a_purchases().update_purchase_status(purchase.id, PurchaseStatus::Shipped).expect("ship");
    db.a2a_purchases()
        .confirm_delivery(
            purchase.id,
            "SECRET_DELIVERY_SIGNATURE",
            Some(5),
            Some("SECRET_BUYER_FEEDBACK"),
        )
        .expect("confirm delivery");

    // 7. A2A Credit Terms
    let terms = db
        .a2a_credit_terms()
        .create_terms(CreateA2ACreditTerms {
            tenant_id: "tenant:1".into(),
            creditor_agent_id: seller_card.id.to_string(),
            debtor_agent_id: buyer_card.id.to_string(),
            credit_limit: dec!(1000.00),
            currency: Some("USD".into()),
            payment_terms: None,
            min_trust_tier: None,
        })
        .expect("create terms");
    db.a2a_credit_terms()
        .charge(A2ACreditMovement {
            tenant_id: "tenant:1".into(),
            terms_id: terms.id,
            amount: dec!(100.00),
            reference_id: Some("ref-1".into()),
            notes: Some("SECRET_CREDIT_TERMS_NOTE".into()),
        })
        .expect("charge terms");
    db.a2a_credit_terms()
        .record_payment(A2ACreditMovement {
            tenant_id: "tenant:1".into(),
            terms_id: terms.id,
            amount: dec!(40.00),
            reference_id: Some("pay-1".into()),
            notes: Some("SECRET_CREDIT_REPAY_NOTE".into()),
        })
        .expect("repay terms");

    // 8. A2A Messaging
    let msg = db
        .a2a_messages()
        .send_message(SendA2AAgentMessage {
            tenant_id: "tenant:1".into(),
            conversation_id: None,
            from_agent_id: buyer_card.id,
            to_agent_id: seller_card.id,
            message_type: "quote.request".into(),
            payload: serde_json::json!({"body": "SECRET_A2A_MESSAGE_PAYLOAD"}),
            max_attempts: Some(3),
        })
        .expect("send message");
    db.a2a_messages()
        .fail_message("tenant:1", msg.id, "SECRET_MESSAGE_FAILURE_ERROR")
        .expect("fail message");
    db.a2a_messages().acknowledge_message("tenant:1", msg.id).expect("ack message");

    // 9. x402 Credits (idempotent get_or_create_account + credit/debit)
    db.x402_credits()
        .get_or_create_account("0xpayer_credit", X402Asset::Usdc, X402Network::SetChain)
        .expect("create x402 account");
    let count_after_acct = list_outbox_events(&db).len();
    db.x402_credits()
        .get_or_create_account("0xpayer_credit", X402Asset::Usdc, X402Network::SetChain)
        .expect("idempotent get x402 account");
    assert_eq!(
        list_outbox_events(&db).len(),
        count_after_acct,
        "idempotent get_or_create_account must not emit a duplicate fact"
    );
    db.x402_credits()
        .adjust_balance(X402CreditAdjustment {
            payer_address: "0xpayer_credit".into(),
            asset: X402Asset::Usdc,
            network: X402Network::SetChain,
            direction: X402CreditDirection::Credit,
            amount: 5_000_000,
            reason: Some("SECRET_X402_CREDIT_REASON".into()),
            reference_id: Some("topup-1".into()),
            metadata: Some("SECRET_X402_CREDIT_META".into()),
        })
        .expect("credit x402");
    db.x402_credits()
        .adjust_balance(X402CreditAdjustment {
            payer_address: "0xpayer_credit".into(),
            asset: X402Asset::Usdc,
            network: X402Network::SetChain,
            direction: X402CreditDirection::Debit,
            amount: 1_000_000,
            reason: Some("SECRET_X402_DEBIT_REASON".into()),
            reference_id: Some("charge-1".into()),
            metadata: None,
        })
        .expect("debit x402");

    // 10. x402 Payment Intents (full lifecycle: create, sign, sequence, batch, settle, fail, expire, cancel, batch_atomic, 0-row sweep)
    let intent = db
        .x402_payment_intents()
        .create(CreateX402PaymentIntent {
            payer_address: "0xpayer_intent".into(),
            payee_address: "0xpayee_intent".into(),
            amount: 2_000_000,
            asset: X402Asset::Usdc,
            network: X402Network::SetChain,
            signature_scheme: Some(X402SignatureScheme::Ed25519),
            resource_uri: Some("https://secret-resource.internal/paid-endpoint".into()),
            description: Some("SECRET_INTENT_DESC".into()),
            metadata: Some("SECRET_INTENT_META".into()),
            ..Default::default()
        })
        .expect("create x402 intent");
    let mut signable = intent.clone();
    signable.sign_with_ed25519(&[9u8; 32]).expect("sign local");
    let payer_sig = signable.payer_signature.clone().expect("sig");
    let payer_pk = signable.payer_public_key.clone().expect("pk");
    let signed = db
        .x402_payment_intents()
        .sign(
            intent.id,
            SignX402PaymentIntent {
                intent_id: intent.id,
                signature_scheme: Some(X402SignatureScheme::Ed25519),
                signature: payer_sig.clone(),
                public_key: payer_pk.clone(),
                signature_bundle: None,
                public_key_bundle: None,
            },
        )
        .expect("sign persisted intent");
    let batch_id = Uuid::new_v4();
    let sequenced = db
        .x402_payment_intents()
        .mark_sequenced(signed.id, 100, batch_id)
        .expect("sequence intent");
    let leaf = sequenced.batch_leaf_hash().expect("leaf");
    let inclusion = X402BatchInclusion::from_leaves(&[leaf], 0).expect("inclusion");
    db.x402_payment_intents().mark_batched(sequenced.id, &inclusion).expect("batch intent");
    db.x402_payment_intents()
        .mark_settled(sequenced.id, "0xtxhash_settled_1", 12345)
        .expect("settle");

    let fail_intent = db
        .x402_payment_intents()
        .create(CreateX402PaymentIntent {
            payer_address: "0xpayer_fail".into(),
            payee_address: "0xpayee_fail".into(),
            amount: 500_000,
            asset: X402Asset::Usdc,
            network: X402Network::SetChain,
            ..Default::default()
        })
        .expect("create fail intent");
    db.x402_payment_intents()
        .mark_failed(fail_intent.id, "SECRET_INTENT_FAILURE_REASON")
        .expect("mark failed");

    let exp_intent = db
        .x402_payment_intents()
        .create(CreateX402PaymentIntent {
            payer_address: "0xpayer_exp".into(),
            payee_address: "0xpayee_exp".into(),
            amount: 500_000,
            asset: X402Asset::Usdc,
            network: X402Network::SetChain,
            ..Default::default()
        })
        .expect("create exp intent");
    db.x402_payment_intents().mark_expired(exp_intent.id).expect("mark expired");

    let cancel_intent = db
        .x402_payment_intents()
        .create(CreateX402PaymentIntent {
            payer_address: "0xpayer_cancel".into(),
            payee_address: "0xpayee_cancel".into(),
            amount: 500_000,
            asset: X402Asset::Usdc,
            network: X402Network::SetChain,
            ..Default::default()
        })
        .expect("create cancel intent");
    db.x402_payment_intents().cancel(cancel_intent.id).expect("cancel intent");

    let count_before_empty_sweep = list_outbox_events(&db).len();
    let swept = db.x402_payment_intents().expire_stale_intents().expect("empty sweep");
    assert_eq!(swept, 0);
    assert_eq!(
        list_outbox_events(&db).len(),
        count_before_empty_sweep,
        "0-row expire_stale_intents sweep must not emit a fact"
    );

    // Force one stale intent in the past and verify sweep emits x402_intent.stale_expired
    let stale_intent = db
        .x402_payment_intents()
        .create(CreateX402PaymentIntent {
            payer_address: "0xpayer_stale".into(),
            payee_address: "0xpayee_stale".into(),
            amount: 100_000,
            asset: X402Asset::Usdc,
            network: X402Network::SetChain,
            ..Default::default()
        })
        .expect("create stale intent");
    db.pool()
        .get()
        .expect("conn")
        .execute(
            "UPDATE x402_payment_intents SET valid_until = 1 WHERE id = ?",
            [stale_intent.id.to_string()],
        )
        .expect("backdate valid_until");
    let swept_stale = db.x402_payment_intents().expire_stale_intents().expect("stale sweep");
    assert_eq!(swept_stale, 1);

    db.x402_payment_intents()
        .create_batch_atomic(vec![
            CreateX402PaymentIntent {
                payer_address: "0xpayer_batch".into(),
                payee_address: "0xpayee_batch".into(),
                amount: 100_000,
                asset: X402Asset::Usdc,
                network: X402Network::SetChain,
                ..Default::default()
            },
            CreateX402PaymentIntent {
                payer_address: "0xpayer_batch".into(),
                payee_address: "0xpayee_batch".into(),
                amount: 200_000,
                asset: X402Asset::Usdc,
                network: X402Network::SetChain,
                ..Default::default()
            },
        ])
        .expect("batch atomic intents");

    // Verify all expected event types were emitted
    let events = list_outbox_events(&db);
    let types: Vec<&str> = events.iter().map(|(t, _, _)| t.as_str()).collect();
    for expected in [
        "kernel.economic_budget_provisioned",
        "agent_card.created",
        "agent_card.updated",
        "agent_card.verified",
        "agent_card.suspended",
        "agent_card.reactivated",
        "agent_card.deleted",
        "agent_identity.registered",
        "agent_identity.updated",
        "agent_identity.wallet_set",
        "agent_identity.wallet_cleared",
        "agent_identity.metadata_set",
        "agent_identity.metadata_deleted",
        "agent_feedback.recorded",
        "agent_feedback.response_appended",
        "agent_feedback.revoked",
        "agent_validation.requested",
        "agent_validation.responded",
        "a2a_quote.created",
        "a2a_quote.status_changed",
        "a2a_purchase.created",
        "a2a_purchase.order_linked",
        "a2a_purchase.status_changed",
        "a2a_purchase.delivery_confirmed",
        "a2a_credit_terms.created",
        "a2a_credit_terms.movement_recorded",
        "a2a_message.sent",
        "a2a_message.failed",
        "a2a_message.acknowledged",
        "x402_credit.account_created",
        "x402_credit.adjusted",
        "x402_intent.created",
        "x402_intent.signed",
        "x402_intent.sequenced",
        "x402_intent.batched",
        "x402_intent.settled",
        "x402_intent.failed",
        "x402_intent.expired",
        "x402_intent.cancelled",
        "x402_intent.stale_expired",
    ] {
        assert!(
            types.contains(&expected),
            "missing expected outbox event `{expected}` in {types:?}"
        );
    }

    // Verify zero PII / secrets / signatures / raw payloads leaked into any outbox payload
    let all_payloads: String =
        events.iter().map(|(_, _, p)| p.as_str()).collect::<Vec<_>>().join("\n");
    for secret in [
        "SECRET_CARD_DESCRIPTION",
        "SUPER_SECRET_PUBKEY_BUYER",
        "SUPER_SECRET_PUBKEY_SELLER",
        "SECRET_CARD_METADATA",
        "secret-buyer.internal",
        "SECRET_UPDATED_DESC",
        "SECRET_SUSPENSION_PROSE",
        "SECRET_REGISTRATION_JSON",
        "SECRET_WALLET_PROOF_SIG",
        "SECRET_ROTATED_WALLET_PROOF",
        "SUPER_SECRET_RAW_BYTES",
        "secret-feedback-endpoint.internal",
        "SECRET_FEEDBACK_URI",
        "SECRET_FEEDBACK_RESPONSE_URI",
        "secret-validation-request.internal",
        "secret-validation-response.internal",
        "999 SECRET AVENUE",
        "SecretFirst",
        "SECRET_QUOTE_NOTE",
        "SECRET_QUOTE_META",
        "SECRET_PURCHASE_NOTE",
        "SECRET_PURCHASE_META",
        "SECRET_DELIVERY_SIGNATURE",
        "SECRET_BUYER_FEEDBACK",
        "SECRET_CREDIT_TERMS_NOTE",
        "SECRET_CREDIT_REPAY_NOTE",
        "SECRET_A2A_MESSAGE_PAYLOAD",
        "SECRET_MESSAGE_FAILURE_ERROR",
        "SECRET_X402_CREDIT_REASON",
        "SECRET_X402_CREDIT_META",
        "SECRET_X402_DEBIT_REASON",
        "secret-resource.internal",
        "SECRET_INTENT_DESC",
        "SECRET_INTENT_META",
        "SECRET_INTENT_FAILURE_REASON",
        payer_sig.as_str(),
        payer_pk.as_str(),
    ] {
        assert!(
            !all_payloads.contains(secret),
            "sensitive value `{secret}` leaked into kernel_outbox payload!"
        );
    }
}

#[test]
fn agentic_economy_mutations_rollback_under_abort_and_silent_ignore_triggers() {
    for mode in ["abort", "ignore"] {
        let db = SqliteDatabase::new(&DatabaseConfig::in_memory()).expect("db");
        let now = Utc::now();

        // Seed valid buyer & seller cards before installing triggers for A2A quote test
        let buyer_card = db
            .agent_cards()
            .create(CreateAgentCard {
                name: "Rollback Buyer".into(),
                wallet_address: "0xrb_buyer".into(),
                public_key: "pk_buyer".into(),
                a2a_skills: Some(vec![A2ASkill::Buy, A2ASkill::RequestQuote]),
                ..Default::default()
            })
            .expect("buyer");
        let seller_card = db
            .agent_cards()
            .create(CreateAgentCard {
                name: "Rollback Seller".into(),
                wallet_address: "0xrb_seller".into(),
                public_key: "pk_seller".into(),
                a2a_skills: Some(vec![A2ASkill::Sell, A2ASkill::Quote]),
                ..Default::default()
            })
            .expect("seller");
        let baseline_events = list_outbox_events(&db).len();

        if mode == "abort" {
            install_abort_trigger(&db);
        } else {
            install_ignore_trigger(&db);
        }

        // 1. Economic budget provisioning must roll back
        let executor = db.kernel_executor(KernelPolicy::new("policy-rb"));
        let budget = EconomicBudget::new(
            "budget:rb-1",
            "agent:rb",
            Money::new(dec!(100.00), CurrencyCode::USD),
            now - Duration::minutes(1),
            now + Duration::days(1),
        )
        .for_scope("tenant:rb", "store:rb");
        assert!(executor.provision_economic_budget(&budget).is_err(), "{mode}: budget");
        assert!(executor.economic_budget_status("budget:rb-1").expect("status").is_none());

        // 2. Agent card creation must roll back
        assert!(
            db.agent_cards()
                .create(CreateAgentCard {
                    name: "Should Rollback".into(),
                    wallet_address: "0xrb_card".into(),
                    public_key: "pk".into(),
                    ..Default::default()
                })
                .is_err(),
            "{mode}: agent card"
        );
        assert!(db.agent_cards().get_by_wallet("0xrb_card").expect("get").is_none());

        // 3. Agent identity registration must roll back
        assert!(
            db.agent_identities()
                .register(CreateAgentIdentity {
                    agent_registry: "reg:rb".into(),
                    agent_id: "id:rb".into(),
                    agent_uri: "ipfs://rb".into(),
                    ..Default::default()
                })
                .is_err(),
            "{mode}: agent identity"
        );
        assert!(db.agent_identities().get("reg:rb", "id:rb").expect("get").is_none());

        // 4. Agent reputation feedback must roll back
        assert!(
            db.agent_reputation()
                .give_feedback(CreateAgentFeedback {
                    agent_registry: "reg:rb".into(),
                    agent_id: "id:rb".into(),
                    client_address: "0xclient_rb".into(),
                    value: 90,
                    value_decimals: 0,
                    ..Default::default()
                })
                .is_err(),
            "{mode}: agent feedback"
        );
        assert!(
            db.agent_reputation()
                .read_feedback("reg:rb", "id:rb", "0xclient_rb", 1)
                .expect("read")
                .is_none()
        );

        // 5. Agent validation request must roll back
        assert!(
            db.agent_validation()
                .request_validation(CreateAgentValidationRequest {
                    request_hash: "0xrb_val".into(),
                    agent_registry: "reg:rb".into(),
                    agent_id: "id:rb".into(),
                    validator_address: "0xval".into(),
                    request_uri: "https://val".into(),
                })
                .is_err(),
            "{mode}: agent validation"
        );
        assert!(
            db.agent_validation()
                .get_agent_validations("reg:rb", "id:rb")
                .expect("list")
                .is_empty()
        );

        // 6. A2A quote creation must roll back
        assert!(
            db.a2a_quotes()
                .create_quote(CreateA2AQuote {
                    buyer_agent_id: buyer_card.id,
                    seller_agent_id: seller_card.id,
                    items: vec![QuotedItem {
                        line_number: 1,
                        sku: Some("SKU-RB".into()),
                        name: "RB Item".into(),
                        quantity: 1,
                        unit_price: dec!(10.00),
                        total: dec!(10.00),
                        availability: ItemAvailability::InStock,
                        lead_time_days: None,
                    }],
                    subtotal: dec!(10.00),
                    tax_amount: None,
                    shipping_amount: None,
                    discount_amount: None,
                    total: dec!(10.00),
                    currency: Some(CurrencyCode::USD),
                    payment_network: None,
                    payment_asset: None,
                    shipping_address: None,
                    valid_until: now + Duration::hours(1),
                    notes: None,
                    metadata: None,
                })
                .is_err(),
            "{mode}: a2a quote"
        );
        assert_eq!(db.a2a_quotes().count_quotes(Default::default()).expect("count"), 0);

        // 7. A2A credit terms creation must roll back
        assert!(
            db.a2a_credit_terms()
                .create_terms(CreateA2ACreditTerms {
                    tenant_id: "tenant:rb".into(),
                    creditor_agent_id: seller_card.id.to_string(),
                    debtor_agent_id: buyer_card.id.to_string(),
                    credit_limit: dec!(500.00),
                    currency: Some("USD".into()),
                    payment_terms: None,
                    min_trust_tier: None,
                })
                .is_err(),
            "{mode}: a2a credit terms"
        );
        assert!(
            db.a2a_credit_terms()
                .list_terms(stateset_core::A2ACreditTermsFilter {
                    tenant_id: "tenant:rb".into(),
                    ..Default::default()
                })
                .expect("list")
                .is_empty()
        );

        // 8. A2A message send must roll back
        assert!(
            db.a2a_messages()
                .send_message(SendA2AAgentMessage {
                    tenant_id: "tenant:rb".into(),
                    conversation_id: None,
                    from_agent_id: buyer_card.id,
                    to_agent_id: seller_card.id,
                    message_type: "ping".into(),
                    payload: serde_json::json!({}),
                    max_attempts: None,
                })
                .is_err(),
            "{mode}: a2a message"
        );
        assert!(
            db.a2a_messages()
                .list_messages(stateset_core::A2AAgentMessageFilter {
                    tenant_id: "tenant:rb".into(),
                    ..Default::default()
                })
                .expect("list")
                .is_empty()
        );

        // 9. x402 credit balance adjustment must roll back
        assert!(
            db.x402_credits()
                .adjust_balance(X402CreditAdjustment {
                    payer_address: "0xrb_credit".into(),
                    asset: X402Asset::Usdc,
                    network: X402Network::SetChain,
                    direction: X402CreditDirection::Credit,
                    amount: 1_000_000,
                    reason: None,
                    reference_id: None,
                    metadata: None,
                })
                .is_err(),
            "{mode}: x402 credit"
        );
        assert!(
            db.x402_credits()
                .get_account("0xrb_credit", X402Asset::Usdc, X402Network::SetChain)
                .expect("acct")
                .is_none()
        );

        // 10. x402 payment intent creation must roll back
        assert!(
            db.x402_payment_intents()
                .create(CreateX402PaymentIntent {
                    payer_address: "0xrb_intent".into(),
                    payee_address: "0xrb_payee".into(),
                    amount: 1_000_000,
                    asset: X402Asset::Usdc,
                    network: X402Network::SetChain,
                    ..Default::default()
                })
                .is_err(),
            "{mode}: x402 intent"
        );
        assert_eq!(db.x402_payment_intents().count(Default::default()).expect("count"), 0);

        assert_eq!(
            list_outbox_events(&db).len(),
            baseline_events,
            "{mode}: no outbox rows may exist after rolled-back mutations"
        );

        // Drop triggers and confirm clean retry succeeds with exactly one budget fact
        drop_triggers(&db);
        executor.provision_economic_budget(&budget).expect("retry budget");
        assert_eq!(list_outbox_events(&db).len(), baseline_events + 1);
    }
}
