//! Statement-level row classification using only evidence present in the CSV itself.
//!
//! Comparing rows against other files or against the book (transfers across accounts, duplicates,
//! category suggestions) belongs in PR 2.

use serde::Deserialize;
use serde::Serialize;

use crate::model::Money;

/// What the statement itself says a row is, based solely on the CSV layout's own evidence.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StatementKind {
    Purchase,
    Refund,
    CardPayment,
    Transfer,
    Deposit,
    Check,
    #[default]
    Unknown,
}

impl StatementKind {
    pub(crate) fn is_unknown(&self) -> bool {
        matches!(self, StatementKind::Unknown)
    }
}

/// Classifies a Chase credit-card row from its `Type` column and normalized amount.
///
/// Refunds (`Type = Return`) have not been verified against a real download yet, so any raw
/// positive amount (`amount < 0` in Money's internal sign) that is not a `Payment` is treated
/// as a refund.
pub(crate) fn classify_chase_credit(type_cell: &str, amount: Money) -> StatementKind {
    match type_cell.trim().to_ascii_lowercase().as_str() {
        "payment" => StatementKind::CardPayment,
        "return" | "refund" => StatementKind::Refund,
        _ if amount.is_negative() => StatementKind::Refund,
        "sale" | "fee" | "adjustment" => StatementKind::Purchase,
        _ if amount.is_positive() => StatementKind::Purchase,
        _ => StatementKind::Unknown,
    }
}

/// Classifies a Chase checking row from `Details`, `Type`, and known card-payment descriptions.
pub(crate) fn classify_chase_checking(details_cell: &str, type_cell: &str, desc_raw: &str) -> StatementKind {
    let details = details_cell.trim().to_ascii_uppercase();
    let tx_type = type_cell.trim().to_ascii_uppercase();
    let desc = collapsed_upper(desc_raw);

    if desc.starts_with("PAYMENT TO CHASE CARD ENDING IN") || desc.contains("AMERICAN EXPRESS ACH PMT") {
        return StatementKind::CardPayment;
    }
    if tx_type == "ACCT_XFER" || is_explicit_transfer(&desc) {
        return StatementKind::Transfer;
    }
    if details == "CHECK" || tx_type == "CHECK_PAID" {
        return StatementKind::Check;
    }
    if details == "CREDIT"
        || details == "DSLIP"
        || matches!(tx_type.as_str(), "ACH_CREDIT" | "MISC_CREDIT" | "CHECK_DEPOSIT" | "ATM_CREDIT")
    {
        return StatementKind::Deposit;
    }
    if matches!(tx_type.as_str(), "DEBIT_CARD" | "POS_DEBIT") {
        return StatementKind::Purchase;
    }
    StatementKind::Unknown
}

/// Classifies an American Express row from its description and normalized amount.
pub(crate) fn classify_amex(desc_raw: &str, amount: Money) -> StatementKind {
    if amount.is_positive() {
        return StatementKind::Purchase;
    }
    if amount.is_negative() {
        let desc = collapsed_upper(desc_raw);
        if is_amex_payment(&desc) {
            return StatementKind::CardPayment;
        }
        return StatementKind::Refund;
    }
    StatementKind::Unknown
}

/// Classifies a row from an unfamiliar mapped layout using only unambiguous description evidence.
pub(crate) fn classify_mapped(desc_raw: &str) -> StatementKind {
    let desc = collapsed_upper(desc_raw);
    if is_thank_you_payment(&desc)
        || desc.starts_with("PAYMENT TO CHASE CARD ENDING IN")
        || desc.contains("AMERICAN EXPRESS ACH PMT")
    {
        return StatementKind::CardPayment;
    }
    if is_explicit_transfer(&desc) {
        return StatementKind::Transfer;
    }
    StatementKind::Unknown
}

/// True for payment descriptions that unambiguously identify a card payment on any layout
/// (used both for mapped-layout classification and for Amex row evidence during layout detection).
pub(crate) fn is_unambiguous_card_payment(desc_raw: &str) -> bool {
    is_thank_you_payment(&collapsed_upper(desc_raw))
}

fn is_thank_you_payment(desc_upper: &str) -> bool {
    desc_upper.ends_with("PAYMENT - THANK YOU")
        || desc_upper.ends_with("PAYMENT-THANK YOU")
        || desc_upper.ends_with("PAYMENT THANK YOU")
        || desc_upper == "PAYMENT THANK YOU"
        || desc_upper.starts_with("PAYMENT THANK YOU-")
}

fn is_amex_payment(desc_upper: &str) -> bool {
    is_thank_you_payment(desc_upper)
        || desc_upper.starts_with("MOBILE PAYMENT")
        || desc_upper.starts_with("ONLINE PAYMENT")
        || desc_upper.starts_with("AUTOPAY PAYMENT")
        || desc_upper.starts_with("AUTO PAY PAYMENT")
}

fn is_explicit_transfer(desc_upper: &str) -> bool {
    desc_upper.starts_with("TRANSFER TO ")
        || desc_upper.starts_with("TRANSFER FROM ")
        || desc_upper.starts_with("ONLINE TRANSFER TO ")
        || desc_upper.starts_with("ONLINE TRANSFER FROM ")
}

fn collapsed_upper(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_ascii_uppercase()
}
