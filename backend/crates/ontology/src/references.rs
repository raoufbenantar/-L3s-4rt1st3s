//! Scientific and standards references behind the ontology and the process agent.
//! Only sources that could be checked are listed; vendor benchmark figures are deliberately absent.

/// `(topic, citation)`.
pub const REFERENCES: &[(&str, &str)] = &[
    ("Object-centric event logs", "Berti, A., van der Aalst, W. M. P. et al. (2024). OCEL 2.0 Specification. arXiv:2403.01975."),
    ("REA accounting model", "McCarthy, W. E. (1982). The REA Accounting Model. The Accounting Review, 57(3), 554-578."),
    ("Record linkage", "Fellegi, I. P., & Sunter, A. B. (1969). A Theory for Record Linkage. JASA, 64(328), 1183-1210."),
    ("Online log parsing", "He, P., Zhu, J., Zheng, Z., & Lyu, M. R. (2017). Drain: An Online Log Parsing Approach with Fixed Depth Tree. IEEE ICWS."),
    ("Calibration", "Guo, C., Pleiss, G., Sun, Y., & Weinberger, K. Q. (2017). On Calibration of Modern Neural Networks. ICML, PMLR 70:1321-1330."),
    ("Selective classification", "Geifman, Y., & El-Yaniv, R. (2017). Selective Classification for Deep Neural Networks. NeurIPS; Fisch, A. et al. Calibrated Selective Classification, arXiv:2208.12084."),
    ("Provenance", "Lebo, T., Sahoo, S., & McGuinness, D. (2013). PROV-O: The PROV Ontology. W3C Recommendation."),
    ("Financial ontology", "EDM Council. Financial Industry Business Ontology (FIBO)."),
    ("Algerian accounting", "Loi n° 07-11 du 25 novembre 2007 portant Système Comptable Financier (SCF)."),
    ("Dimensional modeling", "Kimball, R., & Ross, M. The Data Warehouse Toolkit; Linstedt, D. Data Vault 2.0 (hubs/links/satellites)."),
];
