# D-13 — near-twin rule, decided on fresh set C (SYNTHETIC)

Rule: when a label names a customer only by surname + initial (e.g. `VIR GHERBI S`) and two candidate customers share that surname and initial, the line goes to review even if the model is confident.

Pre-stated adoption criterion (written before running): adopt if, on set C lines without a reference, confident errors go down and confident coverage drops by at most 3 points.

| Set | Model | Scope | Lines | Confident coverage | Customer errors (confident) | Error 95% upper bound | Ambiguous kept out of confident |
|---|---|---|---|---|---|---|---|
| test_C | without | overall | 400 | 78.8% | 0 / 315 | 0.9% | 85.0% |
| test_C | without | no_reference | 280 | 72.9% | 0 / 204 | 1.5% | 85.0% |
| test_C | with rule | overall | 400 | 77.2% | 0 / 309 | 1.0% | 100.0% |
| test_C | with rule | no_reference | 280 | 70.7% | 0 / 198 | 1.5% | 100.0% |
| test_B | without | overall | 400 | 79.8% | 4 / 319 | 2.8% | 90.0% |
| test_B | without | no_reference | 280 | 72.9% | 4 / 204 | 4.4% | 90.0% |
| test_B | with rule | overall | 400 | 78.8% | 1 / 315 | 1.5% | 100.0% |
| test_B | with rule | no_reference | 280 | 71.4% | 1 / 200 | 2.3% | 100.0% |

**Decision on set C: DO NOT ADOPT** (errors 0 → 0, coverage 72.9% → 70.7%).

Set B rows are shown for transparency only: B was used to find the problem, so its 'with rule' numbers are not a held-out result.

Set C confident errors, without rule (0):

Set C confident errors, with rule (0):
