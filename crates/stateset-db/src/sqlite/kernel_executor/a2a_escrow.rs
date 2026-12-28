//! Governed A2A escrow and dispute lifecycle execution.
use super::*;

impl SqliteKernelExecutor {
    /// Preview or atomically create an A2A escrow in `created` status.
    pub fn execute_create_a2a_escrow(
        &self,
        command: &CommandEnvelope<CreateA2AEscrow>,
    ) -> Result<ExecutionReceipt<A2AEscrow>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::create(CREATE_A2A_ESCROW_COMMAND),
            "a2a_escrow",
        )?
        .require_tenant_scope()
        .then_guard(|run| create_escrow_guard(input, run.started_at))
        .then_guard(|_| {
            economic_asset_guard(
                command.commitment.as_ref(),
                input.amount,
                &canonical_escrow_asset(&input.asset),
            )
        });
        let request_hash = run.request_hash.clone();
        let started_at = run.started_at;

        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "a2a_escrow")?
            {
                return Ok(receipt);
            }
            if run.is_preview() {
                let mut receipt = run.previewed();
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }

            let id = Uuid::new_v4().to_string();
            let created = A2AEscrow {
                id: id.clone(),
                tenant_id: run.tenant_scope().0.to_string(),
                store_id: run.tenant_scope().1.to_string(),
                status: A2AEscrowStatus::Created,
                quote_id: input.quote_id.clone(),
                payment_id: input.payment_id.clone(),
                buyer_address: input.buyer_address.clone(),
                seller_address: input.seller_address.clone(),
                amount: escrow_legacy_amount(input).ok_or_else(|| {
                    to_sql_err(CommerceError::ValidationError(
                        "escrow amount cannot be represented in legacy minor units".into(),
                    ))
                })?,
                amount_decimal: input.amount,
                asset: canonical_escrow_asset(&input.asset),
                network: input.network.clone(),
                release_conditions: input.release_conditions.clone(),
                funded_at: None,
                released_at: None,
                disputed_at: None,
                dispute_id: None,
                expires_at: input.expires_at,
                auto_release_after: input.auto_release_after,
                metadata: input.metadata.clone(),
                created_at: started_at,
                updated_at: started_at,
            };
            let release_conditions = serde_json::to_string(&created.release_conditions)
                .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
            let metadata = created
                .metadata
                .as_ref()
                .map(serde_json::to_string)
                .transpose()
                .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
            tx.execute(
                "INSERT INTO a2a_escrows (
                    id, status, quote_id, payment_id, buyer_address, seller_address,
                    amount, amount_decimal, asset, network, release_conditions,
                    funded_at, released_at, disputed_at, dispute_id, expires_at,
                    auto_release_after, metadata, created_at, updated_at, tenant_id, store_id
                 ) VALUES (?, 'created', ?, ?, ?, ?, ?, ?, ?, ?, ?, NULL, NULL, NULL, NULL, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    &created.id,
                    &created.quote_id,
                    &created.payment_id,
                    &created.buyer_address,
                    &created.seller_address,
                    created.amount,
                    created.amount_decimal.to_string(),
                    &created.asset,
                    &created.network,
                    release_conditions,
                    created.expires_at.to_rfc3339(),
                    created.auto_release_after.map(|value| value.to_rfc3339()),
                    metadata,
                    created.created_at.to_rfc3339(),
                    created.updated_at.to_rfc3339(),
                    &created.tenant_id,
                    &created.store_id,
                ],
            )?;
            let event = run.event(
                "a2a.escrow_created.v1",
                "a2a_escrow",
                id.clone(),
                serde_json::json!({
                    "escrow_id": &created.id,
                    "quote_id": &created.quote_id,
                    "payment_id": &created.payment_id,
                    "buyer_address": &created.buyer_address,
                    "seller_address": &created.seller_address,
                    "amount_decimal": created.amount_decimal.to_string(),
                    "asset": &created.asset,
                    "network": &created.network,
                    "status": "created",
                }),
            );
            append_kernel_event_tx(tx, &event)?;
            let mut receipt = run.succeeded(created, Some(id), None, None, vec![event.id]);
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically move a created A2A escrow into active custody.
    pub fn execute_fund_a2a_escrow(
        &self,
        command: &CommandEnvelope<FundA2AEscrow>,
    ) -> Result<ExecutionReceipt<A2AEscrow>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::unversioned(FUND_A2A_ESCROW_COMMAND, ESCROW_UNVERSIONED),
            "a2a_escrow",
        )?
        .require_tenant_scope()
        .then_guard(|_| escrow_id_guard(&command.payload.escrow_id));
        let request_hash = run.request_hash.clone();
        let started_at = run.started_at;
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "a2a_escrow")?
            {
                return Ok(receipt);
            }
            let loaded = load_a2a_escrow_sqlite(
                tx,
                &command.payload.escrow_id,
                run.tenant_scope().0,
                run.tenant_scope().1,
            )
            .optional()?;
            let escrow = match plan_fund_escrow(loaded, started_at) {
                PlanOutcome::Reject { rejection, aggregate_id, .. } => {
                    let mut receipt = run.rejected_by(&rejection);
                    receipt.aggregate_id = aggregate_id;
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                PlanOutcome::Proceed(escrow) => escrow,
            };
            if let Some(rejection) = economic_asset_guard(
                command.commitment.as_ref(),
                escrow.amount_decimal,
                &escrow.asset,
            ) {
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = Some(escrow.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if run.is_preview() {
                let mut receipt = run.previewed();
                receipt.aggregate_id = Some(escrow.id.clone());
                receipt.result = Some(escrow);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if tx.execute(
                "UPDATE a2a_escrows SET status = 'active', funded_at = ?, updated_at = ?
                 WHERE id = ? AND status = 'created'",
                params![started_at.to_rfc3339(), started_at.to_rfc3339(), &escrow.id],
            )? == 0
            {
                return Err(to_sql_err(CommerceError::Conflict(
                    "A2A escrow was modified concurrently".into(),
                )));
            }
            let mut event =
                a2a_transition_event(command, &escrow, "a2a.escrow_funded.v1", "active", None);
            attach_command_context(&mut event, command);
            append_kernel_event_tx(tx, &event)?;
            let aggregate_id = escrow.id.clone();
            let mut receipt = run.succeeded(escrow, Some(aggregate_id), None, None, vec![event.id]);
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically freeze an active escrow for dispute resolution.
    pub fn execute_dispute_a2a_escrow(
        &self,
        command: &CommandEnvelope<DisputeA2AEscrow>,
    ) -> Result<ExecutionReceipt<A2AEscrow>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::unversioned(DISPUTE_A2A_ESCROW_COMMAND, ESCROW_UNVERSIONED),
            "a2a_escrow",
        )?
        .require_tenant_scope()
        .then_guard(|_| dispute_escrow_guard(&command.payload));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "a2a_escrow")?
            {
                return Ok(receipt);
            }
            let mut escrow = match load_a2a_escrow_sqlite(
                tx,
                &command.payload.escrow_id,
                run.tenant_scope().0,
                run.tenant_scope().1,
            ) {
                Ok(escrow) => escrow,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.a2a.escrow_not_found",
                        "A2A escrow does not exist",
                        RetryDisposition::Never,
                        "a2a_escrow",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(error) => return Err(error),
            };
            if !matches!(escrow.status, A2AEscrowStatus::Funded | A2AEscrowStatus::Active) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.escrow_not_disputable",
                    &format!("cannot dispute escrow in {} status", escrow.status),
                    RetryDisposition::Never,
                    "a2a_escrow",
                );
                receipt.aggregate_id = Some(escrow.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            escrow.status = A2AEscrowStatus::Disputed;
            escrow.disputed_at = Some(started_at);
            escrow.updated_at = started_at;
            let mut metadata = escrow
                .metadata
                .take()
                .and_then(|value| value.as_object().cloned())
                .unwrap_or_default();
            metadata.insert(
                "dispute".into(),
                serde_json::json!({
                    "reason": command.payload.reason,
                    "category": command.payload.category,
                    "disputed_at": started_at,
                    "principal_id": command.principal.id,
                }),
            );
            escrow.metadata = Some(serde_json::Value::Object(metadata));
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "a2a_escrow");
                receipt.aggregate_id = Some(escrow.id.clone());
                receipt.result = Some(escrow);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let metadata = serde_json::to_string(&escrow.metadata)
                .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
            if tx.execute(
                "UPDATE a2a_escrows
                 SET status = 'disputed', disputed_at = ?, metadata = ?, updated_at = ?
                 WHERE id = ? AND status IN ('funded', 'active')",
                params![started_at.to_rfc3339(), metadata, started_at.to_rfc3339(), &escrow.id],
            )? == 0
            {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                    CommerceError::Conflict("A2A escrow was modified concurrently".into()),
                )));
            }
            let mut event = a2a_transition_event(
                command,
                &escrow,
                "a2a.escrow_disputed.v1",
                "disputed",
                Some(&command.payload.reason),
            );
            event.payload["category"] = serde_json::json!(command.payload.category);
            attach_command_context(&mut event, command);
            append_kernel_event_tx(tx, &event)?;
            let mut receipt =
                succeeded_a2a_receipt(command, policy.clone(), escrow, event.id, started_at);
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically file a tenant-scoped dispute and freeze its escrow.
    pub fn execute_file_a2a_dispute(
        &self,
        command: &CommandEnvelope<FileA2ADispute>,
    ) -> Result<ExecutionReceipt<A2ADispute>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(FILE_A2A_DISPUTE_COMMAND, ESCROW_UNVERSIONED),
            "a2a_dispute",
        )?
        .require_tenant_scope()
        .then_guard(|run| {
            file_dispute_guard(
                input,
                run.started_at,
                principal_controls_address(command, &input.claimant_address),
            )
        });
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "a2a_dispute")?
            {
                return Ok(receipt);
            }
            let tenant_id = run.tenant_scope().0;
            let store_id = run.tenant_scope().1;
            let escrow = match load_a2a_escrow_sqlite(tx, &input.escrow_id, tenant_id, store_id) {
                Ok(value) => value,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.a2a.escrow_not_found",
                        "A2A escrow does not exist in the command scope",
                        RetryDisposition::Never,
                        "a2a_dispute",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(error) => return Err(error),
            };
            if !matches!(escrow.status, A2AEscrowStatus::Funded | A2AEscrowStatus::Active) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.escrow_not_disputable",
                    &format!("cannot file dispute for escrow in {} status", escrow.status),
                    RetryDisposition::Never,
                    "a2a_dispute",
                );
                receipt.aggregate_id = Some(escrow.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let respondent_address = if input.claimant_address == escrow.buyer_address {
                escrow.seller_address.clone()
            } else if input.claimant_address == escrow.seller_address {
                escrow.buyer_address.clone()
            } else {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.dispute.claimant_not_participant",
                    "claimant must be the escrow buyer or seller",
                    RetryDisposition::Never,
                    "a2a_dispute",
                );
                receipt.aggregate_id = Some(escrow.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            };
            let dispute = A2ADispute {
                id: format!("dsp_{}", &request_hash[..32]),
                tenant_id: tenant_id.into(),
                store_id: store_id.into(),
                status: A2ADisputeStatus::Filed,
                escrow_id: escrow.id.clone(),
                quote_id: escrow.quote_id.clone(),
                claimant_address: input.claimant_address.clone(),
                respondent_address,
                reason: input.reason.trim().into(),
                category: input.category.trim().into(),
                amount: escrow.amount_decimal,
                asset: escrow.asset.clone(),
                resolution_type: None,
                buyer_amount: None,
                seller_amount: None,
                resolution_note: None,
                resolved_by: None,
                evidence_deadline: input.evidence_deadline,
                review_deadline: input.review_deadline,
                metadata: input.metadata.clone(),
                created_at: started_at,
                updated_at: started_at,
                resolved_at: None,
            };
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "a2a_dispute");
                receipt.aggregate_id = Some(dispute.id.clone());
                receipt.result = Some(dispute);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let metadata = dispute
                .metadata
                .as_ref()
                .map(serde_json::to_string)
                .transpose()
                .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
            tx.execute(
                "INSERT INTO a2a_disputes (
                    id, tenant_id, store_id, status, escrow_id, quote_id,
                    claimant_address, respondent_address, reason, category,
                    amount_decimal, asset, evidence_deadline, review_deadline,
                    metadata, created_at, updated_at
                 ) VALUES (?, ?, ?, 'filed', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    &dispute.id,
                    &dispute.tenant_id,
                    &dispute.store_id,
                    &dispute.escrow_id,
                    &dispute.quote_id,
                    &dispute.claimant_address,
                    &dispute.respondent_address,
                    &dispute.reason,
                    &dispute.category,
                    dispute.amount.to_string(),
                    &dispute.asset,
                    dispute.evidence_deadline.to_rfc3339(),
                    dispute.review_deadline.to_rfc3339(),
                    metadata,
                    dispute.created_at.to_rfc3339(),
                    dispute.updated_at.to_rfc3339(),
                ],
            )?;
            if tx.execute(
                "UPDATE a2a_escrows
                 SET status = 'disputed', disputed_at = ?, dispute_id = ?, updated_at = ?
                 WHERE id = ? AND tenant_id = ? AND store_id = ?
                   AND status IN ('funded', 'active')",
                params![
                    started_at.to_rfc3339(),
                    &dispute.id,
                    started_at.to_rfc3339(),
                    &escrow.id,
                    tenant_id,
                    store_id,
                ],
            )? == 0
            {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                    CommerceError::Conflict("A2A escrow was modified concurrently".into()),
                )));
            }
            let mut event = KernelOutboxEvent::domain(
                "a2a.dispute_filed.v1",
                "a2a_dispute",
                dispute.id.clone(),
                serde_json::json!({
                    "dispute_id": &dispute.id,
                    "escrow_id": &dispute.escrow_id,
                    "claimant_address": &dispute.claimant_address,
                    "respondent_address": &dispute.respondent_address,
                    "category": &dispute.category,
                    "amount_decimal": dispute.amount.to_string(),
                    "asset": &dispute.asset,
                    "status": "filed"
                }),
                Some(command.idempotency_key.clone()),
            );
            attach_command_context(&mut event, command);
            append_kernel_event_tx(tx, &event)?;
            let mut receipt = succeeded_kernel_receipt(
                command,
                policy.clone(),
                dispute,
                "a2a_dispute",
                event.aggregate_id.clone(),
                vec![event.id],
                started_at,
            );
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically append immutable, content-addressed dispute evidence.
    pub fn execute_submit_a2a_dispute_evidence(
        &self,
        command: &CommandEnvelope<SubmitA2ADisputeEvidence>,
    ) -> Result<ExecutionReceipt<A2ADisputeEvidence>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(SUBMIT_A2A_EVIDENCE_COMMAND, ESCROW_UNVERSIONED),
            "a2a_dispute_evidence",
        )?
        .require_tenant_scope()
        .then_guard(|_| {
            submit_evidence_guard(input, principal_controls_address(command, &input.submitted_by))
        });
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "a2a_dispute_evidence")?
            {
                return Ok(receipt);
            }
            let tenant_id = run.tenant_scope().0;
            let store_id = run.tenant_scope().1;
            let dispute = match load_a2a_dispute_sqlite(tx, &input.dispute_id, tenant_id, store_id)
            {
                Ok(value) => value,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.a2a.dispute_not_found",
                        "A2A dispute does not exist in the command scope",
                        RetryDisposition::Never,
                        "a2a_dispute_evidence",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(error) => return Err(error),
            };
            if !matches!(
                dispute.status,
                A2ADisputeStatus::Filed
                    | A2ADisputeStatus::EvidencePeriod
                    | A2ADisputeStatus::UnderReview
            ) || started_at > dispute.evidence_deadline
            {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.dispute.evidence_closed",
                    "evidence is closed for this dispute",
                    RetryDisposition::Never,
                    "a2a_dispute_evidence",
                );
                receipt.aggregate_id = Some(dispute.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if input.submitted_by != dispute.claimant_address
                && input.submitted_by != dispute.respondent_address
            {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.dispute.submitter_not_participant",
                    "evidence submitter must be a dispute participant",
                    RetryDisposition::Never,
                    "a2a_dispute_evidence",
                );
                receipt.aggregate_id = Some(dispute.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let evidence = A2ADisputeEvidence {
                id: format!("evd_{}", &request_hash[..32]),
                tenant_id: tenant_id.into(),
                store_id: store_id.into(),
                dispute_id: dispute.id.clone(),
                submitted_by: input.submitted_by.clone(),
                evidence_type: input.evidence_type.trim().into(),
                title: input.title.trim().into(),
                description: input.description.clone(),
                content: input.content.clone(),
                content_hash: format!("sha256:{:x}", Sha256::digest(input.content.as_bytes())),
                created_at: started_at,
            };
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "a2a_dispute_evidence");
                receipt.aggregate_id = Some(evidence.id.clone());
                receipt.result = Some(evidence);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            tx.execute(
                "INSERT INTO a2a_dispute_evidence (
                    id, tenant_id, store_id, dispute_id, submitted_by, evidence_type,
                    title, description, content, content_hash, created_at
                 ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    &evidence.id,
                    &evidence.tenant_id,
                    &evidence.store_id,
                    &evidence.dispute_id,
                    &evidence.submitted_by,
                    &evidence.evidence_type,
                    &evidence.title,
                    &evidence.description,
                    &evidence.content,
                    &evidence.content_hash,
                    evidence.created_at.to_rfc3339(),
                ],
            )?;
            tx.execute(
                "UPDATE a2a_disputes SET status = CASE WHEN status = 'filed' THEN 'evidence_period' ELSE status END,
                        updated_at = ?
                 WHERE id = ? AND tenant_id = ? AND store_id = ?",
                params![
                    started_at.to_rfc3339(),
                    &dispute.id,
                    tenant_id,
                    store_id,
                ],
            )?;
            let mut event = KernelOutboxEvent::domain(
                "a2a.dispute_evidence_submitted.v1",
                "a2a_dispute",
                dispute.id.clone(),
                serde_json::json!({
                    "dispute_id": &dispute.id,
                    "evidence_id": &evidence.id,
                    "submitted_by": &evidence.submitted_by,
                    "evidence_type": &evidence.evidence_type,
                    "title": &evidence.title,
                    "content_hash": &evidence.content_hash
                }),
                Some(command.idempotency_key.clone()),
            );
            attach_command_context(&mut event, command);
            append_kernel_event_tx(tx, &event)?;
            let mut receipt = succeeded_kernel_receipt(
                command,
                policy.clone(),
                evidence,
                "a2a_dispute_evidence",
                event.aggregate_id.clone(),
                vec![event.id],
                started_at,
            );
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically resolve a dispute and move its escrow in the same transaction.
    pub fn execute_resolve_a2a_dispute(
        &self,
        command: &CommandEnvelope<ResolveA2ADispute>,
    ) -> Result<ExecutionReceipt<A2ADisputeResolution>> {
        let input = &command.payload;
        let run = CommandRun::prepare(
            command,
            input,
            &self.policy,
            EnvelopeGuard::unversioned(RESOLVE_A2A_DISPUTE_COMMAND, ESCROW_UNVERSIONED),
            "a2a_dispute",
        )?
        .require_tenant_scope()
        .then_guard(|_| resolve_dispute_guard(input));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "a2a_dispute")?
            {
                return Ok(receipt);
            }
            let tenant_id = run.tenant_scope().0;
            let store_id = run.tenant_scope().1;
            let mut dispute =
                match load_a2a_dispute_sqlite(tx, &input.dispute_id, tenant_id, store_id) {
                    Ok(value) => value,
                    Err(rusqlite::Error::QueryReturnedNoRows) => {
                        let mut receipt = rejected_receipt(
                            command,
                            Some(policy.clone()),
                            "commerce.a2a.dispute_not_found",
                            "A2A dispute does not exist in the command scope",
                            RetryDisposition::Never,
                            "a2a_dispute",
                        );
                        append_receipt(tx, &request_hash, &mut receipt)?;
                        return Ok(receipt);
                    }
                    Err(error) => return Err(error),
                };
            if !matches!(
                dispute.status,
                A2ADisputeStatus::Filed
                    | A2ADisputeStatus::EvidencePeriod
                    | A2ADisputeStatus::UnderReview
                    | A2ADisputeStatus::Escalated
            ) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.dispute_not_resolvable",
                    &format!("cannot resolve dispute in {} status", dispute.status),
                    RetryDisposition::Never,
                    "a2a_dispute",
                );
                receipt.aggregate_id = Some(dispute.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let mut escrow =
                match load_a2a_escrow_sqlite(tx, &dispute.escrow_id, tenant_id, store_id) {
                    Ok(value) => value,
                    Err(rusqlite::Error::QueryReturnedNoRows) => {
                        return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                            CommerceError::DatabaseError(
                                "scoped dispute references a missing escrow".into(),
                            ),
                        )));
                    }
                    Err(error) => return Err(error),
                };
            if escrow.status != A2AEscrowStatus::Disputed
                || escrow.dispute_id.as_deref() != Some(dispute.id.as_str())
            {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.dispute.escrow_state_mismatch",
                    "escrow is not frozen by this dispute",
                    RetryDisposition::Never,
                    "a2a_dispute",
                );
                receipt.aggregate_id = Some(dispute.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let zero = rust_decimal::Decimal::ZERO;
            let (buyer_amount, seller_amount, dispute_status, escrow_status, final_resolution) =
                match input.resolution_type {
                    A2ADisputeResolutionType::FullRefund => (
                        dispute.amount,
                        zero,
                        A2ADisputeStatus::Resolved,
                        A2AEscrowStatus::Refunded,
                        true,
                    ),
                    A2ADisputeResolutionType::ReleaseToSeller => (
                        zero,
                        dispute.amount,
                        A2ADisputeStatus::Resolved,
                        A2AEscrowStatus::Released,
                        true,
                    ),
                    A2ADisputeResolutionType::Split => {
                        let (Some(buyer), Some(seller)) = (input.buyer_amount, input.seller_amount)
                        else {
                            return Err(to_sql_err(CommerceError::ValidationError(
                                "split resolution requires buyer_amount and seller_amount".into(),
                            )));
                        };
                        if buyer < zero || seller < zero || buyer + seller != dispute.amount {
                            let mut receipt = rejected_receipt(
                                command,
                                Some(policy.clone()),
                                "commerce.a2a.dispute.allocations_do_not_balance",
                                "buyer and seller allocations must be non-negative and sum exactly to escrow amount",
                                RetryDisposition::Never,
                                "a2a_dispute",
                            );
                            receipt.aggregate_id = Some(dispute.id);
                            append_receipt(tx, &request_hash, &mut receipt)?;
                            return Ok(receipt);
                        }
                        (buyer, seller, A2ADisputeStatus::Resolved, A2AEscrowStatus::Resolved, true)
                    }
                    A2ADisputeResolutionType::Escalated => {
                        (zero, zero, A2ADisputeStatus::Escalated, A2AEscrowStatus::Disputed, false)
                    }
                    _ => {
                        let mut receipt = rejected_receipt(
                            command,
                            Some(policy.clone()),
                            "commerce.a2a.dispute.unsupported_resolution",
                            "resolution type is not supported by this kernel version",
                            RetryDisposition::Never,
                            "a2a_dispute",
                        );
                        receipt.aggregate_id = Some(dispute.id);
                        append_receipt(tx, &request_hash, &mut receipt)?;
                        return Ok(receipt);
                    }
                };
            dispute.status = dispute_status;
            dispute.resolution_type = Some(input.resolution_type);
            dispute.buyer_amount = final_resolution.then_some(buyer_amount);
            dispute.seller_amount = final_resolution.then_some(seller_amount);
            dispute.resolution_note = input.note.clone();
            dispute.resolved_by = Some(command.principal.id.clone());
            dispute.updated_at = started_at;
            dispute.resolved_at = final_resolution.then_some(started_at);
            escrow.status = escrow_status;
            escrow.updated_at = started_at;
            if matches!(escrow_status, A2AEscrowStatus::Released | A2AEscrowStatus::Resolved) {
                escrow.released_at = Some(started_at);
            }
            let result = A2ADisputeResolution { dispute: dispute.clone(), escrow: escrow.clone() };
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "a2a_dispute");
                receipt.aggregate_id = Some(dispute.id);
                receipt.result = Some(result);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            tx.execute(
                "UPDATE a2a_disputes SET status = ?, resolution_type = ?,
                        buyer_amount_decimal = ?, seller_amount_decimal = ?, resolution_note = ?,
                        resolved_by = ?, resolved_at = ?, updated_at = ?
                 WHERE id = ? AND tenant_id = ? AND store_id = ?
                   AND status IN ('filed', 'evidence_period', 'under_review', 'escalated')",
                params![
                    dispute.status.to_string(),
                    dispute.resolution_type.map(|value| value.to_string()),
                    dispute.buyer_amount.map(|value| value.to_string()),
                    dispute.seller_amount.map(|value| value.to_string()),
                    &dispute.resolution_note,
                    &dispute.resolved_by,
                    dispute.resolved_at.map(|value| value.to_rfc3339()),
                    started_at.to_rfc3339(),
                    &dispute.id,
                    tenant_id,
                    store_id,
                ],
            )?;
            tx.execute(
                "UPDATE a2a_escrows SET status = ?, released_at = ?, updated_at = ?
                 WHERE id = ? AND tenant_id = ? AND store_id = ?
                   AND status = 'disputed' AND dispute_id = ?",
                params![
                    escrow.status.to_string(),
                    escrow.released_at.map(|value| value.to_rfc3339()),
                    started_at.to_rfc3339(),
                    &escrow.id,
                    tenant_id,
                    store_id,
                    &dispute.id,
                ],
            )?;
            let mut dispute_event = KernelOutboxEvent::domain(
                if final_resolution {
                    "a2a.dispute_resolved.v1"
                } else {
                    "a2a.dispute_escalated.v1"
                },
                "a2a_dispute",
                dispute.id.clone(),
                serde_json::json!({
                    "dispute_id": &dispute.id,
                    "escrow_id": &escrow.id,
                    "resolution_type": input.resolution_type.to_string(),
                    "buyer_amount_decimal": dispute.buyer_amount.map(|value| value.to_string()),
                    "seller_amount_decimal": dispute.seller_amount.map(|value| value.to_string()),
                    "resolved_by": &dispute.resolved_by,
                    "status": dispute.status.to_string()
                }),
                Some(command.idempotency_key.clone()),
            );
            attach_command_context(&mut dispute_event, command);
            append_kernel_event_tx(tx, &dispute_event)?;
            let mut event_ids = vec![dispute_event.id];
            if final_resolution {
                let mut escrow_event = KernelOutboxEvent::domain(
                    "a2a.escrow_dispute_resolved.v1",
                    "a2a_escrow",
                    escrow.id.clone(),
                    serde_json::json!({
                        "escrow_id": &escrow.id,
                        "dispute_id": &dispute.id,
                        "status": escrow.status.to_string(),
                        "amount_decimal": escrow.amount_decimal.to_string(),
                        "buyer_amount_decimal": buyer_amount.to_string(),
                        "seller_amount_decimal": seller_amount.to_string(),
                        "asset": &escrow.asset
                    }),
                    Some(command.idempotency_key.clone()),
                );
                attach_command_context(&mut escrow_event, command);
                append_kernel_event_tx(tx, &escrow_event)?;
                event_ids.push(escrow_event.id);
            }
            let mut receipt = succeeded_kernel_receipt(
                command,
                policy.clone(),
                result,
                "a2a_dispute",
                dispute.id,
                event_ids,
                started_at,
            );
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically return escrowed value to its buyer.
    pub fn execute_refund_a2a_escrow(
        &self,
        command: &CommandEnvelope<RefundA2AEscrow>,
    ) -> Result<ExecutionReceipt<A2AEscrow>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::unversioned(REFUND_A2A_ESCROW_COMMAND, ESCROW_UNVERSIONED),
            "a2a_escrow",
        )?
        .require_tenant_scope()
        .then_guard(|_| escrow_settlement_guard(&command.payload.escrow_id));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;
        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "a2a_escrow")?
            {
                return Ok(receipt);
            }
            let mut escrow = match load_a2a_escrow_sqlite(
                tx,
                &command.payload.escrow_id,
                run.tenant_scope().0,
                run.tenant_scope().1,
            ) {
                Ok(escrow) => escrow,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.a2a.escrow_not_found",
                        "A2A escrow does not exist",
                        RetryDisposition::Never,
                        "a2a_escrow",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(error) => return Err(error),
            };
            if !matches!(
                escrow.status,
                A2AEscrowStatus::Created
                    | A2AEscrowStatus::Funded
                    | A2AEscrowStatus::Active
                    | A2AEscrowStatus::Disputed
            ) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.escrow_not_refundable",
                    &format!("cannot refund escrow in {} status", escrow.status),
                    RetryDisposition::Never,
                    "a2a_escrow",
                );
                receipt.aggregate_id = Some(escrow.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            escrow.status = A2AEscrowStatus::Refunded;
            escrow.updated_at = started_at;
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "a2a_escrow");
                receipt.aggregate_id = Some(escrow.id.clone());
                receipt.result = Some(escrow);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if tx.execute(
                "UPDATE a2a_escrows SET status = 'refunded', updated_at = ?
                 WHERE id = ? AND status IN ('created', 'funded', 'active', 'disputed')",
                params![started_at.to_rfc3339(), &escrow.id],
            )? == 0
            {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                    CommerceError::Conflict("A2A escrow was modified concurrently".into()),
                )));
            }
            let mut event = a2a_transition_event(
                command,
                &escrow,
                "a2a.escrow_refunded.v1",
                "refunded",
                command.payload.reason.as_deref(),
            );
            attach_command_context(&mut event, command);
            append_kernel_event_tx(tx, &event)?;
            let mut receipt =
                succeeded_a2a_receipt(command, policy.clone(), escrow, event.id, started_at);
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }

    /// Preview or atomically release an A2A escrow whose conditions are met.
    pub fn execute_release_a2a_escrow(
        &self,
        command: &CommandEnvelope<ReleaseA2AEscrow>,
    ) -> Result<ExecutionReceipt<A2AEscrow>> {
        let run = CommandRun::prepare(
            command,
            &command.payload,
            &self.policy,
            EnvelopeGuard::unversioned(RELEASE_A2A_ESCROW_COMMAND, ESCROW_UNVERSIONED),
            "a2a_escrow",
        )?
        .require_tenant_scope()
        .then_guard(|_| escrow_settlement_guard(&command.payload.escrow_id));
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;

        with_immediate_transaction(&self.pool, |tx| {
            if let Some(receipt) =
                settled_receipt_tx(tx, command, &run, &request_hash, "a2a_escrow")?
            {
                return Ok(receipt);
            }
            let escrow = match load_a2a_escrow_sqlite(
                tx,
                &command.payload.escrow_id,
                run.tenant_scope().0,
                run.tenant_scope().1,
            ) {
                Ok(escrow) => escrow,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    let mut receipt = rejected_receipt(
                        command,
                        Some(policy.clone()),
                        "commerce.a2a.escrow_not_found",
                        "A2A escrow does not exist",
                        RetryDisposition::Never,
                        "a2a_escrow",
                    );
                    append_receipt(tx, &request_hash, &mut receipt)?;
                    return Ok(receipt);
                }
                Err(error) => return Err(error),
            };
            if !matches!(escrow.status, A2AEscrowStatus::Funded | A2AEscrowStatus::Active) {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.escrow_not_releasable",
                    &format!("cannot release escrow in {} status", escrow.status),
                    RetryDisposition::Never,
                    "a2a_escrow",
                );
                receipt.aggregate_id = Some(escrow.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if escrow.expires_at <= started_at {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.escrow_expired",
                    "escrow has reached its expiry and must be refunded",
                    RetryDisposition::Never,
                    "a2a_escrow",
                );
                receipt.aggregate_id = Some(escrow.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if !a2a_release_conditions_met_sqlite(tx, &escrow, started_at)? {
                let mut receipt = rejected_receipt(
                    command,
                    Some(policy.clone()),
                    "commerce.a2a.escrow_conditions_unmet",
                    "not all escrow release conditions are met",
                    RetryDisposition::Never,
                    "a2a_escrow",
                );
                receipt.aggregate_id = Some(escrow.id);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            let mut released = escrow;
            released.status = A2AEscrowStatus::Released;
            released.released_at = Some(started_at);
            released.updated_at = started_at;
            if command.mode == ExecutionMode::Preview {
                let mut receipt = preview_receipt(command, policy.clone(), "a2a_escrow");
                receipt.aggregate_id = Some(released.id.clone());
                receipt.result = Some(released);
                append_receipt(tx, &request_hash, &mut receipt)?;
                return Ok(receipt);
            }
            if tx.execute(
                "UPDATE a2a_escrows SET status = 'released', released_at = ?, updated_at = ?
                 WHERE id = ? AND status IN ('funded', 'active')",
                params![started_at.to_rfc3339(), started_at.to_rfc3339(), &released.id],
            )? == 0
            {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                    CommerceError::Conflict("A2A escrow was modified concurrently".into()),
                )));
            }
            let mut event = KernelOutboxEvent::domain(
                "a2a.escrow_released.v1",
                "a2a_escrow",
                released.id.clone(),
                serde_json::json!({
                    "escrow_id": released.id,
                    "quote_id": released.quote_id,
                    "payment_id": released.payment_id,
                    "buyer_address": released.buyer_address,
                    "seller_address": released.seller_address,
                    "amount": released.amount.to_string(),
                    "amount_decimal": released.amount_decimal.to_string(),
                    "asset": released.asset,
                    "network": released.network,
                    "status": "released",
                }),
                Some(command.idempotency_key.clone()),
            );
            attach_command_context(&mut event, command);
            append_kernel_event_tx(tx, &event)?;
            let aggregate_id = released.id.clone();
            let mut receipt = ExecutionReceipt {
                contract_version: stateset_core::KERNEL_CONTRACT_VERSION.into(),
                receipt_id: Uuid::new_v4(),
                command_id: command.command_id,
                idempotency_key: command.idempotency_key.clone(),
                command_type: command.command_type.clone(),
                status: ExecutionStatus::Succeeded,
                result: Some(released),
                error_code: None,
                error_message: None,
                retry: RetryDisposition::SameKey,
                aggregate_type: Some("a2a_escrow".into()),
                aggregate_id: Some(aggregate_id),
                version_before: None,
                version_after: None,
                event_ids: vec![event.id],
                policy: Some(policy.clone()),
                economic_context: Some(stateset_core::EconomicReceiptContext::from_command(
                    command,
                )),
                audit_hash: None,
                started_at,
                completed_at: Utc::now(),
            };
            append_receipt(tx, &request_hash, &mut receipt)?;
            Ok(receipt)
        })
    }
}

fn a2a_transition_event<T>(
    command: &CommandEnvelope<T>,
    escrow: &A2AEscrow,
    event_type: &str,
    status: &str,
    reason: Option<&str>,
) -> KernelOutboxEvent {
    KernelOutboxEvent::domain(
        event_type,
        "a2a_escrow",
        escrow.id.clone(),
        serde_json::json!({
            "escrow_id": &escrow.id,
            "quote_id": &escrow.quote_id,
            "payment_id": &escrow.payment_id,
            "buyer_address": &escrow.buyer_address,
            "seller_address": &escrow.seller_address,
            "amount_decimal": escrow.amount_decimal.to_string(),
            "asset": &escrow.asset,
            "network": &escrow.network,
            "status": status,
            "reason": reason,
        }),
        Some(command.idempotency_key.clone()),
    )
}

fn succeeded_a2a_receipt<C>(
    command: &CommandEnvelope<C>,
    policy: stateset_core::PolicyDecisionEvidence,
    escrow: A2AEscrow,
    event_id: Uuid,
    started_at: chrono::DateTime<Utc>,
) -> ExecutionReceipt<A2AEscrow> {
    let aggregate_id = escrow.id.clone();
    succeeded_receipt(
        command,
        policy,
        escrow,
        "a2a_escrow",
        Some(aggregate_id),
        None,
        None,
        vec![event_id],
        started_at,
    )
}

fn principal_controls_address<C>(command: &CommandEnvelope<C>, address: &str) -> bool {
    command.principal.id == address || command.principal.delegated_by.as_deref() == Some(address)
}

fn load_a2a_escrow_sqlite(
    tx: &rusqlite::Transaction<'_>,
    escrow_id: &str,
    tenant_id: &str,
    store_id: &str,
) -> rusqlite::Result<A2AEscrow> {
    tx.query_row(
        "SELECT id, status, quote_id, payment_id, buyer_address, seller_address, amount,
                CAST(amount_decimal AS TEXT), asset, network, release_conditions, funded_at,
                released_at, disputed_at, dispute_id, expires_at, auto_release_after,
                metadata, created_at, updated_at, tenant_id, store_id
                FROM a2a_escrows WHERE id = ? AND tenant_id = ? AND store_id = ?",
        params![escrow_id, tenant_id, store_id],
        |row| {
            let status_raw: String = row.get(1)?;
            let status = status_raw.parse::<A2AEscrowStatus>().map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    1,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })?;
            let conditions_raw: String = row.get(10)?;
            let release_conditions = serde_json::from_str(&conditions_raw).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    10,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })?;
            let metadata_raw: Option<String> = row.get(17)?;
            let metadata = metadata_raw.map(|raw| serde_json::from_str(&raw)).transpose().map_err(
                |error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        17,
                        rusqlite::types::Type::Text,
                        Box::new(error),
                    )
                },
            )?;
            Ok(A2AEscrow {
                id: row.get(0)?,
                tenant_id: row.get(20)?,
                store_id: row.get(21)?,
                status,
                quote_id: row.get(2)?,
                payment_id: row.get(3)?,
                buyer_address: row.get(4)?,
                seller_address: row.get(5)?,
                amount: row.get(6)?,
                amount_decimal: parse_decimal_row(
                    &row.get::<_, String>(7)?,
                    "a2a_escrow",
                    "amount_decimal",
                )?,
                asset: row.get(8)?,
                network: row.get(9)?,
                release_conditions,
                funded_at: parse_datetime_opt_row(row.get(11)?, "a2a_escrow", "funded_at")?,
                released_at: parse_datetime_opt_row(row.get(12)?, "a2a_escrow", "released_at")?,
                disputed_at: parse_datetime_opt_row(row.get(13)?, "a2a_escrow", "disputed_at")?,
                dispute_id: row.get(14)?,
                expires_at: parse_datetime_row(
                    &row.get::<_, String>(15)?,
                    "a2a_escrow",
                    "expires_at",
                )?,
                auto_release_after: parse_datetime_opt_row(
                    row.get(16)?,
                    "a2a_escrow",
                    "auto_release_after",
                )?,
                metadata,
                created_at: parse_datetime_row(
                    &row.get::<_, String>(18)?,
                    "a2a_escrow",
                    "created_at",
                )?,
                updated_at: parse_datetime_row(
                    &row.get::<_, String>(19)?,
                    "a2a_escrow",
                    "updated_at",
                )?,
            })
        },
    )
}

fn load_a2a_dispute_sqlite(
    tx: &rusqlite::Transaction<'_>,
    dispute_id: &str,
    tenant_id: &str,
    store_id: &str,
) -> rusqlite::Result<A2ADispute> {
    tx.query_row(
        "SELECT id, tenant_id, store_id, status, escrow_id, quote_id,
                claimant_address, respondent_address, reason, category,
                CAST(amount_decimal AS TEXT), asset, resolution_type,
                CAST(buyer_amount_decimal AS TEXT), CAST(seller_amount_decimal AS TEXT),
                resolution_note, resolved_by, evidence_deadline, review_deadline,
                metadata, created_at, updated_at, resolved_at
         FROM a2a_disputes
         WHERE id = ? AND tenant_id = ? AND store_id = ?",
        params![dispute_id, tenant_id, store_id],
        |row| {
            let status_raw: String = row.get(3)?;
            let status = status_raw.parse::<A2ADisputeStatus>().map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    3,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })?;
            let resolution_type_raw: Option<String> = row.get(12)?;
            let resolution_type = resolution_type_raw
                .map(|value| value.parse::<A2ADisputeResolutionType>())
                .transpose()
                .map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        12,
                        rusqlite::types::Type::Text,
                        Box::new(error),
                    )
                })?;
            let buyer_raw: Option<String> = row.get(13)?;
            let buyer_amount = buyer_raw
                .map(|value| parse_decimal_row(&value, "a2a_dispute", "buyer_amount_decimal"))
                .transpose()?;
            let seller_raw: Option<String> = row.get(14)?;
            let seller_amount = seller_raw
                .map(|value| parse_decimal_row(&value, "a2a_dispute", "seller_amount_decimal"))
                .transpose()?;
            let metadata_raw: Option<String> = row.get(19)?;
            let metadata = metadata_raw
                .map(|value| serde_json::from_str(&value))
                .transpose()
                .map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        19,
                        rusqlite::types::Type::Text,
                        Box::new(error),
                    )
                })?;
            Ok(A2ADispute {
                id: row.get(0)?,
                tenant_id: row.get(1)?,
                store_id: row.get(2)?,
                status,
                escrow_id: row.get(4)?,
                quote_id: row.get(5)?,
                claimant_address: row.get(6)?,
                respondent_address: row.get(7)?,
                reason: row.get(8)?,
                category: row.get(9)?,
                amount: parse_decimal_row(
                    &row.get::<_, String>(10)?,
                    "a2a_dispute",
                    "amount_decimal",
                )?,
                asset: row.get(11)?,
                resolution_type,
                buyer_amount,
                seller_amount,
                resolution_note: row.get(15)?,
                resolved_by: row.get(16)?,
                evidence_deadline: parse_datetime_row(
                    &row.get::<_, String>(17)?,
                    "a2a_dispute",
                    "evidence_deadline",
                )?,
                review_deadline: parse_datetime_row(
                    &row.get::<_, String>(18)?,
                    "a2a_dispute",
                    "review_deadline",
                )?,
                metadata,
                created_at: parse_datetime_row(
                    &row.get::<_, String>(20)?,
                    "a2a_dispute",
                    "created_at",
                )?,
                updated_at: parse_datetime_row(
                    &row.get::<_, String>(21)?,
                    "a2a_dispute",
                    "updated_at",
                )?,
                resolved_at: parse_datetime_opt_row(row.get(22)?, "a2a_dispute", "resolved_at")?,
            })
        },
    )
}

fn a2a_release_conditions_met_sqlite(
    tx: &rusqlite::Transaction<'_>,
    escrow: &A2AEscrow,
    now: chrono::DateTime<Utc>,
) -> rusqlite::Result<bool> {
    for condition in &escrow.release_conditions {
        let condition_type = condition.get("type").and_then(serde_json::Value::as_str);
        let met = match condition_type {
            Some("seller_fulfilled") => {
                let quote_id = condition
                    .get("quoteId")
                    .or_else(|| condition.get("quote_id"))
                    .and_then(serde_json::Value::as_str)
                    .or(escrow.quote_id.as_deref());
                if let Some(quote_id) = quote_id {
                    let core_quote_met = tx
                        .query_row(
                            "SELECT status = 'fulfilled' FROM a2a_quotes WHERE id = ?",
                            [quote_id],
                            |row| row.get::<_, bool>(0),
                        )
                        .unwrap_or(false);
                    if core_quote_met {
                        true
                    } else {
                        // The JavaScript A2A runtime keeps its richer negotiation
                        // projection under a distinct name so it can coexist with
                        // the native quote schema in one commerce database.
                        tx.query_row(
                            "SELECT status = 'fulfilled' FROM a2a_market_quotes WHERE id = ?",
                            [quote_id],
                            |row| row.get::<_, bool>(0),
                        )
                        .unwrap_or(false)
                    }
                } else {
                    false
                }
            }
            Some("time_lock") => condition
                .get("releaseAfter")
                .or_else(|| condition.get("release_after"))
                .and_then(serde_json::Value::as_str)
                .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
                .is_some_and(|release_after| now >= release_after.with_timezone(&Utc)),
            Some("buyer_confirmed") | Some("milestone") | Some(_) | None => {
                condition.get("completed").and_then(serde_json::Value::as_bool) == Some(true)
            }
        };
        if !met {
            return Ok(false);
        }
    }
    Ok(true)
}
