//! Tax calculation with multi-jurisdiction and compound tax support.
//!
//! All functions are pure — no side effects, fully deterministic.

use crate::arithmetic::{add, mul};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::error::PricingResult;
use crate::rounding::{RoundingPolicy, round};
use crate::validation::{validate_non_negative, validate_tax_rate};

/// What a tax rule applies to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum TaxAppliesTo {
    /// Applies to all items.
    AllItems,
    /// Only applies to items in specific categories.
    SpecificCategories(Vec<String>),
    /// Only applies to shipping.
    ShippingOnly,
}

/// A single tax rule for a jurisdiction.
///
/// # Example
///
/// ```rust
/// use stateset_pricing::{TaxRule, TaxAppliesTo};
/// use rust_decimal_macros::dec;
///
/// let rule = TaxRule {
///     jurisdiction: "CA".into(),
///     rate: dec!(0.0725),
///     applies_to: TaxAppliesTo::AllItems,
///     compound: false,
/// };
/// assert_eq!(rule.jurisdiction, "CA");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaxRule {
    /// Jurisdiction name (e.g. "CA", "NY", "VAT-EU").
    pub jurisdiction: String,
    /// Tax rate (e.g. 0.0725 = 7.25%).
    pub rate: Decimal,
    /// What this tax applies to.
    pub applies_to: TaxAppliesTo,
    /// If true, this tax is compounded on top of previously computed taxes.
    pub compound: bool,
}

/// An item that can be taxed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaxableItem {
    /// Taxable amount.
    pub amount: Decimal,
    /// Product category for category-based tax rules.
    pub category: Option<String>,
    /// If true, this item is tax-exempt.
    pub exempt: bool,
}

/// Context for tax calculation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaxContext {
    /// Taxable items.
    pub items: Vec<TaxableItem>,
    /// Shipping amount (may be taxed separately).
    pub shipping: Decimal,
}

/// A single computed tax line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaxLine {
    /// The jurisdiction this tax comes from.
    pub jurisdiction: String,
    /// The tax rate.
    pub rate: Decimal,
    /// The amount that was taxed.
    pub taxable_amount: Decimal,
    /// The computed tax.
    pub tax_amount: Decimal,
}

/// Result of a tax calculation.
///
/// ```rust
/// use stateset_pricing::TaxResult;
/// use rust_decimal::Decimal;
///
/// let r = TaxResult {
///     tax_lines: vec![],
///     total_tax: Decimal::ZERO,
/// };
/// assert!(r.tax_lines.is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaxResult {
    /// Individual tax lines per jurisdiction.
    pub tax_lines: Vec<TaxLine>,
    /// Sum of all tax amounts.
    pub total_tax: Decimal,
}

/// Calculate taxes on items and shipping for a set of tax rules.
///
/// Tax rules are applied in order. Non-compound taxes are calculated on the
/// original taxable base. Compound taxes are calculated on the base plus
/// all previously computed taxes.
///
/// # Example
///
/// ```rust
/// use stateset_pricing::{
///     TaxRule, TaxAppliesTo, TaxableItem, TaxContext, TaxResult,
///     RoundingPolicy, calculate_tax,
/// };
/// use rust_decimal_macros::dec;
///
/// let rules = vec![TaxRule {
///     jurisdiction: "CA".into(),
///     rate: dec!(0.0725),
///     applies_to: TaxAppliesTo::AllItems,
///     compound: false,
/// }];
///
/// let context = TaxContext {
///     items: vec![TaxableItem {
///         amount: dec!(100.00),
///         category: None,
///         exempt: false,
///     }],
///     shipping: dec!(0),
/// };
///
/// let result = calculate_tax(&rules, &context, &RoundingPolicy::usd());
/// assert_eq!(result.total_tax, dec!(7.25));
/// ```
#[must_use]
pub fn calculate_tax(
    rules: &[TaxRule],
    context: &TaxContext,
    rounding: &RoundingPolicy,
) -> TaxResult {
    try_calculate_tax(rules, context, rounding).expect("invalid tax input")
}

/// Calculate taxes after validating rule rates and taxable amounts.
pub fn try_calculate_tax(
    rules: &[TaxRule],
    context: &TaxContext,
    rounding: &RoundingPolicy,
) -> PricingResult<TaxResult> {
    validate_non_negative("shipping amount", context.shipping)?;
    for item in &context.items {
        validate_non_negative("taxable amount", item.amount)?;
    }
    for rule in rules {
        validate_tax_rate(rule.rate)?;
    }

    let mut tax_lines = Vec::new();
    let mut total_tax = Decimal::ZERO;
    let mut item_taxes = vec![Decimal::ZERO; context.items.len()];
    let mut shipping_tax = Decimal::ZERO;

    for rule in rules {
        let (taxable_base, prior_scoped_tax, matched_indices) =
            compute_scoped_base(rule, context, &item_taxes, shipping_tax)?;

        if taxable_base.is_zero() {
            continue;
        }

        // For compound taxes, add only previously computed taxes that applied
        // to the same taxable scope (matching items or shipping).
        let effective_base =
            if rule.compound { add(taxable_base, prior_scoped_tax)? } else { taxable_base };

        let tax_amount = round(mul(effective_base, rule.rate)?, rounding);

        if !tax_amount.is_zero() {
            total_tax = add(total_tax, tax_amount)?;
            match &rule.applies_to {
                TaxAppliesTo::ShippingOnly => {
                    shipping_tax = add(shipping_tax, tax_amount)?;
                }
                TaxAppliesTo::AllItems | TaxAppliesTo::SpecificCategories(_) => {
                    allocate_item_taxes(
                        &matched_indices,
                        context,
                        rule.compound,
                        effective_base,
                        tax_amount,
                        rounding,
                        &mut item_taxes,
                    )?;
                }
            }
            tax_lines.push(TaxLine {
                jurisdiction: rule.jurisdiction.clone(),
                rate: rule.rate,
                taxable_amount: effective_base,
                tax_amount,
            });
        }
    }

    Ok(TaxResult { tax_lines, total_tax })
}

/// Compute the taxable base, prior tax accumulated on that same scope, and
/// matching item indices for a given rule.
fn compute_scoped_base(
    rule: &TaxRule,
    context: &TaxContext,
    item_taxes: &[Decimal],
    shipping_tax: Decimal,
) -> PricingResult<(Decimal, Decimal, Vec<usize>)> {
    match &rule.applies_to {
        TaxAppliesTo::ShippingOnly => Ok((context.shipping, shipping_tax, Vec::new())),
        TaxAppliesTo::AllItems | TaxAppliesTo::SpecificCategories(_) => {
            let mut matched_indices = Vec::new();
            let mut base = Decimal::ZERO;
            let mut prior = Decimal::ZERO;
            for (idx, item) in context.items.iter().enumerate() {
                if item.exempt {
                    continue;
                }
                let matches = match &rule.applies_to {
                    TaxAppliesTo::AllItems => true,
                    TaxAppliesTo::SpecificCategories(cats) => {
                        item.category.as_ref().is_some_and(|c| cats.contains(c))
                    }
                    TaxAppliesTo::ShippingOnly => false,
                };
                if matches {
                    matched_indices.push(idx);
                    base = add(base, item.amount)?;
                    prior = add(prior, item_taxes[idx])?;
                }
            }
            Ok((base, prior, matched_indices))
        }
    }
}

/// Attribute a rounded line tax back across its matching items proportionally
/// so later compound rules only compound tax on items that actually bore it.
fn allocate_item_taxes(
    matched_indices: &[usize],
    context: &TaxContext,
    compound: bool,
    effective_base: Decimal,
    tax_amount: Decimal,
    rounding: &RoundingPolicy,
    item_taxes: &mut [Decimal],
) -> PricingResult<()> {
    if matched_indices.is_empty() || effective_base.is_zero() {
        return Ok(());
    }
    if matched_indices.len() == 1 {
        let idx = matched_indices[0];
        item_taxes[idx] = add(item_taxes[idx], tax_amount)?;
        return Ok(());
    }
    let mut allocated = Decimal::ZERO;
    let last_pos = matched_indices.len() - 1;
    for (pos, &idx) in matched_indices.iter().enumerate() {
        let share = if pos == last_pos {
            crate::arithmetic::sub(tax_amount, allocated)?
        } else {
            let item_base = if compound {
                add(context.items[idx].amount, item_taxes[idx])?
            } else {
                context.items[idx].amount
            };
            let exact = crate::arithmetic::div(mul(tax_amount, item_base)?, effective_base)?;
            let rounded = round(exact, rounding);
            allocated = add(allocated, rounded)?;
            rounded
        };
        item_taxes[idx] = add(item_taxes[idx], share)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn simple_context(amount: Decimal) -> TaxContext {
        TaxContext {
            items: vec![TaxableItem { amount, category: None, exempt: false }],
            shipping: dec!(0),
        }
    }

    fn usd() -> RoundingPolicy {
        RoundingPolicy::usd()
    }

    // ---- single jurisdiction ----

    #[test]
    fn single_tax_rule() {
        let rules = vec![TaxRule {
            jurisdiction: "CA".into(),
            rate: dec!(0.0725),
            applies_to: TaxAppliesTo::AllItems,
            compound: false,
        }];
        let result = calculate_tax(&rules, &simple_context(dec!(100.00)), &usd());
        assert_eq!(result.tax_lines.len(), 1);
        assert_eq!(result.tax_lines[0].jurisdiction, "CA");
        assert_eq!(result.tax_lines[0].tax_amount, dec!(7.25));
        assert_eq!(result.total_tax, dec!(7.25));
    }

    #[test]
    fn single_tax_high_amount() {
        let rules = vec![TaxRule {
            jurisdiction: "NY".into(),
            rate: dec!(0.08875),
            applies_to: TaxAppliesTo::AllItems,
            compound: false,
        }];
        let result = calculate_tax(&rules, &simple_context(dec!(1599.99)), &usd());
        // 1599.99 * 0.08875 = 141.999...  -> 142.00
        assert_eq!(result.total_tax, dec!(142.00));
    }

    // ---- multiple jurisdictions (non-compound) ----

    #[test]
    fn multiple_non_compound() {
        let rules = vec![
            TaxRule {
                jurisdiction: "State".into(),
                rate: dec!(0.06),
                applies_to: TaxAppliesTo::AllItems,
                compound: false,
            },
            TaxRule {
                jurisdiction: "County".into(),
                rate: dec!(0.01),
                applies_to: TaxAppliesTo::AllItems,
                compound: false,
            },
        ];
        let result = calculate_tax(&rules, &simple_context(dec!(100.00)), &usd());
        assert_eq!(result.tax_lines.len(), 2);
        assert_eq!(result.tax_lines[0].tax_amount, dec!(6.00));
        assert_eq!(result.tax_lines[1].tax_amount, dec!(1.00));
        assert_eq!(result.total_tax, dec!(7.00));
    }

    // ---- compound taxes ----

    #[test]
    fn compound_tax() {
        let rules = vec![
            TaxRule {
                jurisdiction: "GST".into(),
                rate: dec!(0.05),
                applies_to: TaxAppliesTo::AllItems,
                compound: false,
            },
            TaxRule {
                jurisdiction: "QST".into(),
                rate: dec!(0.09975),
                applies_to: TaxAppliesTo::AllItems,
                compound: true,
            },
        ];
        let result = calculate_tax(&rules, &simple_context(dec!(100.00)), &usd());
        // GST: 100 * 0.05 = 5.00
        // QST (compound): (100 + 5) * 0.09975 = 10.47375 -> 10.47
        assert_eq!(result.tax_lines[0].tax_amount, dec!(5.00));
        assert_eq!(result.tax_lines[1].tax_amount, dec!(10.47));
        assert_eq!(result.total_tax, dec!(15.47));
    }

    #[test]
    fn compound_on_compound() {
        let rules = vec![
            TaxRule {
                jurisdiction: "A".into(),
                rate: dec!(0.10),
                applies_to: TaxAppliesTo::AllItems,
                compound: false,
            },
            TaxRule {
                jurisdiction: "B".into(),
                rate: dec!(0.05),
                applies_to: TaxAppliesTo::AllItems,
                compound: true,
            },
            TaxRule {
                jurisdiction: "C".into(),
                rate: dec!(0.02),
                applies_to: TaxAppliesTo::AllItems,
                compound: true,
            },
        ];
        let result = calculate_tax(&rules, &simple_context(dec!(100.00)), &usd());
        // A: 100 * 0.10 = 10.00
        // B: (100 + 10) * 0.05 = 5.50
        // C: (100 + 10 + 5.50) * 0.02 = 2.31
        assert_eq!(result.tax_lines[0].tax_amount, dec!(10.00));
        assert_eq!(result.tax_lines[1].tax_amount, dec!(5.50));
        assert_eq!(result.tax_lines[2].tax_amount, dec!(2.31));
        assert_eq!(result.total_tax, dec!(17.81));
    }

    // ---- exempt items ----

    #[test]
    fn exempt_items_excluded() {
        let ctx = TaxContext {
            items: vec![
                TaxableItem { amount: dec!(50.00), category: None, exempt: false },
                TaxableItem { amount: dec!(30.00), category: None, exempt: true },
            ],
            shipping: dec!(0),
        };
        let rules = vec![TaxRule {
            jurisdiction: "TX".into(),
            rate: dec!(0.0625),
            applies_to: TaxAppliesTo::AllItems,
            compound: false,
        }];
        let result = calculate_tax(&rules, &ctx, &usd());
        // Only $50 is taxable
        assert_eq!(result.tax_lines[0].taxable_amount, dec!(50.00));
        assert_eq!(result.total_tax, dec!(3.13));
    }

    #[test]
    fn all_items_exempt() {
        let ctx = TaxContext {
            items: vec![TaxableItem { amount: dec!(50.00), category: None, exempt: true }],
            shipping: dec!(0),
        };
        let rules = vec![TaxRule {
            jurisdiction: "TX".into(),
            rate: dec!(0.10),
            applies_to: TaxAppliesTo::AllItems,
            compound: false,
        }];
        let result = calculate_tax(&rules, &ctx, &usd());
        assert!(result.tax_lines.is_empty());
        assert_eq!(result.total_tax, Decimal::ZERO);
    }

    // ---- category filtering ----

    #[test]
    fn specific_categories() {
        let ctx = TaxContext {
            items: vec![
                TaxableItem {
                    amount: dec!(100.00),
                    category: Some("electronics".into()),
                    exempt: false,
                },
                TaxableItem {
                    amount: dec!(50.00),
                    category: Some("clothing".into()),
                    exempt: false,
                },
                TaxableItem { amount: dec!(25.00), category: Some("food".into()), exempt: false },
            ],
            shipping: dec!(0),
        };
        let rules = vec![TaxRule {
            jurisdiction: "NY".into(),
            rate: dec!(0.08),
            applies_to: TaxAppliesTo::SpecificCategories(vec![
                "electronics".into(),
                "clothing".into(),
            ]),
            compound: false,
        }];
        let result = calculate_tax(&rules, &ctx, &usd());
        // Only electronics (100) + clothing (50) = 150 taxable
        assert_eq!(result.tax_lines[0].taxable_amount, dec!(150.00));
        assert_eq!(result.total_tax, dec!(12.00));
    }

    #[test]
    fn category_no_match() {
        let ctx = TaxContext {
            items: vec![TaxableItem {
                amount: dec!(100.00),
                category: Some("food".into()),
                exempt: false,
            }],
            shipping: dec!(0),
        };
        let rules = vec![TaxRule {
            jurisdiction: "CA".into(),
            rate: dec!(0.08),
            applies_to: TaxAppliesTo::SpecificCategories(vec!["electronics".into()]),
            compound: false,
        }];
        let result = calculate_tax(&rules, &ctx, &usd());
        assert!(result.tax_lines.is_empty());
    }

    #[test]
    fn category_none_does_not_match() {
        let ctx = TaxContext {
            items: vec![TaxableItem { amount: dec!(100.00), category: None, exempt: false }],
            shipping: dec!(0),
        };
        let rules = vec![TaxRule {
            jurisdiction: "CA".into(),
            rate: dec!(0.08),
            applies_to: TaxAppliesTo::SpecificCategories(vec!["electronics".into()]),
            compound: false,
        }];
        let result = calculate_tax(&rules, &ctx, &usd());
        assert!(result.tax_lines.is_empty());
    }

    // ---- shipping tax ----

    #[test]
    fn shipping_only_tax() {
        let ctx = TaxContext {
            items: vec![TaxableItem { amount: dec!(100.00), category: None, exempt: false }],
            shipping: dec!(10.00),
        };
        let rules = vec![TaxRule {
            jurisdiction: "FL".into(),
            rate: dec!(0.06),
            applies_to: TaxAppliesTo::ShippingOnly,
            compound: false,
        }];
        let result = calculate_tax(&rules, &ctx, &usd());
        assert_eq!(result.tax_lines[0].taxable_amount, dec!(10.00));
        assert_eq!(result.total_tax, dec!(0.60));
    }

    #[test]
    fn shipping_zero() {
        let ctx = TaxContext { items: vec![], shipping: dec!(0) };
        let rules = vec![TaxRule {
            jurisdiction: "FL".into(),
            rate: dec!(0.06),
            applies_to: TaxAppliesTo::ShippingOnly,
            compound: false,
        }];
        let result = calculate_tax(&rules, &ctx, &usd());
        assert!(result.tax_lines.is_empty());
    }

    // ---- mixed rules: items + shipping ----

    #[test]
    fn items_and_shipping_tax() {
        let ctx = TaxContext {
            items: vec![TaxableItem { amount: dec!(200.00), category: None, exempt: false }],
            shipping: dec!(15.00),
        };
        let rules = vec![
            TaxRule {
                jurisdiction: "State-Items".into(),
                rate: dec!(0.07),
                applies_to: TaxAppliesTo::AllItems,
                compound: false,
            },
            TaxRule {
                jurisdiction: "State-Shipping".into(),
                rate: dec!(0.07),
                applies_to: TaxAppliesTo::ShippingOnly,
                compound: false,
            },
        ];
        let result = calculate_tax(&rules, &ctx, &usd());
        // Items: 200 * 0.07 = 14.00
        // Shipping: 15 * 0.07 = 1.05
        assert_eq!(result.tax_lines[0].tax_amount, dec!(14.00));
        assert_eq!(result.tax_lines[1].tax_amount, dec!(1.05));
        assert_eq!(result.total_tax, dec!(15.05));
    }

    // ---- no rules ----

    #[test]
    fn no_rules() {
        let result = calculate_tax(&[], &simple_context(dec!(100.00)), &usd());
        assert!(result.tax_lines.is_empty());
        assert_eq!(result.total_tax, Decimal::ZERO);
    }

    // ---- no items ----

    #[test]
    fn no_items() {
        let ctx = TaxContext { items: vec![], shipping: Decimal::ZERO };
        let rules = vec![TaxRule {
            jurisdiction: "CA".into(),
            rate: dec!(0.08),
            applies_to: TaxAppliesTo::AllItems,
            compound: false,
        }];
        let result = calculate_tax(&rules, &ctx, &usd());
        assert!(result.tax_lines.is_empty());
    }

    // ---- zero rate ----

    #[test]
    fn zero_tax_rate() {
        let rules = vec![TaxRule {
            jurisdiction: "OR".into(),
            rate: Decimal::ZERO,
            applies_to: TaxAppliesTo::AllItems,
            compound: false,
        }];
        let result = calculate_tax(&rules, &simple_context(dec!(100.00)), &usd());
        assert!(result.tax_lines.is_empty());
        assert_eq!(result.total_tax, Decimal::ZERO);
    }

    // ---- rounding ----

    #[test]
    fn tax_rounding_jpy() {
        let rules = vec![TaxRule {
            jurisdiction: "JP".into(),
            rate: dec!(0.10),
            applies_to: TaxAppliesTo::AllItems,
            compound: false,
        }];
        let ctx = simple_context(dec!(999));
        let result = calculate_tax(&rules, &ctx, &RoundingPolicy::jpy());
        // 999 * 0.10 = 99.9 -> rounds to 100
        assert_eq!(result.total_tax, dec!(100));
    }

    #[test]
    fn tax_rounding_bhd() {
        let rules = vec![TaxRule {
            jurisdiction: "BH".into(),
            rate: dec!(0.05),
            applies_to: TaxAppliesTo::AllItems,
            compound: false,
        }];
        let ctx = simple_context(dec!(100.000));
        let result = calculate_tax(&rules, &ctx, &RoundingPolicy::bhd());
        assert_eq!(result.total_tax, dec!(5.000));
    }

    // ---- serde ----

    #[test]
    fn tax_result_serde() {
        let result = TaxResult {
            tax_lines: vec![TaxLine {
                jurisdiction: "CA".into(),
                rate: dec!(0.08),
                taxable_amount: dec!(100.00),
                tax_amount: dec!(8.00),
            }],
            total_tax: dec!(8.00),
        };
        let json = serde_json::to_string(&result).unwrap();
        let parsed: TaxResult = serde_json::from_str(&json).unwrap();
        assert_eq!(result, parsed);
    }

    // ---- exempt + category combined ----

    #[test]
    fn exempt_overrides_category() {
        let ctx = TaxContext {
            items: vec![TaxableItem {
                amount: dec!(100.00),
                category: Some("electronics".into()),
                exempt: true,
            }],
            shipping: dec!(0),
        };
        let rules = vec![TaxRule {
            jurisdiction: "CA".into(),
            rate: dec!(0.08),
            applies_to: TaxAppliesTo::SpecificCategories(vec!["electronics".into()]),
            compound: false,
        }];
        let result = calculate_tax(&rules, &ctx, &usd());
        assert!(result.tax_lines.is_empty());
    }

    // ---- compound with shipping ----

    #[test]
    fn compound_does_not_apply_to_shipping_base() {
        // Compound tax must only compound on previously computed taxes within
        // the same scope, never crossing between shipping and items.
        let ctx = TaxContext {
            items: vec![TaxableItem { amount: dec!(100.00), category: None, exempt: false }],
            shipping: dec!(10.00),
        };
        let rules = vec![
            TaxRule {
                jurisdiction: "Shipping".into(),
                rate: dec!(0.05),
                applies_to: TaxAppliesTo::ShippingOnly,
                compound: false,
            },
            TaxRule {
                jurisdiction: "Items".into(),
                rate: dec!(0.10),
                applies_to: TaxAppliesTo::AllItems,
                compound: true,
            },
        ];
        let result = calculate_tax(&rules, &ctx, &usd());
        // Shipping: 10 * 0.05 = 0.50
        // Items (compound): 100 * 0.10 = 10.00 (shipping tax is NOT included)
        assert_eq!(result.tax_lines[0].tax_amount, dec!(0.50));
        assert_eq!(result.tax_lines[1].taxable_amount, dec!(100.00));
        assert_eq!(result.tax_lines[1].tax_amount, dec!(10.00));
        assert_eq!(result.total_tax, dec!(10.50));
    }

    #[test]
    fn compound_does_not_cross_disjoint_categories_or_items_to_shipping() {
        let ctx = TaxContext {
            items: vec![
                TaxableItem {
                    amount: dec!(100.00),
                    category: Some("alcohol".into()),
                    exempt: false,
                },
                TaxableItem { amount: dec!(50.00), category: Some("food".into()), exempt: false },
            ],
            shipping: dec!(20.00),
        };
        let rules = vec![
            TaxRule {
                jurisdiction: "AlcoholExcise".into(),
                rate: dec!(0.20),
                applies_to: TaxAppliesTo::SpecificCategories(vec!["alcohol".into()]),
                compound: false,
            },
            TaxRule {
                jurisdiction: "FoodCompound".into(),
                rate: dec!(0.10),
                applies_to: TaxAppliesTo::SpecificCategories(vec!["food".into()]),
                compound: true,
            },
            TaxRule {
                jurisdiction: "ShippingCompound".into(),
                rate: dec!(0.05),
                applies_to: TaxAppliesTo::ShippingOnly,
                compound: true,
            },
            TaxRule {
                jurisdiction: "AllItemsCompound".into(),
                rate: dec!(0.10),
                applies_to: TaxAppliesTo::AllItems,
                compound: true,
            },
        ];
        let result = calculate_tax(&rules, &ctx, &usd());
        // AlcoholExcise: 100 * 0.20 = 20.00
        assert_eq!(result.tax_lines[0].taxable_amount, dec!(100.00));
        assert_eq!(result.tax_lines[0].tax_amount, dec!(20.00));
        // FoodCompound: 50 * 0.10 = 5.00 (does NOT include alcohol excise)
        assert_eq!(result.tax_lines[1].taxable_amount, dec!(50.00));
        assert_eq!(result.tax_lines[1].tax_amount, dec!(5.00));
        // ShippingCompound: 20 * 0.05 = 1.00 (does NOT include item taxes)
        assert_eq!(result.tax_lines[2].taxable_amount, dec!(20.00));
        assert_eq!(result.tax_lines[2].tax_amount, dec!(1.00));
        // AllItemsCompound: (150 + 20 + 5) * 0.10 = 17.50 (includes item taxes, not shipping tax)
        assert_eq!(result.tax_lines[3].taxable_amount, dec!(175.00));
        assert_eq!(result.tax_lines[3].tax_amount, dec!(17.50));
        assert_eq!(result.total_tax, dec!(43.50));
    }

    #[test]
    fn invalid_tax_rule_rate_is_rejected() {
        let rules = vec![TaxRule {
            jurisdiction: "BAD".into(),
            rate: dec!(1.50),
            applies_to: TaxAppliesTo::AllItems,
            compound: false,
        }];
        assert_eq!(
            try_calculate_tax(&rules, &simple_context(dec!(100.00)), &usd()).unwrap_err(),
            crate::PricingError::invalid_tax_rate(dec!(1.50))
        );
    }

    #[test]
    fn negative_taxable_amount_is_rejected() {
        let ctx = TaxContext {
            items: vec![TaxableItem { amount: dec!(-5.00), category: None, exempt: false }],
            shipping: Decimal::ZERO,
        };
        assert_eq!(
            try_calculate_tax(&[], &ctx, &usd()).unwrap_err(),
            crate::PricingError::invalid_amount("taxable amount", dec!(-5.00))
        );
    }

    #[test]
    fn negative_shipping_amount_is_rejected() {
        let ctx = TaxContext {
            items: vec![TaxableItem { amount: dec!(5.00), category: None, exempt: false }],
            shipping: dec!(-1.00),
        };
        assert_eq!(
            try_calculate_tax(&[], &ctx, &usd()).unwrap_err(),
            crate::PricingError::invalid_amount("shipping amount", dec!(-1.00))
        );
    }
}
