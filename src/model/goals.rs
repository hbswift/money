//! Goals (B6): named fixed targets against the sum of chosen asset accounts. The arithmetic is
//! filled in with the Goals view.

use serde::{Deserialize, Serialize};

use super::{AccountId, GoalId, Money};

/// One goal: a fixed target in the book's units, an optional month, the assets that count.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Goal {
    pub id: GoalId,
    pub name: String,
    pub target: Money,
    /// The target month (year, month).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<(i32, u32)>,
    pub accounts: Vec<AccountId>,
}
