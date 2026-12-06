//! Operator-owned processor accounts for server-side card routing.
use super::*;
use stateset_embedded::{
    AdyenProvider, CheckoutComProvider, PaymentProvider, ProcessorRoute, ProviderDecision,
    RoutedAuthorization, SquareProvider, StripeProvider,
};

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CardProcessorAccount {
    pub account: String,
    #[napi(ts_type = "'stripe' | 'square' | 'adyen' | 'checkout_com'")]
    pub provider: String,
    pub secret: String,
    pub location: Option<String>,
    pub merchant_account: Option<String>,
    pub live_prefix: Option<String>,
    pub processing_channel_id: Option<String>,
    pub return_url: Option<String>,
    pub sandbox: Option<bool>,
    pub currencies: Vec<String>,
    #[napi(ts_type = "Array<PaymentMethodType>")]
    pub methods: Vec<String>,
    pub available: bool,
    pub token: Option<String>,
    pub customer: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct RouteCardInput {
    pub payment_id: String,
    #[napi(ts_type = "'authorize' | 'capture' | 'refund' | 'selected' | 'reconcile' | 'expire'")]
    pub action: String,
    pub accounts: Vec<CardProcessorAccount>,
    pub amount: Option<String>,
    pub request_key: Option<String>,
    pub reason: Option<String>,
    pub account: Option<String>,
    pub reference: Option<String>,
}

/// Result of a server-side routed card operation.
#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct RouteCardOutput {
    pub state: String,
    pub account: Option<String>,
    pub provider: Option<String>,
    pub reference: Option<String>,
    pub action_url: Option<String>,
    pub code: Option<String>,
    pub message: Option<String>,
    pub refund_id: Option<String>,
    pub amount: Option<String>,
    pub currency: Option<String>,
}

fn status(decision: ProviderDecision) -> RouteCardOutput {
    match decision {
        ProviderDecision::Authorized { reference } => RouteCardOutput {
            state: "authorized".to_string(),
            reference: Some(reference),
            ..Default::default()
        },
        ProviderDecision::Captured { reference } => RouteCardOutput {
            state: "captured".to_string(),
            reference: Some(reference),
            ..Default::default()
        },
        ProviderDecision::Pending { reference } => RouteCardOutput {
            state: "pending".to_string(),
            reference: Some(reference),
            ..Default::default()
        },
        ProviderDecision::RequiresAction { reference, action_url } => RouteCardOutput {
            state: "requires_action".to_string(),
            reference: Some(reference),
            action_url,
            ..Default::default()
        },
        ProviderDecision::Declined { code, message } => RouteCardOutput {
            state: "declined".to_string(),
            code: Some(code),
            message: Some(message),
            ..Default::default()
        },
    }
}

pub(super) fn run(engine: &RustCommerce, input: RouteCardInput) -> Result<RouteCardOutput> {
    let id =
        input.payment_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid payment ID"))?;
    let accounts = input.accounts;
    let providers = accounts
        .iter()
        .map(|route| -> Result<Box<dyn PaymentProvider>> {
            let make_error =
                |e| wrap(ErrCode::Validation, "Invalid card processor configuration", e);
            match route.provider.as_str() {
                "stripe" => {
                    let client = StripeProvider::new(&route.secret).map_err(make_error)?;
                    Ok(Box::new(match &route.customer {
                        Some(id) => client.with_customer(id.clone()).map_err(make_error)?,
                        None => client,
                    }))
                }
                "square" => Ok(Box::new(
                    SquareProvider::new(
                        &route.secret,
                        route.location.as_deref().unwrap_or(""),
                        route.sandbox.unwrap_or(true),
                    )
                    .map_err(make_error)?,
                )),
                "adyen" => {
                    let merchant = route
                        .merchant_account
                        .as_deref()
                        .or(route.location.as_deref())
                        .unwrap_or("");
                    let mut client =
                        AdyenProvider::new(&route.secret, merchant, route.sandbox.unwrap_or(true))
                            .map_err(make_error)?;
                    if let Some(prefix) = &route.live_prefix {
                        client = client.with_live_prefix(prefix).map_err(make_error)?;
                    }
                    if let Some(return_url) = &route.return_url {
                        client = client.with_return_url(return_url);
                    }
                    if let Some(shopper) = &route.customer {
                        client = client.with_shopper_reference(shopper);
                    }
                    Ok(Box::new(client))
                }
                "checkout_com" | "checkout-com" | "checkout.com" => {
                    let mut client =
                        CheckoutComProvider::new(&route.secret, route.sandbox.unwrap_or(true))
                            .map_err(make_error)?;
                    if let Some(channel_id) = &route.processing_channel_id {
                        client =
                            client.with_processing_channel_id(channel_id).map_err(make_error)?;
                    }
                    Ok(Box::new(client))
                }
                _ => Err(coded(ErrCode::Validation, "Choose a supported card processor")),
            }
        })
        .collect::<Result<Vec<_>>>()?;
    let currencies: Vec<Vec<&str>> =
        accounts.iter().map(|r| r.currencies.iter().map(String::as_str).collect()).collect();
    let methods: Vec<Vec<stateset_core::PaymentMethodType>> = accounts
        .iter()
        .map(|r| {
            r.methods
                .iter()
                .map(|m| {
                    m.parse()
                        .map_err(|_| coded(ErrCode::Validation, "Invalid route payment method"))
                })
                .collect()
        })
        .collect::<Result<_>>()?;
    let routes: Vec<_> = accounts
        .iter()
        .enumerate()
        .map(|(i, item)| ProcessorRoute {
            account: &item.account,
            provider: providers[i].as_ref(),
            currencies: &currencies[i],
            methods: &methods[i],
            available: item.available,
            token: item.token.as_deref().unwrap_or(""),
        })
        .collect();
    let payments = engine.payments();
    let failure = |e| wrap(ErrCode::ExternalService, "Card routing failed", e);
    let value = match input.action.as_str() {
        "expire" => RouteCardOutput {
            state: if payments.expire_unstarted_authorization(id).map_err(failure)? {
                "expired".to_string()
            } else {
                "retained".to_string()
            },
            ..Default::default()
        },
        "selected" => match payments.selected_processor(id).map_err(failure)? {
            Some((account, provider, reference)) => RouteCardOutput {
                state: "selected".to_string(),
                account: Some(account),
                provider: Some(provider),
                reference: Some(reference),
                ..Default::default()
            },
            None => RouteCardOutput { state: "unselected".to_string(), ..Default::default() },
        },
        "authorize" | "reconcile" => match (if input.action == "reconcile" {
            payments.reconcile_routed_authorization(
                id,
                &routes,
                input.account.as_deref().unwrap_or(""),
                input.reference.as_deref().unwrap_or(""),
            )
        } else {
            payments.authorize_interactive(id, &routes)
        })
        .map_err(failure)?
        {
            RoutedAuthorization::CollectToken { account } => RouteCardOutput {
                state: "collect_token".to_string(),
                account: Some(account),
                ..Default::default()
            },
            RoutedAuthorization::Decision { account, decision } => {
                let mut value = status(decision);
                value.account = account;
                value
            }
        },
        "capture" => status(payments.capture_routed(id, &routes).map_err(failure)?),
        "refund" => {
            let amount = parse_decimal_str(input.amount.as_deref().unwrap_or(""), "refund amount")?;
            let refund = payments
                .refund_routed(
                    id,
                    &routes,
                    amount,
                    input.request_key.as_deref().unwrap_or(""),
                    input.reason.as_deref().unwrap_or("Merchant refund"),
                )
                .map_err(failure)?;
            RouteCardOutput {
                state: refund.status.to_string(),
                refund_id: Some(refund.id.to_string()),
                amount: Some(refund.amount.normalize().to_string()),
                currency: Some(refund.currency.to_string()),
                ..Default::default()
            }
        }
        _ => return Err(coded(ErrCode::Validation, "Unknown card routing operation")),
    };
    Ok(value)
}
