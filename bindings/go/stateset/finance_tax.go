package stateset

/*
#include <stdlib.h>

typedef void* StateSetHandle;

// General Ledger API
extern char* stateset_ledger_initialize_chart_of_accounts(StateSetHandle handle);
extern char* stateset_ledger_create_account(StateSetHandle handle, const char* input_json);
extern char* stateset_ledger_get_account(StateSetHandle handle, const char* id);
extern char* stateset_ledger_get_account_by_number(StateSetHandle handle, const char* account_number);
extern char* stateset_ledger_update_account(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_ledger_list_accounts(StateSetHandle handle, const char* filter_json);
extern char* stateset_ledger_get_account_hierarchy(StateSetHandle handle);
extern int stateset_ledger_delete_account(StateSetHandle handle, const char* id);
extern char* stateset_ledger_get_account_balance(StateSetHandle handle, const char* account_id, const char* as_of_date);
extern char* stateset_ledger_create_period(StateSetHandle handle, const char* input_json);
extern char* stateset_ledger_get_period(StateSetHandle handle, const char* id);
extern char* stateset_ledger_get_current_period(StateSetHandle handle);
extern char* stateset_ledger_get_period_for_date(StateSetHandle handle, const char* date);
extern char* stateset_ledger_list_periods(StateSetHandle handle, const char* filter_json);
extern char* stateset_ledger_open_period(StateSetHandle handle, const char* id);
extern char* stateset_ledger_close_period(StateSetHandle handle, const char* id, const char* closed_by);
extern char* stateset_ledger_lock_period(StateSetHandle handle, const char* id, const char* locked_by);
extern char* stateset_ledger_reopen_period(StateSetHandle handle, const char* id);
extern char* stateset_ledger_create_journal_entry(StateSetHandle handle, const char* input_json);
extern char* stateset_ledger_get_journal_entry(StateSetHandle handle, const char* id);
extern char* stateset_ledger_get_journal_entry_by_number(StateSetHandle handle, const char* number);
extern char* stateset_ledger_list_journal_entries(StateSetHandle handle, const char* filter_json);
extern char* stateset_ledger_post_journal_entry(StateSetHandle handle, const char* id, const char* posted_by);
extern char* stateset_ledger_void_journal_entry(StateSetHandle handle, const char* id);
extern char* stateset_ledger_reverse_journal_entry(StateSetHandle handle, const char* id, const char* reversal_date);
extern char* stateset_ledger_get_journal_entry_lines(StateSetHandle handle, const char* id);
extern char* stateset_ledger_get_trial_balance(StateSetHandle handle, const char* as_of_date);
extern char* stateset_ledger_get_balance_sheet(StateSetHandle handle, const char* as_of_date);
extern char* stateset_ledger_get_income_statement(StateSetHandle handle, const char* start_date, const char* end_date);

// Tax Engine API
extern char* stateset_tax_calculate(StateSetHandle handle, const char* request_json);
extern char* stateset_tax_calculate_for_item(StateSetHandle handle, const char* unit_price, const char* quantity, const char* category, const char* address_json);
extern char* stateset_tax_get_effective_rate(StateSetHandle handle, const char* address_json, const char* category);
extern char* stateset_tax_create_jurisdiction(StateSetHandle handle, const char* input_json);
extern char* stateset_tax_get_jurisdiction(StateSetHandle handle, const char* id);
extern char* stateset_tax_get_jurisdiction_by_code(StateSetHandle handle, const char* code);
extern char* stateset_tax_list_jurisdictions(StateSetHandle handle, const char* filter_json);
extern char* stateset_tax_create_rate(StateSetHandle handle, const char* input_json);
extern char* stateset_tax_get_rate(StateSetHandle handle, const char* id);
extern char* stateset_tax_list_rates(StateSetHandle handle, const char* filter_json);
extern char* stateset_tax_get_rates_for_address(StateSetHandle handle, const char* address_json, const char* category, const char* date);
extern char* stateset_tax_create_exemption(StateSetHandle handle, const char* input_json);
extern char* stateset_tax_get_exemption(StateSetHandle handle, const char* id);
extern char* stateset_tax_get_customer_exemptions(StateSetHandle handle, const char* customer_id);
extern char* stateset_tax_verify_exemption(StateSetHandle handle, const char* id, int verified);
extern int stateset_tax_customer_is_exempt(StateSetHandle handle, const char* customer_id);
extern int stateset_tax_customer_is_exempt_on(StateSetHandle handle, const char* customer_id, const char* date);
extern char* stateset_tax_get_settings(StateSetHandle handle);
extern char* stateset_tax_update_settings(StateSetHandle handle, const char* input_json);
extern char* stateset_tax_set_enabled(StateSetHandle handle, int enabled);
extern int stateset_tax_is_enabled(StateSetHandle handle);

// Loyalty & Rewards API
extern char* stateset_loyalty_create_program(StateSetHandle handle, const char* input_json);
extern char* stateset_loyalty_get_program(StateSetHandle handle, const char* id);
extern char* stateset_loyalty_list_programs(StateSetHandle handle);
extern char* stateset_loyalty_enroll(StateSetHandle handle, const char* customer_id, const char* program_id);
extern char* stateset_loyalty_get_account(StateSetHandle handle, const char* id);
extern char* stateset_loyalty_get_account_by_customer(StateSetHandle handle, const char* customer_id, const char* program_id);
extern char* stateset_loyalty_list_accounts(StateSetHandle handle, const char* filter_json);
extern char* stateset_loyalty_adjust_points(StateSetHandle handle, const char* input_json);
extern char* stateset_loyalty_get_transactions(StateSetHandle handle, const char* account_id, int limit);
extern char* stateset_loyalty_create_reward(StateSetHandle handle, const char* input_json);
extern char* stateset_loyalty_get_reward(StateSetHandle handle, const char* id);
extern char* stateset_loyalty_list_rewards(StateSetHandle handle, const char* filter_json);
extern int stateset_loyalty_delete_reward(StateSetHandle handle, const char* id);
*/
import "C"

import (
	"encoding/json"
	"unsafe"
)

// =============================================================================
// General Ledger Domain Models (Exact-Decimal Money Strings)
// =============================================================================

// GlAccount represents a General Ledger account in the chart of accounts.
type GlAccount struct {
	ID              string  `json:"id"`
	AccountNumber   string  `json:"account_number"`
	Name            string  `json:"name"`
	Description     *string `json:"description,omitempty"`
	AccountType     string  `json:"account_type"`
	AccountSubType  *string `json:"account_sub_type,omitempty"`
	ParentAccountID *string `json:"parent_account_id,omitempty"`
	IsHeader        bool    `json:"is_header"`
	IsPosting       bool    `json:"is_posting"`
	NormalBalance   string  `json:"normal_balance"`
	Currency        string  `json:"currency"`
	Status          string  `json:"status"`
	CurrentBalance  string  `json:"current_balance"`
	CreatedAt       string  `json:"created_at"`
	UpdatedAt       string  `json:"updated_at"`
}

// CreateGlAccountInput defines parameters for creating a GL account.
type CreateGlAccountInput struct {
	AccountNumber   string `json:"account_number"`
	Name            string `json:"name"`
	Description     string `json:"description,omitempty"`
	AccountType     string `json:"account_type"`
	AccountSubType  string `json:"account_sub_type,omitempty"`
	ParentAccountID string `json:"parent_account_id,omitempty"`
	IsHeader        *bool  `json:"is_header,omitempty"`
	IsPosting       *bool  `json:"is_posting,omitempty"`
	Currency        string `json:"currency,omitempty"`
}

// UpdateGlAccountInput defines fields that can be updated on a GL account.
type UpdateGlAccountInput struct {
	Name            *string `json:"name,omitempty"`
	Description     *string `json:"description,omitempty"`
	ParentAccountID *string `json:"parent_account_id,omitempty"`
	Status          *string `json:"status,omitempty"`
}

// GlPeriod represents an accounting fiscal period.
type GlPeriod struct {
	ID           string  `json:"id"`
	PeriodName   string  `json:"period_name"`
	FiscalYear   int32   `json:"fiscal_year"`
	PeriodNumber int32   `json:"period_number"`
	StartDate    string  `json:"start_date"`
	EndDate      string  `json:"end_date"`
	Status       string  `json:"status"`
	ClosedAt     *string `json:"closed_at,omitempty"`
	ClosedBy     *string `json:"closed_by,omitempty"`
	LockedAt     *string `json:"locked_at,omitempty"`
	LockedBy     *string `json:"locked_by,omitempty"`
	CreatedAt    string  `json:"created_at"`
	UpdatedAt    string  `json:"updated_at"`
}

// CreateGlPeriodInput defines parameters for creating an accounting period.
type CreateGlPeriodInput struct {
	PeriodName   string `json:"period_name"`
	FiscalYear   int32  `json:"fiscal_year"`
	PeriodNumber int32  `json:"period_number"`
	StartDate    string `json:"start_date"`
	EndDate      string `json:"end_date"`
}

// JournalEntryLine represents one debit or credit line on a journal entry.
type JournalEntryLine struct {
	ID             string  `json:"id"`
	JournalEntryID string  `json:"journal_entry_id"`
	LineNumber     int32   `json:"line_number"`
	AccountID      string  `json:"account_id"`
	AccountNumber  *string `json:"account_number,omitempty"`
	AccountName    *string `json:"account_name,omitempty"`
	Description    *string `json:"description,omitempty"`
	DebitAmount    string  `json:"debit_amount"`
	CreditAmount   string  `json:"credit_amount"`
	Currency       string  `json:"currency"`
	ReferenceType  *string `json:"reference_type,omitempty"`
	ReferenceID    *string `json:"reference_id,omitempty"`
	CreatedAt      string  `json:"created_at"`
}

// JournalEntry represents a balanced double-entry accounting journal entry.
type JournalEntry struct {
	ID                 string             `json:"id"`
	EntryNumber        string             `json:"entry_number"`
	EntryDate          string             `json:"entry_date"`
	PeriodID           string             `json:"period_id"`
	EntryType          string             `json:"entry_type"`
	SourceDocumentType *string            `json:"source_document_type,omitempty"`
	SourceDocumentID   *string            `json:"source_document_id,omitempty"`
	Description        string             `json:"description"`
	TotalDebits        string             `json:"total_debits"`
	TotalCredits       string             `json:"total_credits"`
	IsBalanced         bool               `json:"is_balanced"`
	Status             string             `json:"status"`
	PostedAt           *string            `json:"posted_at,omitempty"`
	PostedBy           *string            `json:"posted_by,omitempty"`
	ReversingEntryID   *string            `json:"reversing_entry_id,omitempty"`
	ReversedEntryID    *string            `json:"reversed_entry_id,omitempty"`
	Lines              []JournalEntryLine `json:"lines"`
	CreatedAt          string             `json:"created_at"`
	UpdatedAt          string             `json:"updated_at"`
}

// CreateJournalEntryLineInput defines one exact-decimal debit or credit line.
type CreateJournalEntryLineInput struct {
	AccountID     string `json:"account_id"`
	Description   string `json:"description,omitempty"`
	DebitAmount   string `json:"debit_amount,omitempty"`
	CreditAmount  string `json:"credit_amount,omitempty"`
	ReferenceType string `json:"reference_type,omitempty"`
	ReferenceID   string `json:"reference_id,omitempty"`
}

// CreateJournalEntryInput defines parameters for creating a journal entry.
type CreateJournalEntryInput struct {
	EntryDate          string                        `json:"entry_date"`
	EntryType          string                        `json:"entry_type,omitempty"`
	Description        string                        `json:"description"`
	Lines              []CreateJournalEntryLineInput `json:"lines"`
	SourceDocumentType string                        `json:"source_document_type,omitempty"`
	SourceDocumentID   string                        `json:"source_document_id,omitempty"`
	AutoPost           *bool                         `json:"auto_post,omitempty"`
}

// TrialBalanceLine represents one account row on a Trial Balance report.
type TrialBalanceLine struct {
	AccountID     string `json:"account_id"`
	AccountNumber string `json:"account_number"`
	AccountName   string `json:"account_name"`
	AccountType   string `json:"account_type"`
	DebitBalance  string `json:"debit_balance"`
	CreditBalance string `json:"credit_balance"`
}

// TrialBalance represents an exact-decimal Trial Balance report.
type TrialBalance struct {
	AsOfDate     string             `json:"as_of_date"`
	PeriodID     *string            `json:"period_id,omitempty"`
	TotalDebits  string             `json:"total_debits"`
	TotalCredits string             `json:"total_credits"`
	IsBalanced   bool               `json:"is_balanced"`
	Lines        []TrialBalanceLine `json:"lines"`
}

// BalanceSheetLine represents one line item on a Balance Sheet.
type BalanceSheetLine struct {
	AccountID      string  `json:"account_id"`
	AccountNumber  string  `json:"account_number"`
	AccountName    string  `json:"account_name"`
	AccountSubType *string `json:"account_sub_type,omitempty"`
	Balance        string  `json:"balance"`
	IndentLevel    int32   `json:"indent_level"`
	IsTotal        bool    `json:"is_total"`
}

// BalanceSheet represents an exact-decimal Balance Sheet report.
type BalanceSheet struct {
	AsOfDate         string             `json:"as_of_date"`
	TotalAssets      string             `json:"total_assets"`
	TotalLiabilities string             `json:"total_liabilities"`
	TotalEquity      string             `json:"total_equity"`
	Assets           []BalanceSheetLine `json:"assets"`
	Liabilities      []BalanceSheetLine `json:"liabilities"`
	Equity           []BalanceSheetLine `json:"equity"`
}

// IncomeStatementLine represents one line item on an Income Statement.
type IncomeStatementLine struct {
	AccountID      string  `json:"account_id"`
	AccountNumber  string  `json:"account_number"`
	AccountName    string  `json:"account_name"`
	AccountSubType *string `json:"account_sub_type,omitempty"`
	Amount         string  `json:"amount"`
	IndentLevel    int32   `json:"indent_level"`
	IsTotal        bool    `json:"is_total"`
}

// IncomeStatement represents an exact-decimal Income Statement report.
type IncomeStatement struct {
	PeriodStart   string                `json:"period_start"`
	PeriodEnd     string                `json:"period_end"`
	TotalRevenue  string                `json:"total_revenue"`
	TotalExpenses string                `json:"total_expenses"`
	NetIncome     string                `json:"net_income"`
	RevenueLines  []IncomeStatementLine `json:"revenue_lines"`
	ExpenseLines  []IncomeStatementLine `json:"expense_lines"`
}

// =============================================================================
// Tax Engine Domain Models (Exact-Decimal Money & Rate Strings)
// =============================================================================

// TaxAddress specifies a destination or origin address for tax calculation.
type TaxAddress struct {
	Line1      string `json:"line1,omitempty"`
	Line2      string `json:"line2,omitempty"`
	City       string `json:"city,omitempty"`
	State      string `json:"state,omitempty"`
	PostalCode string `json:"postal_code,omitempty"`
	Country    string `json:"country"`
}

// TaxLineItemInput specifies one exact-decimal line item for tax calculation.
type TaxLineItemInput struct {
	ID             string `json:"id"`
	SKU            string `json:"sku,omitempty"`
	ProductID      string `json:"product_id,omitempty"`
	Quantity       string `json:"quantity"`
	UnitPrice      string `json:"unit_price"`
	DiscountAmount string `json:"discount_amount,omitempty"`
	TaxCategory    string `json:"tax_category,omitempty"`
	TaxCode        string `json:"tax_code,omitempty"`
	Description    string `json:"description,omitempty"`
}

// TaxCalculationRequest defines inputs for calculating exact-decimal taxes.
type TaxCalculationRequest struct {
	LineItems        []TaxLineItemInput `json:"line_items"`
	ShippingAddress  TaxAddress         `json:"shipping_address"`
	BillingAddress   *TaxAddress        `json:"billing_address,omitempty"`
	CustomerID       string             `json:"customer_id,omitempty"`
	ShippingAmount   string             `json:"shipping_amount,omitempty"`
	Currency         string             `json:"currency,omitempty"`
	TransactionDate  string             `json:"transaction_date,omitempty"`
	PricesIncludeTax bool               `json:"prices_include_tax,omitempty"`
}

// TaxBreakdown represents one jurisdiction/tax-type contribution to total tax.
type TaxBreakdown struct {
	JurisdictionID   string `json:"jurisdiction_id"`
	JurisdictionName string `json:"jurisdiction_name"`
	TaxType          string `json:"tax_type"`
	RateName         string `json:"rate_name"`
	Rate             string `json:"rate"`
	TaxableAmount    string `json:"taxable_amount"`
	TaxAmount        string `json:"tax_amount"`
	IsCompound       bool   `json:"is_compound"`
}

// TaxCalculationResult contains the exact-decimal breakdown of calculated tax.
type TaxCalculationResult struct {
	ID                string         `json:"id"`
	TotalTax          string         `json:"total_tax"`
	Subtotal          string         `json:"subtotal"`
	Total             string         `json:"total"`
	ShippingTax       string         `json:"shipping_tax"`
	TaxBreakdown      []TaxBreakdown `json:"tax_breakdown"`
	ExemptionsApplied bool           `json:"exemptions_applied"`
	CalculatedAt      string         `json:"calculated_at"`
	IsEstimate        bool           `json:"is_estimate"`
}

// TaxJurisdiction represents a country, state, county, city, or special tax jurisdiction.
type TaxJurisdiction struct {
	ID          string   `json:"id"`
	ParentID    *string  `json:"parent_id,omitempty"`
	Name        string   `json:"name"`
	Code        string   `json:"code"`
	Level       string   `json:"level"`
	CountryCode string   `json:"country_code"`
	StateCode   *string  `json:"state_code,omitempty"`
	County      *string  `json:"county,omitempty"`
	City        *string  `json:"city,omitempty"`
	PostalCodes []string `json:"postal_codes"`
	Active      bool     `json:"active"`
	CreatedAt   string   `json:"created_at"`
	UpdatedAt   string   `json:"updated_at"`
}

// CreateTaxJurisdictionInput defines parameters for creating a tax jurisdiction.
type CreateTaxJurisdictionInput struct {
	ParentID    string   `json:"parent_id,omitempty"`
	Name        string   `json:"name"`
	Code        string   `json:"code"`
	Level       string   `json:"level"`
	CountryCode string   `json:"country_code"`
	StateCode   string   `json:"state_code,omitempty"`
	County      string   `json:"county,omitempty"`
	City        string   `json:"city,omitempty"`
	PostalCodes []string `json:"postal_codes,omitempty"`
}

// TaxRate represents an exact-decimal tax rate in a jurisdiction.
type TaxRate struct {
	ID              string  `json:"id"`
	JurisdictionID  string  `json:"jurisdiction_id"`
	TaxType         string  `json:"tax_type"`
	ProductCategory string  `json:"product_category"`
	Rate            string  `json:"rate"`
	Name            string  `json:"name"`
	Description     *string `json:"description,omitempty"`
	IsCompound      bool    `json:"is_compound"`
	Priority        int32   `json:"priority"`
	ThresholdMin    *string `json:"threshold_min,omitempty"`
	ThresholdMax    *string `json:"threshold_max,omitempty"`
	FixedAmount     *string `json:"fixed_amount,omitempty"`
	EffectiveFrom   string  `json:"effective_from"`
	EffectiveTo     *string `json:"effective_to,omitempty"`
	Active          bool    `json:"active"`
	CreatedAt       string  `json:"created_at"`
	UpdatedAt       string  `json:"updated_at"`
}

// CreateTaxRateInput defines parameters for creating an exact-decimal tax rate.
type CreateTaxRateInput struct {
	JurisdictionID  string `json:"jurisdiction_id"`
	TaxType         string `json:"tax_type,omitempty"`
	ProductCategory string `json:"product_category,omitempty"`
	Rate            string `json:"rate"`
	Name            string `json:"name"`
	Description     string `json:"description,omitempty"`
	IsCompound      bool   `json:"is_compound,omitempty"`
	Priority        int32  `json:"priority,omitempty"`
	ThresholdMin    string `json:"threshold_min,omitempty"`
	ThresholdMax    string `json:"threshold_max,omitempty"`
	FixedAmount     string `json:"fixed_amount,omitempty"`
	EffectiveFrom   string `json:"effective_from"`
	EffectiveTo     string `json:"effective_to,omitempty"`
}

// TaxExemption represents a customer tax exemption certificate.
type TaxExemption struct {
	ID                string   `json:"id"`
	CustomerID        string   `json:"customer_id"`
	ExemptionType     string   `json:"exemption_type"`
	CertificateNumber *string  `json:"certificate_number,omitempty"`
	IssuingAuthority  *string  `json:"issuing_authority,omitempty"`
	JurisdictionIDs   []string `json:"jurisdiction_ids"`
	ExemptCategories  []string `json:"exempt_categories"`
	EffectiveFrom     string   `json:"effective_from"`
	ExpiresAt         *string  `json:"expires_at,omitempty"`
	Verified          bool     `json:"verified"`
	VerifiedAt        *string  `json:"verified_at,omitempty"`
	Notes             *string  `json:"notes,omitempty"`
	Active            bool     `json:"active"`
	CreatedAt         string   `json:"created_at"`
	UpdatedAt         string   `json:"updated_at"`
}

// CreateTaxExemptionInput defines parameters for creating a tax exemption.
type CreateTaxExemptionInput struct {
	CustomerID        string   `json:"customer_id"`
	ExemptionType     string   `json:"exemption_type"`
	CertificateNumber string   `json:"certificate_number,omitempty"`
	IssuingAuthority  string   `json:"issuing_authority,omitempty"`
	JurisdictionIDs   []string `json:"jurisdiction_ids,omitempty"`
	ExemptCategories  []string `json:"exempt_categories,omitempty"`
	EffectiveFrom     string   `json:"effective_from"`
	ExpiresAt         string   `json:"expires_at,omitempty"`
	Notes             string   `json:"notes,omitempty"`
}

// TaxSettings represents store-level tax configuration.
type TaxSettings struct {
	ID                     string      `json:"id"`
	Enabled                bool        `json:"enabled"`
	CalculationMethod      string      `json:"calculation_method"`
	CompoundMethod         string      `json:"compound_method"`
	TaxShipping            bool        `json:"tax_shipping"`
	TaxHandling            bool        `json:"tax_handling"`
	TaxGiftWrap            bool        `json:"tax_gift_wrap"`
	OriginAddress          *TaxAddress `json:"origin_address,omitempty"`
	DefaultProductCategory string      `json:"default_product_category"`
	RoundingMode           string      `json:"rounding_mode"`
	DecimalPlaces          int32       `json:"decimal_places"`
	ValidateAddresses      bool        `json:"validate_addresses"`
	TaxProvider            *string     `json:"tax_provider,omitempty"`
	CreatedAt              string      `json:"created_at"`
	UpdatedAt              string      `json:"updated_at"`
}

// UpdateTaxSettingsInput defines partial updates to store tax settings.
type UpdateTaxSettingsInput struct {
	Enabled                *bool       `json:"enabled,omitempty"`
	CalculationMethod      *string     `json:"calculation_method,omitempty"`
	CompoundMethod         *string     `json:"compound_method,omitempty"`
	TaxShipping            *bool       `json:"tax_shipping,omitempty"`
	TaxHandling            *bool       `json:"tax_handling,omitempty"`
	TaxGiftWrap            *bool       `json:"tax_gift_wrap,omitempty"`
	OriginAddress          *TaxAddress `json:"origin_address,omitempty"`
	DefaultProductCategory *string     `json:"default_product_category,omitempty"`
	RoundingMode           *string     `json:"rounding_mode,omitempty"`
	DecimalPlaces          *int32      `json:"decimal_places,omitempty"`
	ValidateAddresses      *bool       `json:"validate_addresses,omitempty"`
	TaxProvider            *string     `json:"tax_provider,omitempty"`
}

// =============================================================================
// Loyalty & Rewards Domain Models
// =============================================================================

// LoyaltyTier defines a tier threshold and earning multiplier within a program.
type LoyaltyTier struct {
	Name       string   `json:"name"`
	MinPoints  uint64   `json:"min_points"`
	Multiplier float64  `json:"multiplier"`
	Perks      []string `json:"perks"`
}

// LoyaltyProgram represents a loyalty points program.
type LoyaltyProgram struct {
	ID              string        `json:"id"`
	Name            string        `json:"name"`
	Description     *string       `json:"description,omitempty"`
	PointsPerDollar uint32        `json:"points_per_dollar"`
	Tiers           []LoyaltyTier `json:"tiers"`
	Status          string        `json:"status"`
	CreatedAt       string        `json:"created_at"`
	UpdatedAt       string        `json:"updated_at"`
}

// CreateLoyaltyProgramInput defines parameters for creating a loyalty program.
type CreateLoyaltyProgramInput struct {
	Name            string        `json:"name"`
	Description     string        `json:"description,omitempty"`
	PointsPerDollar uint32        `json:"points_per_dollar"`
	Tiers           []LoyaltyTier `json:"tiers,omitempty"`
}

// LoyaltyAccount represents an enrolled customer's points balance and tier.
type LoyaltyAccount struct {
	ID             string `json:"id"`
	CustomerID     string `json:"customer_id"`
	ProgramID      string `json:"program_id"`
	PointsBalance  int64  `json:"points_balance"`
	LifetimePoints uint64 `json:"lifetime_points"`
	Tier           string `json:"tier"`
	CreatedAt      string `json:"created_at"`
	UpdatedAt      string `json:"updated_at"`
}

// LoyaltyTransaction represents a points earn, redeem, or adjustment record.
type LoyaltyTransaction struct {
	ID              string  `json:"id"`
	AccountID       string  `json:"account_id"`
	Points          int64   `json:"points"`
	TransactionType string  `json:"transaction_type"`
	ReferenceID     *string `json:"reference_id,omitempty"`
	Description     *string `json:"description,omitempty"`
	CreatedAt       string  `json:"created_at"`
}

// AdjustPointsInput defines parameters for adjusting loyalty points.
type AdjustPointsInput struct {
	AccountID       string `json:"account_id"`
	Points          int64  `json:"points"`
	TransactionType string `json:"transaction_type"`
	ReferenceID     string `json:"reference_id,omitempty"`
	Description     string `json:"description,omitempty"`
}

// Reward represents a redeemable reward catalog item with exact-decimal value.
type Reward struct {
	ID          string  `json:"id"`
	ProgramID   string  `json:"program_id"`
	Name        string  `json:"name"`
	Description *string `json:"description,omitempty"`
	PointsCost  uint64  `json:"points_cost"`
	RewardType  string  `json:"reward_type"`
	Value       *string `json:"value,omitempty"`
	IsActive    bool    `json:"is_active"`
	CreatedAt   string  `json:"created_at"`
	UpdatedAt   string  `json:"updated_at"`
}

// CreateRewardInput defines parameters for creating a catalog reward.
type CreateRewardInput struct {
	ProgramID   string `json:"program_id"`
	Name        string `json:"name"`
	Description string `json:"description,omitempty"`
	PointsCost  uint64 `json:"points_cost"`
	RewardType  string `json:"reward_type"`
	Value       string `json:"value,omitempty"`
}

// =============================================================================
// GeneralLedgerAPI
// =============================================================================

// GeneralLedgerAPI provides exact-decimal double-entry accounting operations.
type GeneralLedgerAPI struct {
	commerce *Commerce
}

// InitializeChartOfAccounts creates the default standard chart of accounts.
func (api *GeneralLedgerAPI) InitializeChartOfAccounts() ([]GlAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	return parseStorefrontJSONArray[GlAccount](
		C.stateset_ledger_initialize_chart_of_accounts(api.commerce.handle),
	)
}

// CreateAccount creates a new GL account.
func (api *GeneralLedgerAPI) CreateAccount(input CreateGlAccountInput) (*GlAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[GlAccount](C.stateset_ledger_create_account(api.commerce.handle, cJSON))
}

// GetAccount fetches a GL account by ID (returns nil, nil if not found).
func (api *GeneralLedgerAPI) GetAccount(id string) (*GlAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[GlAccount](C.stateset_ledger_get_account(api.commerce.handle, cID))
}

// GetAccountByNumber fetches a GL account by account number (returns nil, nil if not found).
func (api *GeneralLedgerAPI) GetAccountByNumber(accountNumber string) (*GlAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cNum := C.CString(accountNumber)
	defer C.free(unsafe.Pointer(cNum))
	return parseOptionalStorefrontJSON[GlAccount](
		C.stateset_ledger_get_account_by_number(api.commerce.handle, cNum),
	)
}

// UpdateAccount updates mutable fields on a GL account.
func (api *GeneralLedgerAPI) UpdateAccount(id string, input UpdateGlAccountInput) (*GlAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[GlAccount](
		C.stateset_ledger_update_account(api.commerce.handle, cID, cJSON),
	)
}

// ListAccounts lists GL accounts matching an optional filter map.
func (api *GeneralLedgerAPI) ListAccounts(filter map[string]any) ([]GlAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[GlAccount](
		C.stateset_ledger_list_accounts(api.commerce.handle, cFilter),
	)
}

// GetAccountHierarchy returns all accounts ordered in chart-of-accounts hierarchy.
func (api *GeneralLedgerAPI) GetAccountHierarchy() ([]GlAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	return parseStorefrontJSONArray[GlAccount](
		C.stateset_ledger_get_account_hierarchy(api.commerce.handle),
	)
}

// DeleteAccount deletes an unused GL account.
func (api *GeneralLedgerAPI) DeleteAccount(id string) error {
	if api.commerce.handle == nil {
		return ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	if C.stateset_ledger_delete_account(api.commerce.handle, cID) != 0 {
		return lastKernelError()
	}
	return nil
}

// GetAccountBalance returns an account's exact-decimal balance string as of an optional YYYY-MM-DD date.
func (api *GeneralLedgerAPI) GetAccountBalance(accountID string, asOfDate string) (*string, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(accountID)
	defer C.free(unsafe.Pointer(cID))
	cDate := C.CString(asOfDate)
	defer C.free(unsafe.Pointer(cDate))
	return parseOptionalStorefrontJSON[string](
		C.stateset_ledger_get_account_balance(api.commerce.handle, cID, cDate),
	)
}

// CreatePeriod creates a new accounting period.
func (api *GeneralLedgerAPI) CreatePeriod(input CreateGlPeriodInput) (*GlPeriod, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[GlPeriod](C.stateset_ledger_create_period(api.commerce.handle, cJSON))
}

// GetPeriod fetches a GL period by ID.
func (api *GeneralLedgerAPI) GetPeriod(id string) (*GlPeriod, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[GlPeriod](C.stateset_ledger_get_period(api.commerce.handle, cID))
}

// GetCurrentPeriod fetches the currently open GL period.
func (api *GeneralLedgerAPI) GetCurrentPeriod() (*GlPeriod, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	return parseOptionalStorefrontJSON[GlPeriod](
		C.stateset_ledger_get_current_period(api.commerce.handle),
	)
}

// GetPeriodForDate fetches the GL period covering a YYYY-MM-DD date.
func (api *GeneralLedgerAPI) GetPeriodForDate(date string) (*GlPeriod, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cDate := C.CString(date)
	defer C.free(unsafe.Pointer(cDate))
	return parseOptionalStorefrontJSON[GlPeriod](
		C.stateset_ledger_get_period_for_date(api.commerce.handle, cDate),
	)
}

// ListPeriods lists GL periods matching an optional filter map.
func (api *GeneralLedgerAPI) ListPeriods(filter map[string]any) ([]GlPeriod, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[GlPeriod](
		C.stateset_ledger_list_periods(api.commerce.handle, cFilter),
	)
}

// OpenPeriod opens a future accounting period.
func (api *GeneralLedgerAPI) OpenPeriod(id string) (*GlPeriod, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[GlPeriod](C.stateset_ledger_open_period(api.commerce.handle, cID))
}

// ClosePeriod closes an open accounting period.
func (api *GeneralLedgerAPI) ClosePeriod(id string, closedBy string) (*GlPeriod, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	cBy := C.CString(closedBy)
	defer C.free(unsafe.Pointer(cBy))
	return parseStorefrontJSON[GlPeriod](C.stateset_ledger_close_period(api.commerce.handle, cID, cBy))
}

// LockPeriod permanently locks a closed accounting period.
func (api *GeneralLedgerAPI) LockPeriod(id string, lockedBy string) (*GlPeriod, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	cBy := C.CString(lockedBy)
	defer C.free(unsafe.Pointer(cBy))
	return parseStorefrontJSON[GlPeriod](C.stateset_ledger_lock_period(api.commerce.handle, cID, cBy))
}

// ReopenPeriod reopens a closed (unlocked) accounting period.
func (api *GeneralLedgerAPI) ReopenPeriod(id string) (*GlPeriod, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[GlPeriod](C.stateset_ledger_reopen_period(api.commerce.handle, cID))
}

// CreateJournalEntry creates a balanced double-entry journal entry.
func (api *GeneralLedgerAPI) CreateJournalEntry(input CreateJournalEntryInput) (*JournalEntry, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[JournalEntry](
		C.stateset_ledger_create_journal_entry(api.commerce.handle, cJSON),
	)
}

// GetJournalEntry fetches a journal entry by ID.
func (api *GeneralLedgerAPI) GetJournalEntry(id string) (*JournalEntry, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[JournalEntry](
		C.stateset_ledger_get_journal_entry(api.commerce.handle, cID),
	)
}

// GetJournalEntryByNumber fetches a journal entry by entry number.
func (api *GeneralLedgerAPI) GetJournalEntryByNumber(number string) (*JournalEntry, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cNum := C.CString(number)
	defer C.free(unsafe.Pointer(cNum))
	return parseOptionalStorefrontJSON[JournalEntry](
		C.stateset_ledger_get_journal_entry_by_number(api.commerce.handle, cNum),
	)
}

// ListJournalEntries lists journal entries matching an optional filter map.
func (api *GeneralLedgerAPI) ListJournalEntries(filter map[string]any) ([]JournalEntry, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[JournalEntry](
		C.stateset_ledger_list_journal_entries(api.commerce.handle, cFilter),
	)
}

// PostJournalEntry posts a draft journal entry to the general ledger.
func (api *GeneralLedgerAPI) PostJournalEntry(id string, postedBy string) (*JournalEntry, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	cBy := C.CString(postedBy)
	defer C.free(unsafe.Pointer(cBy))
	return parseStorefrontJSON[JournalEntry](
		C.stateset_ledger_post_journal_entry(api.commerce.handle, cID, cBy),
	)
}

// VoidJournalEntry voids a journal entry.
func (api *GeneralLedgerAPI) VoidJournalEntry(id string) (*JournalEntry, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[JournalEntry](
		C.stateset_ledger_void_journal_entry(api.commerce.handle, cID),
	)
}

// ReverseJournalEntry creates an offsetting reversing entry on a YYYY-MM-DD date.
func (api *GeneralLedgerAPI) ReverseJournalEntry(id string, reversalDate string) (*JournalEntry, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	cDate := C.CString(reversalDate)
	defer C.free(unsafe.Pointer(cDate))
	return parseStorefrontJSON[JournalEntry](
		C.stateset_ledger_reverse_journal_entry(api.commerce.handle, cID, cDate),
	)
}

// GetJournalEntryLines returns all lines belonging to a journal entry.
func (api *GeneralLedgerAPI) GetJournalEntryLines(entryID string) ([]JournalEntryLine, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(entryID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[JournalEntryLine](
		C.stateset_ledger_get_journal_entry_lines(api.commerce.handle, cID),
	)
}

// GetTrialBalance generates an exact-decimal Trial Balance as of a YYYY-MM-DD date.
func (api *GeneralLedgerAPI) GetTrialBalance(asOfDate string) (*TrialBalance, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cDate := C.CString(asOfDate)
	defer C.free(unsafe.Pointer(cDate))
	return parseStorefrontJSON[TrialBalance](
		C.stateset_ledger_get_trial_balance(api.commerce.handle, cDate),
	)
}

// GetBalanceSheet generates an exact-decimal Balance Sheet as of a YYYY-MM-DD date.
func (api *GeneralLedgerAPI) GetBalanceSheet(asOfDate string) (*BalanceSheet, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cDate := C.CString(asOfDate)
	defer C.free(unsafe.Pointer(cDate))
	return parseStorefrontJSON[BalanceSheet](
		C.stateset_ledger_get_balance_sheet(api.commerce.handle, cDate),
	)
}

// GetIncomeStatement generates an exact-decimal Income Statement for a YYYY-MM-DD date range.
func (api *GeneralLedgerAPI) GetIncomeStatement(startDate string, endDate string) (*IncomeStatement, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cStart := C.CString(startDate)
	defer C.free(unsafe.Pointer(cStart))
	cEnd := C.CString(endDate)
	defer C.free(unsafe.Pointer(cEnd))
	return parseStorefrontJSON[IncomeStatement](
		C.stateset_ledger_get_income_statement(api.commerce.handle, cStart, cEnd),
	)
}

// =============================================================================
// TaxAPI
// =============================================================================

// TaxAPI provides multi-jurisdiction exact-decimal tax calculation and management.
type TaxAPI struct {
	commerce *Commerce
}

// Calculate computes exact-decimal taxes for a line-item basket and destination address.
func (api *TaxAPI) Calculate(request TaxCalculationRequest) (*TaxCalculationResult, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(request)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[TaxCalculationResult](
		C.stateset_tax_calculate(api.commerce.handle, cJSON),
	)
}

// CalculateForItem computes the exact-decimal tax string for a single line item.
func (api *TaxAPI) CalculateForItem(
	unitPrice string,
	quantity string,
	category string,
	address TaxAddress,
) (string, error) {
	if api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	addrBytes, err := json.Marshal(address)
	if err != nil {
		return "", err
	}
	cPrice := C.CString(unitPrice)
	defer C.free(unsafe.Pointer(cPrice))
	cQty := C.CString(quantity)
	defer C.free(unsafe.Pointer(cQty))
	cCat := C.CString(category)
	defer C.free(unsafe.Pointer(cCat))
	cAddr := C.CString(string(addrBytes))
	defer C.free(unsafe.Pointer(cAddr))
	val, err := parseStorefrontJSON[string](
		C.stateset_tax_calculate_for_item(api.commerce.handle, cPrice, cQty, cCat, cAddr),
	)
	if err != nil {
		return "", err
	}
	return *val, nil
}

// GetEffectiveRate returns the exact-decimal combined tax rate for an address and category.
func (api *TaxAPI) GetEffectiveRate(address TaxAddress, category string) (string, error) {
	if api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	addrBytes, err := json.Marshal(address)
	if err != nil {
		return "", err
	}
	cAddr := C.CString(string(addrBytes))
	defer C.free(unsafe.Pointer(cAddr))
	cCat := C.CString(category)
	defer C.free(unsafe.Pointer(cCat))
	val, err := parseStorefrontJSON[string](
		C.stateset_tax_get_effective_rate(api.commerce.handle, cAddr, cCat),
	)
	if err != nil {
		return "", err
	}
	return *val, nil
}

// CreateJurisdiction creates a new tax jurisdiction.
func (api *TaxAPI) CreateJurisdiction(input CreateTaxJurisdictionInput) (*TaxJurisdiction, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[TaxJurisdiction](
		C.stateset_tax_create_jurisdiction(api.commerce.handle, cJSON),
	)
}

// GetJurisdiction fetches a tax jurisdiction by ID.
func (api *TaxAPI) GetJurisdiction(id string) (*TaxJurisdiction, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[TaxJurisdiction](
		C.stateset_tax_get_jurisdiction(api.commerce.handle, cID),
	)
}

// GetJurisdictionByCode fetches a tax jurisdiction by code (e.g. "US-CA").
func (api *TaxAPI) GetJurisdictionByCode(code string) (*TaxJurisdiction, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cCode := C.CString(code)
	defer C.free(unsafe.Pointer(cCode))
	return parseOptionalStorefrontJSON[TaxJurisdiction](
		C.stateset_tax_get_jurisdiction_by_code(api.commerce.handle, cCode),
	)
}

// ListJurisdictions lists tax jurisdictions matching an optional filter map.
func (api *TaxAPI) ListJurisdictions(filter map[string]any) ([]TaxJurisdiction, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[TaxJurisdiction](
		C.stateset_tax_list_jurisdictions(api.commerce.handle, cFilter),
	)
}

// CreateRate creates an exact-decimal tax rate for a jurisdiction.
func (api *TaxAPI) CreateRate(input CreateTaxRateInput) (*TaxRate, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[TaxRate](C.stateset_tax_create_rate(api.commerce.handle, cJSON))
}

// GetRate fetches a tax rate by ID.
func (api *TaxAPI) GetRate(id string) (*TaxRate, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[TaxRate](C.stateset_tax_get_rate(api.commerce.handle, cID))
}

// ListRates lists tax rates matching an optional filter map.
func (api *TaxAPI) ListRates(filter map[string]any) ([]TaxRate, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[TaxRate](C.stateset_tax_list_rates(api.commerce.handle, cFilter))
}

// CreateExemption creates an unverified customer tax exemption certificate.
func (api *TaxAPI) CreateExemption(input CreateTaxExemptionInput) (*TaxExemption, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[TaxExemption](
		C.stateset_tax_create_exemption(api.commerce.handle, cJSON),
	)
}

// GetExemption fetches a tax exemption by ID.
func (api *TaxAPI) GetExemption(id string) (*TaxExemption, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[TaxExemption](
		C.stateset_tax_get_exemption(api.commerce.handle, cID),
	)
}

// GetCustomerExemptions lists all active tax exemptions for a customer.
func (api *TaxAPI) GetCustomerExemptions(customerID string) ([]TaxExemption, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(customerID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[TaxExemption](
		C.stateset_tax_get_customer_exemptions(api.commerce.handle, cID),
	)
}

// VerifyExemption marks a tax exemption as verified or revokes verification.
func (api *TaxAPI) VerifyExemption(id string, verified bool) (*TaxExemption, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	flag := C.int(0)
	if verified {
		flag = 1
	}
	return parseStorefrontJSON[TaxExemption](
		C.stateset_tax_verify_exemption(api.commerce.handle, cID, flag),
	)
}

// CustomerIsExempt reports whether a customer currently has a verified effective exemption.
func (api *TaxAPI) CustomerIsExempt(customerID string) (bool, error) {
	if api.commerce.handle == nil {
		return false, ErrNullHandle
	}
	cID := C.CString(customerID)
	defer C.free(unsafe.Pointer(cID))
	rc := C.stateset_tax_customer_is_exempt(api.commerce.handle, cID)
	if rc < 0 {
		return false, lastKernelError()
	}
	return rc != 0, nil
}

// CustomerIsExemptOn reports whether a customer has a verified tax exemption effective on date (YYYY-MM-DD).
func (api *TaxAPI) CustomerIsExemptOn(customerID, date string) (bool, error) {
	if api.commerce.handle == nil {
		return false, ErrNullHandle
	}
	cID := C.CString(customerID)
	cDate := C.CString(date)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cDate))
	rc := C.stateset_tax_customer_is_exempt_on(api.commerce.handle, cID, cDate)
	if rc < 0 {
		return false, lastKernelError()
	}
	return rc != 0, nil
}

// GetRatesForAddress returns all applicable tax rates for an address, product category, and effective date (YYYY-MM-DD).
func (api *TaxAPI) GetRatesForAddress(address TaxAddress, category, date string) ([]TaxRate, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	addrBytes, err := json.Marshal(address)
	if err != nil {
		return nil, err
	}
	cAddr := C.CString(string(addrBytes))
	cCat := C.CString(category)
	cDate := C.CString(date)
	defer C.free(unsafe.Pointer(cAddr))
	defer C.free(unsafe.Pointer(cCat))
	defer C.free(unsafe.Pointer(cDate))
	return parseStorefrontJSONArray[TaxRate](
		C.stateset_tax_get_rates_for_address(api.commerce.handle, cAddr, cCat, cDate),
	)
}

// GetSettings returns store tax configuration.
func (api *TaxAPI) GetSettings() (*TaxSettings, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	return parseStorefrontJSON[TaxSettings](C.stateset_tax_get_settings(api.commerce.handle))
}

// UpdateSettings updates store tax configuration.
func (api *TaxAPI) UpdateSettings(input UpdateTaxSettingsInput) (*TaxSettings, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[TaxSettings](
		C.stateset_tax_update_settings(api.commerce.handle, cJSON),
	)
}

// SetEnabled enables or disables tax calculation for the store.
func (api *TaxAPI) SetEnabled(enabled bool) (*TaxSettings, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	flag := C.int(0)
	if enabled {
		flag = 1
	}
	return parseStorefrontJSON[TaxSettings](C.stateset_tax_set_enabled(api.commerce.handle, flag))
}

// IsEnabled reports whether tax calculation is currently enabled.
func (api *TaxAPI) IsEnabled() (bool, error) {
	if api.commerce.handle == nil {
		return false, ErrNullHandle
	}
	rc := C.stateset_tax_is_enabled(api.commerce.handle)
	if rc < 0 {
		return false, lastKernelError()
	}
	return rc != 0, nil
}

// =============================================================================
// LoyaltyAPI
// =============================================================================

// LoyaltyAPI provides loyalty programs, enrollment, points transactions, and rewards.
type LoyaltyAPI struct {
	commerce *Commerce
}

// CreateProgram creates a new loyalty program.
func (api *LoyaltyAPI) CreateProgram(input CreateLoyaltyProgramInput) (*LoyaltyProgram, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[LoyaltyProgram](
		C.stateset_loyalty_create_program(api.commerce.handle, cJSON),
	)
}

// GetProgram fetches a loyalty program by ID.
func (api *LoyaltyAPI) GetProgram(id string) (*LoyaltyProgram, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[LoyaltyProgram](
		C.stateset_loyalty_get_program(api.commerce.handle, cID),
	)
}

// ListPrograms lists all loyalty programs.
func (api *LoyaltyAPI) ListPrograms() ([]LoyaltyProgram, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	return parseStorefrontJSONArray[LoyaltyProgram](
		C.stateset_loyalty_list_programs(api.commerce.handle),
	)
}

// Enroll enrolls a customer in a loyalty program.
func (api *LoyaltyAPI) Enroll(customerID string, programID string) (*LoyaltyAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cCust := C.CString(customerID)
	defer C.free(unsafe.Pointer(cCust))
	cProg := C.CString(programID)
	defer C.free(unsafe.Pointer(cProg))
	return parseStorefrontJSON[LoyaltyAccount](
		C.stateset_loyalty_enroll(api.commerce.handle, cCust, cProg),
	)
}

// GetAccount fetches a loyalty account by ID.
func (api *LoyaltyAPI) GetAccount(id string) (*LoyaltyAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[LoyaltyAccount](
		C.stateset_loyalty_get_account(api.commerce.handle, cID),
	)
}

// GetAccountByCustomer fetches a customer's loyalty account for a specific program.
func (api *LoyaltyAPI) GetAccountByCustomer(customerID string, programID string) (*LoyaltyAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cCust := C.CString(customerID)
	defer C.free(unsafe.Pointer(cCust))
	cProg := C.CString(programID)
	defer C.free(unsafe.Pointer(cProg))
	return parseOptionalStorefrontJSON[LoyaltyAccount](
		C.stateset_loyalty_get_account_by_customer(api.commerce.handle, cCust, cProg),
	)
}

// ListAccounts lists loyalty accounts matching an optional filter map.
func (api *LoyaltyAPI) ListAccounts(filter map[string]any) ([]LoyaltyAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[LoyaltyAccount](
		C.stateset_loyalty_list_accounts(api.commerce.handle, cFilter),
	)
}

// AdjustPoints earns, redeems, or adjusts points on a loyalty account.
func (api *LoyaltyAPI) AdjustPoints(input AdjustPointsInput) (*LoyaltyTransaction, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[LoyaltyTransaction](
		C.stateset_loyalty_adjust_points(api.commerce.handle, cJSON),
	)
}

// GetTransactions lists recent points transactions for a loyalty account.
func (api *LoyaltyAPI) GetTransactions(accountID string, limit int) ([]LoyaltyTransaction, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(accountID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[LoyaltyTransaction](
		C.stateset_loyalty_get_transactions(api.commerce.handle, cID, C.int(limit)),
	)
}

// CreateReward adds a redeemable reward to a program's catalog.
func (api *LoyaltyAPI) CreateReward(input CreateRewardInput) (*Reward, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Reward](
		C.stateset_loyalty_create_reward(api.commerce.handle, cJSON),
	)
}

// GetReward fetches a catalog reward by ID.
func (api *LoyaltyAPI) GetReward(id string) (*Reward, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[Reward](
		C.stateset_loyalty_get_reward(api.commerce.handle, cID),
	)
}

// ListRewards lists catalog rewards matching an optional filter map.
func (api *LoyaltyAPI) ListRewards(filter map[string]any) ([]Reward, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[Reward](
		C.stateset_loyalty_list_rewards(api.commerce.handle, cFilter),
	)
}

// DeleteReward removes a reward from the catalog.
func (api *LoyaltyAPI) DeleteReward(id string) error {
	if api.commerce.handle == nil {
		return ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	if C.stateset_loyalty_delete_reward(api.commerce.handle, cID) != 0 {
		return lastKernelError()
	}
	return nil
}
