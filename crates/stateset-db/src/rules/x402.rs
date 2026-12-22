//! x402 cart checkout rules shared by both backends.

use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use stateset_core::{CommerceError, Result, X402Asset};

/// Convert a cart's decimal `grand_total` into exact smallest-unit `u64`
/// amount for `asset`.
///
/// Rejects negative totals, sub-unit fractional dust, and amounts that exceed
/// `u64::MAX` (for example, `>= 18.45` DAI or ETH at 18 decimals) instead of
/// truncating silently to `0`.
pub(crate) fn cart_expected_amount(grand_total: Decimal, asset: X402Asset) -> Result<u64> {
    if grand_total.is_sign_negative() {
        return Err(CommerceError::ValidationError(format!(
            "x402 cart grand_total cannot be negative: {grand_total}"
        )));
    }
    let decimals = u32::from(asset.decimals());
    let factor = 10u128.checked_pow(decimals).ok_or_else(|| {
        CommerceError::ValidationError(format!(
            "x402 asset {asset} has unsupported decimal precision {decimals}"
        ))
    })?;
    let scaled = grand_total.checked_mul(Decimal::from(factor)).ok_or_else(|| {
        CommerceError::ValidationError(format!(
            "x402 cart total {grand_total} overflows decimal scaling for {asset}"
        ))
    })?;
    if !scaled.fract().is_zero() {
        return Err(CommerceError::ValidationError(format!(
            "x402 cart total {grand_total} has more than {decimals} decimal places for {asset}"
        )));
    }
    scaled.to_u64().ok_or_else(|| {
        CommerceError::ValidationError(format!(
            "x402 cart total {grand_total} {asset} exceeds u64 smallest-unit capacity"
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn usdc_six_decimals_scales_exactly() {
        assert_eq!(cart_expected_amount(dec!(19.99), X402Asset::Usdc).unwrap(), 19_990_000);
        assert_eq!(cart_expected_amount(dec!(0), X402Asset::Usdc).unwrap(), 0);
    }

    #[test]
    fn dai_and_eth_overflow_returns_validation_error_instead_of_zero() {
        // 25 DAI * 10^18 > u64::MAX (~18.4467 * 10^18)
        let err = cart_expected_amount(dec!(25.00), X402Asset::Dai).unwrap_err();
        assert!(matches!(err, CommerceError::ValidationError(_)));
        let eth_err = cart_expected_amount(dec!(25.00), X402Asset::Eth).unwrap_err();
        assert!(matches!(eth_err, CommerceError::ValidationError(_)));
        // Small DAI amounts that fit in u64 still work
        assert_eq!(
            cart_expected_amount(dec!(1.5), X402Asset::Dai).unwrap(),
            1_500_000_000_000_000_000
        );
    }

    #[test]
    fn rejects_negative_and_fractional_subunits() {
        assert!(matches!(
            cart_expected_amount(dec!(-1.00), X402Asset::Usdc),
            Err(CommerceError::ValidationError(_))
        ));
        assert!(matches!(
            cart_expected_amount(dec!(1.0000001), X402Asset::Usdc),
            Err(CommerceError::ValidationError(_))
        ));
    }
}
