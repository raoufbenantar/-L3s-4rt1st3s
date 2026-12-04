//! Algerian Système Comptable Financier (SCF, Loi n° 07-11 du 25 novembre 2007): the account
//! classes and the key accounts the agent classifies records against.

use serde::Serialize;

/// One SCF account (or class-level heading) and the canonical tables it feeds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ScfAccount {
    /// Account number (`411`) or class (`4`).
    pub code: &'static str,
    /// SCF class (1–9; 0, 8 and 9 are free classes).
    pub class: u8,
    /// Official French label.
    pub label_fr: &'static str,
    /// Arabic label.
    pub label_ar: &'static str,
    /// MatchPay canonical tables fed by this account.
    pub tables: &'static [&'static str],
}

/// The SCF classes (Plan comptable algérien).
pub const CLASSES: [(u8, &str); 9] = [
    (1, "Comptes de capitaux"),
    (2, "Comptes d'immobilisations"),
    (3, "Comptes de stocks et en-cours"),
    (4, "Comptes de tiers"),
    (5, "Comptes financiers"),
    (6, "Comptes de charges"),
    (7, "Comptes de produits"),
    (8, "Classe libre (gestion interne)"),
    (9, "Classe libre (comptabilité analytique)"),
];

/// Key accounts used for classification and KPIs.
pub const ACCOUNTS: &[ScfAccount] = &[
    ScfAccount {
        code: "10",
        class: 1,
        label_fr: "Capital",
        label_ar: "رأس المال",
        tables: &["fact_gl_entry"],
    },
    ScfAccount {
        code: "16",
        class: 1,
        label_fr: "Emprunts et dettes assimilées",
        label_ar: "الاقتراضات",
        tables: &["fact_gl_entry"],
    },
    ScfAccount {
        code: "21",
        class: 2,
        label_fr: "Immobilisations corporelles",
        label_ar: "التثبيتات العينية",
        tables: &["dim_asset", "fact_gl_entry"],
    },
    ScfAccount {
        code: "30",
        class: 3,
        label_fr: "Stocks de marchandises",
        label_ar: "مخزونات البضائع",
        tables: &["dim_sku", "fact_stock_move"],
    },
    ScfAccount {
        code: "31",
        class: 3,
        label_fr: "Matières premières et fournitures",
        label_ar: "المواد الأولية",
        tables: &["dim_sku", "fact_stock_move"],
    },
    ScfAccount {
        code: "35",
        class: 3,
        label_fr: "Stocks de produits",
        label_ar: "مخزونات المنتجات",
        tables: &["dim_sku", "fact_stock_move"],
    },
    ScfAccount {
        code: "401",
        class: 4,
        label_fr: "Fournisseurs de stocks et services",
        label_ar: "الموردون",
        tables: &["dim_supplier", "fact_ap_bill"],
    },
    ScfAccount {
        code: "411",
        class: 4,
        label_fr: "Clients",
        label_ar: "الزبائن",
        tables: &["dim_customer", "fact_invoice"],
    },
    ScfAccount {
        code: "43",
        class: 4,
        label_fr: "Organismes sociaux (CNAS, CASNOS)",
        label_ar: "الهيئات الاجتماعية",
        tables: &["fact_gl_entry"],
    },
    ScfAccount {
        code: "44",
        class: 4,
        label_fr: "État, collectivités publiques (TVA, TAP, IBS)",
        label_ar: "الدولة والضرائب",
        tables: &["fact_gl_entry"],
    },
    ScfAccount {
        code: "511",
        class: 5,
        label_fr: "Valeurs à l'encaissement (chèques)",
        label_ar: "قيم قيد التحصيل",
        tables: &["fact_cheque_event", "fact_bank_line"],
    },
    ScfAccount {
        code: "512",
        class: 5,
        label_fr: "Banques, comptes courants",
        label_ar: "البنوك",
        tables: &["fact_bank_line", "fact_payment_match"],
    },
    ScfAccount {
        code: "53",
        class: 5,
        label_fr: "Caisse",
        label_ar: "الصندوق",
        tables: &["fact_gl_entry"],
    },
    ScfAccount {
        code: "60",
        class: 6,
        label_fr: "Achats consommés",
        label_ar: "المشتريات المستهلكة",
        tables: &["fact_ap_bill", "fact_expense"],
    },
    ScfAccount {
        code: "61",
        class: 6,
        label_fr: "Services extérieurs",
        label_ar: "الخدمات الخارجية",
        tables: &["fact_expense"],
    },
    ScfAccount {
        code: "62",
        class: 6,
        label_fr: "Autres services extérieurs",
        label_ar: "خدمات خارجية أخرى",
        tables: &["fact_expense"],
    },
    ScfAccount {
        code: "63",
        class: 6,
        label_fr: "Charges de personnel",
        label_ar: "أعباء المستخدمين",
        tables: &["fact_expense"],
    },
    ScfAccount {
        code: "66",
        class: 6,
        label_fr: "Charges financières (frais bancaires)",
        label_ar: "الأعباء المالية",
        tables: &["fact_expense", "fact_bank_line"],
    },
    ScfAccount {
        code: "70",
        class: 7,
        label_fr: "Ventes de marchandises et produits",
        label_ar: "المبيعات",
        tables: &["fact_invoice", "fact_gl_entry"],
    },
    ScfAccount {
        code: "76",
        class: 7,
        label_fr: "Produits financiers",
        label_ar: "المنتوجات المالية",
        tables: &["fact_gl_entry"],
    },
    ScfAccount {
        code: "8",
        class: 8,
        label_fr: "Classe libre: engagements, hors bilan",
        label_ar: "صنف حر",
        tables: &["meta_commitments"],
    },
    ScfAccount {
        code: "9",
        class: 9,
        label_fr: "Classe libre: comptabilité analytique",
        label_ar: "صنف حر",
        tables: &["meta_commitments"],
    },
];

/// Mandatory SCF statements the star schema supports.
pub const STATEMENTS: [&str; 5] = [
    "Bilan",
    "Compte de résultat (TCR)",
    "Tableau des flux de trésorerie (TFT)",
    "Tableau de variation des capitaux propres (TVCP)",
    "Annexe",
];

/// Find an account by code, falling back to its class prefix (`4111` → `411`).
pub fn account(code: &str) -> Option<&'static ScfAccount> {
    (1..=code.len())
        .rev()
        .find_map(|n| ACCOUNTS.iter().find(|a| a.code == &code[..n]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sub_accounts_resolve_to_their_parent() {
        assert_eq!(account("4111").map(|a| a.code), Some("411"));
        assert_eq!(
            account("512001").map(|a| a.tables[0]),
            Some("fact_bank_line")
        );
        assert_eq!(account("7").map(|a| a.code), None);
        assert!(ACCOUNTS
            .iter()
            .all(|a| CLASSES.iter().any(|(c, _)| *c == a.class)));
    }
}
