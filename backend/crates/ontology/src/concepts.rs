//! Canonical BI concepts: what a source record *is* (REA), which canonical table it lands in,
//! which fields it must carry, and the FR / AR / Darija / EN header synonyms that reveal it.

use serde::Serialize;

/// REA (McCarthy 1982) role of a record: resources and agents are dimensions, events are facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Rea {
    /// Economic resource (cash, inventory, receivable).
    Resource,
    /// Economic event (sale, receipt, cheque rejection).
    Event,
    /// Economic agent (customer, supplier, accountant).
    Agent,
}

impl Rea {
    /// `dim` for resources and agents, `fact` for events.
    pub fn table_kind(self) -> &'static str {
        match self {
            Self::Event => "fact",
            Self::Resource | Self::Agent => "dim",
        }
    }
}

/// Source classes the discovery gate assigns (System 1 `source_class` options).
pub const SOURCE_CLASSES: [&str; 8] = [
    "bank_statement",
    "ar_invoices",
    "ap_bills",
    "customer_master",
    "stock_ledger",
    "erp_event_log",
    "custom_app_log",
    "noise",
];

/// One canonical concept.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Concept {
    /// Stable id (also the source class when it is one).
    pub id: &'static str,
    /// BI domain.
    pub domain: &'static str,
    /// Main SCF account.
    pub scf_account: &'static str,
    /// Target canonical table.
    pub canonical_table: &'static str,
    /// REA role.
    pub rea: Rea,
    /// Canonical fields that must be present.
    pub required: &'static [&'static str],
    /// Canonical fields used when present.
    pub optional: &'static [&'static str],
}

/// The concept catalog seeded into `bi_ontology_concepts`.
pub const CONCEPTS: &[Concept] = &[
    Concept {
        id: "bank_statement",
        domain: "treasury",
        scf_account: "512",
        canonical_table: "fact_bank_line",
        rea: Rea::Event,
        required: &["date", "label", "amount"],
        optional: &["debit", "credit", "reference", "value_date"],
    },
    Concept {
        id: "ar_invoices",
        domain: "receivables",
        scf_account: "411",
        canonical_table: "fact_invoice",
        rea: Rea::Event,
        required: &["invoice_no", "customer_key", "amount"],
        optional: &["date", "due_date", "residual"],
    },
    Concept {
        id: "ap_bills",
        domain: "payables",
        scf_account: "401",
        canonical_table: "fact_ap_bill",
        rea: Rea::Event,
        required: &["bill_no", "supplier_key", "amount"],
        optional: &["date", "due_date", "residual", "po_no"],
    },
    Concept {
        id: "customer_master",
        domain: "receivables",
        scf_account: "411",
        canonical_table: "dim_customer",
        rea: Rea::Agent,
        required: &["customer_key", "name"],
        optional: &["aliases", "nif", "phone", "ref"],
    },
    Concept {
        id: "supplier_master",
        domain: "payables",
        scf_account: "401",
        canonical_table: "dim_supplier",
        rea: Rea::Agent,
        required: &["supplier_key", "name"],
        optional: &["nif", "phone"],
    },
    Concept {
        id: "stock_ledger",
        domain: "inventory",
        scf_account: "30",
        canonical_table: "fact_stock_move",
        rea: Rea::Event,
        required: &["sku", "qty", "date"],
        optional: &["warehouse", "unit_cost", "lot"],
    },
    Concept {
        id: "sku_master",
        domain: "inventory",
        scf_account: "30",
        canonical_table: "dim_sku",
        rea: Rea::Resource,
        required: &["sku", "name"],
        optional: &["unit_cost", "family"],
    },
    Concept {
        id: "gl_entries",
        domain: "general_ledger",
        scf_account: "",
        canonical_table: "fact_gl_entry",
        rea: Rea::Event,
        required: &["account", "date", "debit", "credit"],
        optional: &["journal", "label", "reference"],
    },
    Concept {
        id: "cheque_events",
        domain: "treasury",
        scf_account: "511",
        canonical_table: "fact_cheque_event",
        rea: Rea::Event,
        required: &["cheque_no", "date", "amount"],
        optional: &["customer_key", "status"],
    },
    Concept {
        id: "expenses",
        domain: "expenses",
        scf_account: "61",
        canonical_table: "fact_expense",
        rea: Rea::Event,
        required: &["date", "amount", "account"],
        optional: &["label", "supplier_key"],
    },
    Concept {
        id: "erp_event_log",
        domain: "process",
        scf_account: "",
        canonical_table: "process_events",
        rea: Rea::Event,
        required: &["ts", "user", "action"],
        optional: &["entity", "model", "amount"],
    },
    Concept {
        id: "custom_app_log",
        domain: "process",
        scf_account: "",
        canonical_table: "process_events",
        rea: Rea::Event,
        required: &["ts", "action"],
        optional: &["user", "entity", "amount"],
    },
];

/// Header synonyms per canonical field (normalized: lowercase, no accents, single spaces).
pub const FIELD_SYNONYMS: &[(&str, &[&str])] = &[
    (
        "date",
        &[
            "date",
            "date operation",
            "date facture",
            "date piece",
            "date mouvement",
            "التاريخ",
            "تاريخ",
            "nhar",
            "day",
        ],
    ),
    ("value_date", &["date valeur", "value date", "تاريخ القيمة"]),
    (
        "label",
        &[
            "libelle",
            "label",
            "designation",
            "description",
            "motif",
            "البيان",
            "الوصف",
            "memo",
        ],
    ),
    (
        "amount",
        &[
            "montant",
            "amount",
            "total",
            "montant ttc",
            "ttc",
            "valeur",
            "المبلغ",
            "مبلغ",
            "drahem",
            "somme",
        ],
    ),
    ("debit", &["debit", "مدين", "sortie"]),
    ("credit", &["credit", "دائن", "entree"]),
    (
        "reference",
        &["reference", "ref", "ref operation", "piece", "المرجع"],
    ),
    (
        "invoice_no",
        &[
            "invoice no",
            "invoice",
            "n facture",
            "no facture",
            "num facture",
            "numero facture",
            "facture",
            "رقم الفاتورة",
            "الفاتورة",
            "fatoura",
        ],
    ),
    (
        "bill_no",
        &[
            "n facture fournisseur",
            "facture fournisseur",
            "bill no",
            "bill",
            "رقم فاتورة المورد",
        ],
    ),
    (
        "po_no",
        &[
            "bon de commande",
            "n bc",
            "po",
            "po no",
            "commande",
            "طلبية",
        ],
    ),
    (
        "customer_key",
        &[
            "customer key",
            "customer_key",
            "code client",
            "codeclient",
            "client id",
            "id client",
            "ref client",
            "compte client",
            "رمز الزبون",
            "كود الزبون",
        ],
    ),
    (
        "supplier_key",
        &[
            "supplier key",
            "code fournisseur",
            "fournisseur id",
            "id fournisseur",
            "رمز المورد",
        ],
    ),
    (
        "name",
        &[
            "name",
            "nom",
            "raison sociale",
            "raisonsociale",
            "client",
            "fournisseur",
            "intitule",
            "الاسم",
            "اسم الزبون",
            "اسم المورد",
            "smiya",
        ],
    ),
    (
        "aliases",
        &[
            "aliases",
            "alias",
            "nom commercial",
            "enseigne",
            "الاسم التجاري",
        ],
    ),
    (
        "nif",
        &[
            "nif",
            "n nif",
            "numero fiscal",
            "matricule fiscal",
            "الرقم الجبائي",
        ],
    ),
    ("phone", &["tel", "telephone", "phone", "mobile", "الهاتف"]),
    ("ref", &["ref interne", "internal ref"]),
    (
        "due_date",
        &[
            "due date",
            "due_date",
            "echeance",
            "date echeance",
            "تاريخ الاستحقاق",
        ],
    ),
    (
        "residual",
        &[
            "residual",
            "reste",
            "reste a payer",
            "solde",
            "solde411",
            "المتبقي",
            "الرصيد",
        ],
    ),
    (
        "sku",
        &[
            "sku",
            "article",
            "code article",
            "ref article",
            "produit",
            "code produit",
            "المادة",
            "رمز المنتج",
            "sel3a",
        ],
    ),
    ("qty", &["qty", "quantite", "qte", "quantity", "الكمية"]),
    (
        "warehouse",
        &["depot", "entrepot", "magasin", "warehouse", "المخزن"],
    ),
    (
        "unit_cost",
        &[
            "prix unitaire",
            "pu",
            "cout unitaire",
            "unit cost",
            "سعر الوحدة",
        ],
    ),
    (
        "account",
        &[
            "account",
            "compte",
            "n compte",
            "numero compte",
            "compte general",
            "الحساب",
            "رقم الحساب",
        ],
    ),
    ("journal", &["journal", "code journal", "اليومية"]),
    (
        "cheque_no",
        &[
            "cheque",
            "n cheque",
            "numero cheque",
            "cheque no",
            "رقم الصك",
            "الشيك",
        ],
    ),
    (
        "ts",
        &[
            "timestamp",
            "ts",
            "horodatage",
            "datetime",
            "create_date",
            "write_date",
            "time",
            "heure",
            "الوقت",
        ],
    ),
    (
        "user",
        &[
            "user",
            "utilisateur",
            "create_uid",
            "write_uid",
            "login",
            "operateur",
            "المستخدم",
        ],
    ),
    (
        "action",
        &[
            "action",
            "event",
            "evenement",
            "operation",
            "activity",
            "activite",
            "method",
            "العملية",
        ],
    ),
    (
        "entity",
        &[
            "entity",
            "res_id",
            "record",
            "document",
            "objet",
            "model_id",
            "الوثيقة",
        ],
    ),
    ("model", &["model", "res_model", "table", "module"]),
    ("lot", &["lot", "n lot", "numero lot", "batch", "الحصة"]),
    (
        "family",
        &["famille", "family", "categorie", "category", "الفئة"],
    ),
    ("status", &["status", "statut", "etat", "state", "الحالة"]),
];

/// Concept by id.
pub fn concept(id: &str) -> Option<&'static Concept> {
    CONCEPTS.iter().find(|c| c.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_field_used_by_a_concept_has_synonyms() {
        for c in CONCEPTS.iter() {
            for f in c.required.iter().chain(c.optional) {
                assert!(
                    FIELD_SYNONYMS.iter().any(|(k, _)| k == f),
                    "{} lacks synonyms",
                    f
                );
            }
        }
        for s in SOURCE_CLASSES.iter().filter(|s| **s != "noise") {
            assert!(concept(s).is_some(), "{s}");
        }
        assert_eq!(
            concept("customer_master").map(|c| c.rea.table_kind()),
            Some("dim")
        );
    }
}
