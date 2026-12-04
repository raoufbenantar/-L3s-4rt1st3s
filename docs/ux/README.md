# UX: user flows, screens and prototype

Figma (P3 user flow, P4 prototype): https://www.figma.com/design/rPIqCMfAOmWpMr4Eln8R6H

| In Figma | What it shows |
|---|---|
| Page « MatchPay — parcours & écrans » · frame **1 · Parcours utilisateur — Bank Match** | The accountant's flow: Sources → Rapprocher → Vérifier → Exporter |
| Frame **2 · Parcours utilisateur — Plateforme & agent** | The admin's flow: Découvrir (gate) → Collecter (connectors) → Cataloguer → Optimiser (agent, Format A/B) |
| Desktop frames | Overview, Sources, Review + evidence sheet, Export, AI proof, Data, Sources · discovery gate, Catalogue, Process agent |
| Mobile frames | Overview, Sources, Review queue, Validation sheet, Catalogue, Process agent |
| Prototype flows | « Desktop · parcours complet (comptable + admin) » and « Mobile · validation et suivi (DAF) », with every screen linked end to end |
| Page « Identité v2 » | Color variables (Primitives, Color · Light, Color · Dark with `var(--…)` code syntax), radius variables, 8 text styles, logo components, `Statut` component set, identity specimen, social assets |

`screens/` holds the captures of the real app (Rust backend, synthetic data) used for the new frames: `NN-page-desktop.png` (1440×900) and `NN-page-mobile.png` (390×844 @2x).
