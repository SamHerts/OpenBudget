use serde::{Deserialize, Serialize};

/// Extensible capability descriptors for ingestion & future automated bank/brokerage sync
/// providers (e.g., SimpleFIN Bridge, Plaid, Teller) backed by the ledger's external ID columns.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderCapability {
    pub id: String,
    pub name: String,
    pub status: String, // "active", "ready_for_extension"
    pub description: String,
    pub requires_bank_login: bool,
}

pub fn list_providers() -> Vec<ProviderCapability> {
    vec![
        ProviderCapability {
            id: "file_import".to_string(),
            name: "Deterministic File & Drop-Folder Import".to_string(),
            status: "active".to_string(),
            description: "Local CSV, OFX/QFX, and PDF statements, bills, and paystubs via Web Upload or Synology /data/inbox watched folder.".to_string(),
            requires_bank_login: false,
        },
        ProviderCapability {
            id: "simplefin".to_string(),
            name: "SimpleFIN Bridge (Future Bank Sync)".to_string(),
            status: "ready_for_extension".to_string(),
            description: "Account and transaction tables already include provider_type, external_account_id, and external_tx_id so SimpleFIN Bridge or Plaid can plug in cleanly later.".to_string(),
            requires_bank_login: true,
        },
    ]
}
