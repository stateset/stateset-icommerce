//! Governed A2A escrow and dispute lifecycle execution.
use super::*;

impl PgKernelExecutor {
    /// Preview or atomically create an A2A escrow in `created` status.
    pub async fn execute_create_a2a_escrow_async(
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
        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "a2a_escrow").await?
        {
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        if run.is_preview() {
            let mut receipt = run.previewed();
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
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
                CommerceError::ValidationError(
                    "escrow amount cannot be represented in legacy minor units".into(),
                )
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
        sqlx::query(
            "INSERT INTO a2a_escrows (
                id, status, quote_id, payment_id, buyer_address, seller_address,
                amount, amount_decimal, asset, network, release_conditions,
                funded_at, released_at, disputed_at, dispute_id, expires_at,
                auto_release_after, metadata, created_at, updated_at, tenant_id, store_id
             ) VALUES ($1, 'created', $2, $3, $4, $5, $6, $7, $8, $9, $10,
                       NULL, NULL, NULL, NULL, $11, $12, $13, $14, $14, $15, $16)",
        )
        .bind(&created.id)
        .bind(&created.quote_id)
        .bind(&created.payment_id)
        .bind(&created.buyer_address)
        .bind(&created.seller_address)
        .bind(created.amount)
        .bind(created.amount_decimal)
        .bind(&created.asset)
        .bind(&created.network)
        .bind(serde_json::Value::Array(created.release_conditions.clone()))
        .bind(created.expires_at)
        .bind(created.auto_release_after)
        .bind(&created.metadata)
        .bind(created.created_at)
        .bind(&created.tenant_id)
        .bind(&created.store_id)
        .execute(tx.as_mut())
        .await
        .map_err(pg_err)?;
        let mut event =
            a2a_transition_event_pg(command, &created, "a2a.escrow_created.v1", "created", None);
        attach_command_context(&mut event, command);
        append_kernel_event_tx(tx.as_mut(), &event).await?;
        let mut receipt = run.succeeded(created, Some(id), None, None, vec![event.id]);
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(pg_err)?;
        Ok(receipt)
    }

    /// Preview or atomically move a created A2A escrow into active custody.
    pub async fn execute_fund_a2a_escrow_async(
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
        let mut tx = self.pool.begin().await.map_err(pg_err)?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "a2a_escrow").await?
        {
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let loaded = load_a2a_escrow_pg(
            tx.as_mut(),
            &command.payload.escrow_id,
            run.tenant_scope().0,
            run.tenant_scope().1,
        )
        .await?
        .map(a2a_escrow_from_pg)
        .transpose()?;
        let escrow = match plan_fund_escrow(loaded, started_at) {
            PlanOutcome::Reject { rejection, aggregate_id, .. } => {
                let mut receipt = run.rejected_by(&rejection);
                receipt.aggregate_id = aggregate_id;
                append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
                tx.commit().await.map_err(pg_err)?;
                return Ok(receipt);
            }
            PlanOutcome::Proceed(escrow) => escrow,
        };
        if let Some(rejection) =
            economic_asset_guard(command.commitment.as_ref(), escrow.amount_decimal, &escrow.asset)
        {
            let mut receipt = run.rejected_by(&rejection);
            receipt.aggregate_id = Some(escrow.id);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        if run.is_preview() {
            let mut receipt = run.previewed();
            receipt.aggregate_id = Some(escrow.id.clone());
            receipt.result = Some(escrow);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(pg_err)?;
            return Ok(receipt);
        }
        let updated = sqlx::query(
            "UPDATE a2a_escrows SET status = 'active', funded_at = $1, updated_at = $1
             WHERE id = $2 AND status = 'created'",
        )
        .bind(started_at)
        .bind(&escrow.id)
        .execute(tx.as_mut())
        .await
        .map_err(pg_err)?;
        if updated.rows_affected() == 0 {
            return Err(CommerceError::Conflict("A2A escrow was modified concurrently".into()));
        }
        let mut event =
            a2a_transition_event_pg(command, &escrow, "a2a.escrow_funded.v1", "active", None);
        attach_command_context(&mut event, command);
        append_kernel_event_tx(tx.as_mut(), &event).await?;
        let aggregate_id = escrow.id.clone();
        let mut receipt = run.succeeded(escrow, Some(aggregate_id), None, None, vec![event.id]);
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(pg_err)?;
        Ok(receipt)
    }

    /// Preview or atomically freeze an active escrow for dispute resolution.
    pub async fn execute_dispute_a2a_escrow_async(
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
        let mut tx =
            self.pool.begin().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "a2a_escrow").await?
        {
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        let Some(row) = load_a2a_escrow_pg(
            tx.as_mut(),
            &command.payload.escrow_id,
            run.tenant_scope().0,
            run.tenant_scope().1,
        )
        .await?
        else {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.a2a.escrow_not_found",
                "A2A escrow does not exist",
                RetryDisposition::Never,
                "a2a_escrow",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        };
        let mut escrow = a2a_escrow_from_pg(row)?;
        if !matches!(escrow.status, A2AEscrowStatus::Funded | A2AEscrowStatus::Active) {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.a2a.escrow_not_disputable",
                &format!("cannot dispute escrow in {} status", escrow.status),
                RetryDisposition::Never,
                "a2a_escrow",
            );
            receipt.aggregate_id = Some(escrow.id);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        escrow.status = A2AEscrowStatus::Disputed;
        escrow.disputed_at = Some(started_at);
        escrow.updated_at = started_at;
        let mut metadata =
            escrow.metadata.take().and_then(|value| value.as_object().cloned()).unwrap_or_default();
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
            let mut receipt = preview_receipt(command, policy, "a2a_escrow");
            receipt.aggregate_id = Some(escrow.id.clone());
            receipt.result = Some(escrow);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        let updated = sqlx::query(
            "UPDATE a2a_escrows
             SET status = 'disputed', disputed_at = $1, metadata = $2, updated_at = $1
             WHERE id = $3 AND status IN ('funded', 'active')",
        )
        .bind(started_at)
        .bind(&escrow.metadata)
        .bind(&escrow.id)
        .execute(tx.as_mut())
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        if updated.rows_affected() == 0 {
            return Err(CommerceError::Conflict("A2A escrow was modified concurrently".into()));
        }
        let mut event = a2a_transition_event_pg(
            command,
            &escrow,
            "a2a.escrow_disputed.v1",
            "disputed",
            Some(&command.payload.reason),
        );
        event.payload["category"] = serde_json::json!(command.payload.category);
        attach_command_context(&mut event, command);
        append_kernel_event_tx(tx.as_mut(), &event).await?;
        let mut receipt = succeeded_a2a_receipt_pg(command, policy, escrow, event.id, started_at);
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        Ok(receipt)
    }

    /// Preview or atomically file a tenant-scoped dispute and freeze its escrow.
    pub async fn execute_file_a2a_dispute_async(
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
                principal_controls_address_pg(command, &input.claimant_address),
            )
        });
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;
        let mut tx =
            self.pool.begin().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "a2a_dispute").await?
        {
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        let tenant_id = run.tenant_scope().0;
        let store_id = run.tenant_scope().1;
        let Some(row) =
            load_a2a_escrow_pg(tx.as_mut(), &input.escrow_id, tenant_id, store_id).await?
        else {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.a2a.escrow_not_found",
                "A2A escrow does not exist in the command scope",
                RetryDisposition::Never,
                "a2a_dispute",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        };
        let escrow = a2a_escrow_from_pg(row)?;
        if !matches!(escrow.status, A2AEscrowStatus::Funded | A2AEscrowStatus::Active) {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.a2a.escrow_not_disputable",
                &format!("cannot file dispute for escrow in {} status", escrow.status),
                RetryDisposition::Never,
                "a2a_dispute",
            );
            receipt.aggregate_id = Some(escrow.id);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        let respondent_address = if input.claimant_address == escrow.buyer_address {
            escrow.seller_address.clone()
        } else if input.claimant_address == escrow.seller_address {
            escrow.buyer_address.clone()
        } else {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.a2a.dispute.claimant_not_participant",
                "claimant must be the escrow buyer or seller",
                RetryDisposition::Never,
                "a2a_dispute",
            );
            receipt.aggregate_id = Some(escrow.id);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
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
            let mut receipt = preview_receipt(command, policy, "a2a_dispute");
            receipt.aggregate_id = Some(dispute.id.clone());
            receipt.result = Some(dispute);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        sqlx::query(
            "INSERT INTO a2a_disputes (
                id, tenant_id, store_id, status, escrow_id, quote_id,
                claimant_address, respondent_address, reason, category,
                amount_decimal, asset, evidence_deadline, review_deadline,
                metadata, created_at, updated_at
             ) VALUES ($1, $2, $3, 'filed', $4, $5, $6, $7, $8, $9,
                       $10, $11, $12, $13, $14, $15, $15)",
        )
        .bind(&dispute.id)
        .bind(&dispute.tenant_id)
        .bind(&dispute.store_id)
        .bind(&dispute.escrow_id)
        .bind(&dispute.quote_id)
        .bind(&dispute.claimant_address)
        .bind(&dispute.respondent_address)
        .bind(&dispute.reason)
        .bind(&dispute.category)
        .bind(dispute.amount)
        .bind(&dispute.asset)
        .bind(dispute.evidence_deadline)
        .bind(dispute.review_deadline)
        .bind(&dispute.metadata)
        .bind(dispute.created_at)
        .execute(tx.as_mut())
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let updated = sqlx::query(
            "UPDATE a2a_escrows
             SET status = 'disputed', disputed_at = $1, dispute_id = $2, updated_at = $1
             WHERE id = $3 AND tenant_id = $4 AND store_id = $5
               AND status IN ('funded', 'active')",
        )
        .bind(started_at)
        .bind(&dispute.id)
        .bind(&escrow.id)
        .bind(tenant_id)
        .bind(store_id)
        .execute(tx.as_mut())
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        if updated.rows_affected() == 0 {
            return Err(CommerceError::Conflict("A2A escrow was modified concurrently".into()));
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
        append_kernel_event_tx(tx.as_mut(), &event).await?;
        let aggregate_id = dispute.id.clone();
        let mut receipt = succeeded_kernel_receipt_pg(
            command,
            policy,
            dispute,
            "a2a_dispute",
            aggregate_id,
            vec![event.id],
            started_at,
        );
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        Ok(receipt)
    }

    /// Preview or atomically append immutable, content-addressed dispute evidence.
    pub async fn execute_submit_a2a_dispute_evidence_async(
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
            submit_evidence_guard(
                input,
                principal_controls_address_pg(command, &input.submitted_by),
            )
        });
        let request_hash = run.request_hash.clone();
        let policy = run.policy.clone();
        let started_at = run.started_at;
        let mut tx =
            self.pool.begin().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "a2a_dispute_evidence")
                .await?
        {
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        let tenant_id = run.tenant_scope().0;
        let store_id = run.tenant_scope().1;
        let Some(row) =
            load_a2a_dispute_pg(tx.as_mut(), &input.dispute_id, tenant_id, store_id).await?
        else {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.a2a.dispute_not_found",
                "A2A dispute does not exist in the command scope",
                RetryDisposition::Never,
                "a2a_dispute_evidence",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        };
        let dispute = a2a_dispute_from_pg(row)?;
        if !matches!(
            dispute.status,
            A2ADisputeStatus::Filed
                | A2ADisputeStatus::EvidencePeriod
                | A2ADisputeStatus::UnderReview
        ) || started_at > dispute.evidence_deadline
        {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.a2a.dispute.evidence_closed",
                "evidence is closed for this dispute",
                RetryDisposition::Never,
                "a2a_dispute_evidence",
            );
            receipt.aggregate_id = Some(dispute.id);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        if input.submitted_by != dispute.claimant_address
            && input.submitted_by != dispute.respondent_address
        {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.a2a.dispute.submitter_not_participant",
                "evidence submitter must be a dispute participant",
                RetryDisposition::Never,
                "a2a_dispute_evidence",
            );
            receipt.aggregate_id = Some(dispute.id);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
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
            let mut receipt = preview_receipt(command, policy, "a2a_dispute_evidence");
            receipt.aggregate_id = Some(evidence.id.clone());
            receipt.result = Some(evidence);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        sqlx::query(
            "INSERT INTO a2a_dispute_evidence (
                id, tenant_id, store_id, dispute_id, submitted_by, evidence_type,
                title, description, content, content_hash, created_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(&evidence.id)
        .bind(&evidence.tenant_id)
        .bind(&evidence.store_id)
        .bind(&evidence.dispute_id)
        .bind(&evidence.submitted_by)
        .bind(&evidence.evidence_type)
        .bind(&evidence.title)
        .bind(&evidence.description)
        .bind(&evidence.content)
        .bind(&evidence.content_hash)
        .bind(evidence.created_at)
        .execute(tx.as_mut())
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        sqlx::query(
            "UPDATE a2a_disputes
             SET status = CASE WHEN status = 'filed' THEN 'evidence_period' ELSE status END,
                 updated_at = $1
             WHERE id = $2 AND tenant_id = $3 AND store_id = $4",
        )
        .bind(started_at)
        .bind(&dispute.id)
        .bind(tenant_id)
        .bind(store_id)
        .execute(tx.as_mut())
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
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
        append_kernel_event_tx(tx.as_mut(), &event).await?;
        let aggregate_id = dispute.id;
        let mut receipt = succeeded_kernel_receipt_pg(
            command,
            policy,
            evidence,
            "a2a_dispute_evidence",
            aggregate_id,
            vec![event.id],
            started_at,
        );
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        Ok(receipt)
    }

    /// Preview or atomically resolve a dispute and move its escrow in the same transaction.
    pub async fn execute_resolve_a2a_dispute_async(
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
        let mut tx =
            self.pool.begin().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "a2a_dispute").await?
        {
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        let tenant_id = run.tenant_scope().0;
        let store_id = run.tenant_scope().1;
        let Some(row) =
            load_a2a_dispute_pg(tx.as_mut(), &input.dispute_id, tenant_id, store_id).await?
        else {
            let mut receipt = rejected_receipt(
                command,
                Some(policy.clone()),
                "commerce.a2a.dispute_not_found",
                "A2A dispute does not exist in the command scope",
                RetryDisposition::Never,
                "a2a_dispute",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        };
        let mut dispute = a2a_dispute_from_pg(row)?;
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
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        let Some(escrow_row) =
            load_a2a_escrow_pg(tx.as_mut(), &dispute.escrow_id, tenant_id, store_id).await?
        else {
            return Err(CommerceError::DatabaseError(
                "scoped dispute references a missing escrow".into(),
            ));
        };
        let mut escrow = a2a_escrow_from_pg(escrow_row)?;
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
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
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
                        return Err(CommerceError::ValidationError(
                            "split resolution requires buyer_amount and seller_amount".into(),
                        ));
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
                        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
                        tx.commit()
                            .await
                            .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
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
                    append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
                    tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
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
            let mut receipt = preview_receipt(command, policy, "a2a_dispute");
            receipt.aggregate_id = Some(dispute.id.clone());
            receipt.result = Some(result);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        sqlx::query(
            "UPDATE a2a_disputes SET status = $1, resolution_type = $2,
                    buyer_amount_decimal = $3, seller_amount_decimal = $4,
                    resolution_note = $5, resolved_by = $6, resolved_at = $7, updated_at = $8
             WHERE id = $9 AND tenant_id = $10 AND store_id = $11
               AND status IN ('filed', 'evidence_period', 'under_review', 'escalated')",
        )
        .bind(dispute.status.to_string())
        .bind(dispute.resolution_type.map(|value| value.to_string()))
        .bind(dispute.buyer_amount)
        .bind(dispute.seller_amount)
        .bind(&dispute.resolution_note)
        .bind(&dispute.resolved_by)
        .bind(dispute.resolved_at)
        .bind(started_at)
        .bind(&dispute.id)
        .bind(tenant_id)
        .bind(store_id)
        .execute(tx.as_mut())
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        sqlx::query(
            "UPDATE a2a_escrows SET status = $1, released_at = $2, updated_at = $3
             WHERE id = $4 AND tenant_id = $5 AND store_id = $6
               AND status = 'disputed' AND dispute_id = $7",
        )
        .bind(escrow.status.to_string())
        .bind(escrow.released_at)
        .bind(started_at)
        .bind(&escrow.id)
        .bind(tenant_id)
        .bind(store_id)
        .bind(&dispute.id)
        .execute(tx.as_mut())
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let mut dispute_event = KernelOutboxEvent::domain(
            if final_resolution { "a2a.dispute_resolved.v1" } else { "a2a.dispute_escalated.v1" },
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
        append_kernel_event_tx(tx.as_mut(), &dispute_event).await?;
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
            append_kernel_event_tx(tx.as_mut(), &escrow_event).await?;
            event_ids.push(escrow_event.id);
        }
        let aggregate_id = dispute.id.clone();
        let mut receipt = succeeded_kernel_receipt_pg(
            command,
            policy,
            result,
            "a2a_dispute",
            aggregate_id,
            event_ids,
            started_at,
        );
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        Ok(receipt)
    }

    /// Preview or atomically return escrowed value to its buyer.
    pub async fn execute_refund_a2a_escrow_async(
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
        let mut tx =
            self.pool.begin().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "a2a_escrow").await?
        {
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        let Some(row) = load_a2a_escrow_pg(
            tx.as_mut(),
            &command.payload.escrow_id,
            run.tenant_scope().0,
            run.tenant_scope().1,
        )
        .await?
        else {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.a2a.escrow_not_found",
                "A2A escrow does not exist",
                RetryDisposition::Never,
                "a2a_escrow",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        };
        let mut escrow = a2a_escrow_from_pg(row)?;
        if !matches!(
            escrow.status,
            A2AEscrowStatus::Created
                | A2AEscrowStatus::Funded
                | A2AEscrowStatus::Active
                | A2AEscrowStatus::Disputed
        ) {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.a2a.escrow_not_refundable",
                &format!("cannot refund escrow in {} status", escrow.status),
                RetryDisposition::Never,
                "a2a_escrow",
            );
            receipt.aggregate_id = Some(escrow.id);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        escrow.status = A2AEscrowStatus::Refunded;
        escrow.updated_at = started_at;
        if command.mode == ExecutionMode::Preview {
            let mut receipt = preview_receipt(command, policy, "a2a_escrow");
            receipt.aggregate_id = Some(escrow.id.clone());
            receipt.result = Some(escrow);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        let updated = sqlx::query(
            "UPDATE a2a_escrows SET status = 'refunded', updated_at = $1
             WHERE id = $2 AND status IN ('created', 'funded', 'active', 'disputed')",
        )
        .bind(started_at)
        .bind(&escrow.id)
        .execute(tx.as_mut())
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        if updated.rows_affected() == 0 {
            return Err(CommerceError::Conflict("A2A escrow was modified concurrently".into()));
        }
        let mut event = a2a_transition_event_pg(
            command,
            &escrow,
            "a2a.escrow_refunded.v1",
            "refunded",
            command.payload.reason.as_deref(),
        );
        attach_command_context(&mut event, command);
        append_kernel_event_tx(tx.as_mut(), &event).await?;
        let mut receipt = succeeded_a2a_receipt_pg(command, policy, escrow, event.id, started_at);
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        Ok(receipt)
    }

    /// Preview or atomically release an A2A escrow whose conditions are met.
    pub async fn execute_release_a2a_escrow_async(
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
        let mut tx =
            self.pool.begin().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        lock_kernel_idempotency_pg(tx.as_mut(), &command.idempotency_key).await?;
        if let Some(receipt) =
            settled_receipt_tx(tx.as_mut(), command, &run, &request_hash, "a2a_escrow").await?
        {
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        let row = sqlx::query_as::<_, A2AEscrowRow>(
            "SELECT id, status, quote_id, payment_id, buyer_address, seller_address, amount,
                    amount_decimal, asset, network, release_conditions, funded_at, released_at,
                    disputed_at, dispute_id, expires_at, auto_release_after, metadata,
                    created_at, updated_at, tenant_id, store_id
                    FROM a2a_escrows
                    WHERE id = $1 AND tenant_id = $2 AND store_id = $3 FOR UPDATE",
        )
        .bind(&command.payload.escrow_id)
        .bind(run.tenant_scope().0)
        .bind(run.tenant_scope().1)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        let Some(row) = row else {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.a2a.escrow_not_found",
                "A2A escrow does not exist",
                RetryDisposition::Never,
                "a2a_escrow",
            );
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        };
        let escrow = a2a_escrow_from_pg(row)?;
        if !matches!(escrow.status, A2AEscrowStatus::Funded | A2AEscrowStatus::Active) {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.a2a.escrow_not_releasable",
                &format!("cannot release escrow in {} status", escrow.status),
                RetryDisposition::Never,
                "a2a_escrow",
            );
            receipt.aggregate_id = Some(escrow.id.clone());
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        if escrow.expires_at <= started_at {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.a2a.escrow_expired",
                "escrow has reached its expiry and must be refunded",
                RetryDisposition::Never,
                "a2a_escrow",
            );
            receipt.aggregate_id = Some(escrow.id.clone());
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        if !a2a_release_conditions_met_pg(tx.as_mut(), &escrow, started_at).await? {
            let mut receipt = rejected_receipt(
                command,
                Some(policy),
                "commerce.a2a.escrow_conditions_unmet",
                "not all escrow release conditions are met",
                RetryDisposition::Never,
                "a2a_escrow",
            );
            receipt.aggregate_id = Some(escrow.id.clone());
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        let mut released = escrow;
        released.status = A2AEscrowStatus::Released;
        released.released_at = Some(started_at);
        released.updated_at = started_at;
        if command.mode == ExecutionMode::Preview {
            let mut receipt = preview_receipt(command, policy, "a2a_escrow");
            receipt.aggregate_id = Some(released.id.clone());
            receipt.result = Some(released);
            append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
            tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
            return Ok(receipt);
        }
        let updated = sqlx::query(
            "UPDATE a2a_escrows SET status = 'released', released_at = $1, updated_at = $1
             WHERE id = $2 AND status IN ('funded', 'active')",
        )
        .bind(started_at)
        .bind(&released.id)
        .execute(tx.as_mut())
        .await
        .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        if updated.rows_affected() == 0 {
            return Err(CommerceError::Conflict("A2A escrow was modified concurrently".into()));
        }
        let mut event = KernelOutboxEvent::domain(
            "a2a.escrow_released.v1",
            "a2a_escrow",
            released.id.clone(),
            serde_json::json!({"escrow_id": released.id, "quote_id": released.quote_id,
                "payment_id": released.payment_id, "buyer_address": released.buyer_address,
                "seller_address": released.seller_address, "amount": released.amount.to_string(),
                "amount_decimal": released.amount_decimal.to_string(), "asset": released.asset,
                "network": released.network, "status": "released"}),
            Some(command.idempotency_key.clone()),
        );
        attach_command_context(&mut event, command);
        append_kernel_event_tx(tx.as_mut(), &event).await?;
        let mut receipt = ExecutionReceipt {
            contract_version: stateset_core::KERNEL_CONTRACT_VERSION.into(),
            receipt_id: Uuid::new_v4(),
            command_id: command.command_id,
            idempotency_key: command.idempotency_key.clone(),
            command_type: command.command_type.clone(),
            status: ExecutionStatus::Succeeded,
            result: Some(released.clone()),
            error_code: None,
            error_message: None,
            retry: RetryDisposition::SameKey,
            aggregate_type: Some("a2a_escrow".into()),
            aggregate_id: Some(released.id.clone()),
            version_before: None,
            version_after: None,
            event_ids: vec![event.id],
            policy: Some(policy),
            economic_context: Some(stateset_core::EconomicReceiptContext::from_command(command)),
            audit_hash: None,
            started_at,
            completed_at: Utc::now(),
        };
        append_receipt(tx.as_mut(), &request_hash, &mut receipt).await?;
        tx.commit().await.map_err(|e| CommerceError::DatabaseError(e.to_string()))?;
        Ok(receipt)
    }
}

async fn load_a2a_escrow_pg(
    tx: &mut sqlx::PgConnection,
    escrow_id: &str,
    tenant_id: &str,
    store_id: &str,
) -> Result<Option<A2AEscrowRow>> {
    sqlx::query_as::<_, A2AEscrowRow>(
        "SELECT id, status, quote_id, payment_id, buyer_address, seller_address, amount,
                amount_decimal, asset, network, release_conditions, funded_at, released_at,
                disputed_at, dispute_id, expires_at, auto_release_after, metadata,
                created_at, updated_at, tenant_id, store_id
                FROM a2a_escrows
                WHERE id = $1 AND tenant_id = $2 AND store_id = $3 FOR UPDATE",
    )
    .bind(escrow_id)
    .bind(tenant_id)
    .bind(store_id)
    .fetch_optional(tx)
    .await
    .map_err(|e| CommerceError::DatabaseError(e.to_string()))
}

fn a2a_transition_event_pg<T>(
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

fn succeeded_a2a_receipt_pg<C>(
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

fn principal_controls_address_pg<C>(command: &CommandEnvelope<C>, address: &str) -> bool {
    command.principal.id == address || command.principal.delegated_by.as_deref() == Some(address)
}

fn a2a_dispute_from_pg(row: A2ADisputeRow) -> Result<A2ADispute> {
    let status = row.status.parse::<A2ADisputeStatus>().map_err(|error| {
        CommerceError::DatabaseError(format!("invalid A2A dispute status: {error}"))
    })?;
    let resolution_type = row
        .resolution_type
        .map(|value| value.parse::<A2ADisputeResolutionType>())
        .transpose()
        .map_err(|error| {
            CommerceError::DatabaseError(format!("invalid A2A resolution type: {error}"))
        })?;
    Ok(A2ADispute {
        id: row.id,
        tenant_id: row.tenant_id,
        store_id: row.store_id,
        status,
        escrow_id: row.escrow_id,
        quote_id: row.quote_id,
        claimant_address: row.claimant_address,
        respondent_address: row.respondent_address,
        reason: row.reason,
        category: row.category,
        amount: row.amount_decimal,
        asset: row.asset,
        resolution_type,
        buyer_amount: row.buyer_amount_decimal,
        seller_amount: row.seller_amount_decimal,
        resolution_note: row.resolution_note,
        resolved_by: row.resolved_by,
        evidence_deadline: row.evidence_deadline,
        review_deadline: row.review_deadline,
        metadata: row.metadata,
        created_at: row.created_at,
        updated_at: row.updated_at,
        resolved_at: row.resolved_at,
    })
}

async fn load_a2a_dispute_pg(
    tx: &mut sqlx::PgConnection,
    dispute_id: &str,
    tenant_id: &str,
    store_id: &str,
) -> Result<Option<A2ADisputeRow>> {
    sqlx::query_as::<_, A2ADisputeRow>(
        "SELECT id, tenant_id, store_id, status, escrow_id, quote_id,
                claimant_address, respondent_address, reason, category,
                amount_decimal, asset, resolution_type, buyer_amount_decimal,
                seller_amount_decimal, resolution_note, resolved_by, evidence_deadline,
                review_deadline, metadata, created_at, updated_at, resolved_at
         FROM a2a_disputes
         WHERE id = $1 AND tenant_id = $2 AND store_id = $3 FOR UPDATE",
    )
    .bind(dispute_id)
    .bind(tenant_id)
    .bind(store_id)
    .fetch_optional(tx)
    .await
    .map_err(|error| CommerceError::DatabaseError(error.to_string()))
}

fn a2a_escrow_from_pg(row: A2AEscrowRow) -> Result<A2AEscrow> {
    let status = row.status.parse::<A2AEscrowStatus>().map_err(|error| {
        CommerceError::DatabaseError(format!("invalid A2A escrow status: {error}"))
    })?;
    let release_conditions = serde_json::from_value(row.release_conditions)
        .map_err(|error| CommerceError::DatabaseError(error.to_string()))?;
    Ok(A2AEscrow {
        id: row.id,
        tenant_id: row.tenant_id,
        store_id: row.store_id,
        status,
        quote_id: row.quote_id,
        payment_id: row.payment_id,
        buyer_address: row.buyer_address,
        seller_address: row.seller_address,
        amount: row.amount,
        amount_decimal: row.amount_decimal,
        asset: row.asset,
        network: row.network,
        release_conditions,
        funded_at: row.funded_at,
        released_at: row.released_at,
        disputed_at: row.disputed_at,
        dispute_id: row.dispute_id,
        expires_at: row.expires_at,
        auto_release_after: row.auto_release_after,
        metadata: row.metadata,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

async fn a2a_release_conditions_met_pg(
    tx: &mut sqlx::PgConnection,
    escrow: &A2AEscrow,
    now: chrono::DateTime<Utc>,
) -> Result<bool> {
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
                    sqlx::query_scalar::<_, bool>(
                        "SELECT status = 'fulfilled' FROM a2a_quotes WHERE id::text = $1",
                    )
                    .bind(quote_id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|error| CommerceError::DatabaseError(error.to_string()))?
                    .unwrap_or(false)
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
