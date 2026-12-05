/* ==========================================================================
   Odoo ETL Console — app.js
   Minimal vanilla JS: form handling, connection tests, sync polling.
   ========================================================================== */

(function () {
  "use strict";

  // -----------------------------------------------------------------------
  // DOM refs
  // -----------------------------------------------------------------------
  const $ = (sel) => document.querySelector(sel);

  const form = $("#credentials-form");
  const httpWarn = $("#http-warn");
  const odooUrlInput = $("#odoo_url");

  const btnTestOdoo = $("#btn-test-odoo");
  const btnTestDb = $("#btn-test-db");
  const btnRunSync = $("#btn-run-sync");

  const testResults = $("#test-results");
  const testOdooResult = $("#test-odoo-result");
  const testDbResult = $("#test-db-result");

  const syncPanel = $("#sync-panel");
  const progressWrap = $("#progress-wrap");
  const progressFill = $("#progress-fill");
  const progressLabel = $("#progress-label");
  const syncStatusText = $("#sync-status-text");
  const resultsTableWrap = $("#results-table-wrap");
  const resultsBody = $("#results-body");
  const syncSummary = $("#sync-summary");

  // Track test state
  let odooTested = false;
  let dbTested = false;

  // -----------------------------------------------------------------------
  // Helpers
  // -----------------------------------------------------------------------

  function formData() {
    return new FormData(form);
  }

  function setButtonLoading(btn, loading) {
    if (loading) {
      btn.disabled = true;
      btn.dataset.origText = btn.innerHTML;
      const label = btn.textContent.trim();
      btn.innerHTML = '<span class="spinner spinner-sm" aria-hidden="true"></span> ' + label + "...";
    } else {
      btn.disabled = false;
      if (btn.dataset.origText) {
        btn.innerHTML = btn.dataset.origText;
      }
    }
  }

  function resultHtml(ok, message) {
    const cls = ok ? "is-ok" : "is-error";
    const icon = ok
      ? '<svg class="test-result-icon" viewBox="0 0 18 18" fill="none"><circle cx="9" cy="9" r="8" stroke="currentColor" stroke-width="1.5"/><path d="M5.5 9.5l2 2 4.5-5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>'
      : '<svg class="test-result-icon" viewBox="0 0 18 18" fill="none"><circle cx="9" cy="9" r="8" stroke="currentColor" stroke-width="1.5"/><path d="M6.5 6.5l5 5M11.5 6.5l-5 5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>';
    // Return only inner content — caller sets className + innerHTML on the stable container
    return icon + '<span>' + escapeHtml(message) + '</span>';
  }

  function renderTestResult(container, ok, message) {
    container.className = "test-result " + (ok ? "is-ok" : "is-error");
    container.innerHTML = resultHtml(ok, message);
    container.hidden = false;
  }

  function escapeHtml(str) {
    const div = document.createElement("div");
    div.textContent = str;
    return div.innerHTML;
  }

  function updateSyncButton() {
    btnRunSync.disabled = !(odooTested && dbTested);
  }

  async function postForm(url, data) {
    const resp = await fetch(url, {
      method: "POST",
      body: data,
    });
    return { ok: resp.ok, status: resp.status, data: await resp.json() };
  }

  // -----------------------------------------------------------------------
  // HTTP warning
  // -----------------------------------------------------------------------

  odooUrlInput.addEventListener("input", function () {
    const val = this.value.trim();
    if (val && val.startsWith("http://")) {
      httpWarn.hidden = false;
    } else {
      httpWarn.hidden = true;
    }
    // Reset test state when URL changes
    odooTested = false;
    updateSyncButton();
  });

  // Reset test states when any Odoo field changes
  ["odoo_db", "odoo_username", "odoo_api_key"].forEach(function (id) {
    const el = $("#" + id);
    if (el) {
      el.addEventListener("input", function () {
        odooTested = false;
        updateSyncButton();
      });
    }
  });

  // Reset DB test when URI changes
  const dbUriInput = $("#target_database_url");
  if (dbUriInput) {
    dbUriInput.addEventListener("input", function () {
      dbTested = false;
      updateSyncButton();
    });
  }

  // -----------------------------------------------------------------------
  // Test Odoo
  // -----------------------------------------------------------------------

  btnTestOdoo.addEventListener("click", async function () {
    setButtonLoading(btnTestOdoo, true);
    testResults.hidden = false;
    testOdooResult.hidden = false;
    testOdooResult.innerHTML = '<span class="spinner" aria-hidden="true"></span> Testing Odoo connection...';

    const data = new FormData();
    data.append("odoo_url", odooUrlInput.value.trim());
    data.append("odoo_db", $("#odoo_db").value.trim());
    data.append("odoo_username", $("#odoo_username").value.trim());
    data.append("odoo_api_key", $("#odoo_api_key").value);

    try {
      const res = await postForm("/api/test-odoo", data);
      odooTested = res.data.ok === true;
      renderTestResult(testOdooResult, res.data.ok, res.data.ok ? res.data.message : res.data.error);
    } catch (err) {
      odooTested = false;
      renderTestResult(testOdooResult, false, "Network error: could not reach server");
    }

    setButtonLoading(btnTestOdoo, false);
    updateSyncButton();
  });

  // -----------------------------------------------------------------------
  // Test DB
  // -----------------------------------------------------------------------

  btnTestDb.addEventListener("click", async function () {
    setButtonLoading(btnTestDb, true);
    testResults.hidden = false;
    testDbResult.hidden = false;
    testDbResult.innerHTML = '<span class="spinner" aria-hidden="true"></span> Testing database connection...';

    const data = new FormData();
    data.append("target_database_url", $("#target_database_url").value.trim());

    try {
      const res = await postForm("/api/test-db", data);
      dbTested = res.data.ok === true;
      renderTestResult(testDbResult, res.data.ok, res.data.ok ? res.data.message : res.data.error);
    } catch (err) {
      dbTested = false;
      renderTestResult(testDbResult, false, "Network error: could not reach server");
    }

    setButtonLoading(btnTestDb, false);
    updateSyncButton();
  });

  // -----------------------------------------------------------------------
  // Run sync
  // -----------------------------------------------------------------------

  let pollTimer = null;

  btnRunSync.addEventListener("click", async function () {
    setButtonLoading(btnRunSync, true);
    btnRunSync.disabled = true;

    // Show sync panel and re-create spinner if it was removed by a previous run
    syncPanel.hidden = false;
    ensureSpinner();
    progressWrap.hidden = false;
    progressFill.style.width = "0%";
    progressLabel.textContent = "0 / 0";
    syncStatusText.textContent = "Starting sync...";
    resultsTableWrap.hidden = true;
    resultsBody.innerHTML = "";
    syncSummary.hidden = true;

    // Scroll to sync panel
    syncPanel.scrollIntoView({ behavior: "smooth", block: "start" });

    const data = formData();

    try {
      const res = await postForm("/api/sync", data);
      if (!res.data.ok) {
        syncStatusText.textContent = "Failed to start: " + res.data.error;
        setButtonLoading(btnRunSync, false);
        btnRunSync.disabled = false;
        return;
      }

      // Start polling
      const jobId = res.data.job_id;
      pollJobStatus(jobId);
    } catch (err) {
      syncStatusText.textContent = "Network error: could not start sync";
      setButtonLoading(btnRunSync, false);
      btnRunSync.disabled = false;
    }
  });

  function pollJobStatus(jobId) {
    if (pollTimer) clearInterval(pollTimer);

    pollTimer = setInterval(async function () {
      try {
        const resp = await fetch("/api/status/" + jobId);

        // M2: 404 — job went away (server restart)
        if (resp.status === 404) {
          clearInterval(pollTimer);
          pollTimer = null;
          syncStatusText.textContent = "Job not found (server may have restarted)";
          progressWrap.hidden = true;
          removeSpinner();
          setButtonLoading(btnRunSync, false);
          btnRunSync.disabled = false;
          return;
        }

        const job = await resp.json();

        // M2: body lacks state — job is gone
        if (!job || !job.state) {
          clearInterval(pollTimer);
          pollTimer = null;
          syncStatusText.textContent = "Job not found (server may have restarted)";
          progressWrap.hidden = true;
          removeSpinner();
          setButtonLoading(btnRunSync, false);
          btnRunSync.disabled = false;
          return;
        }

        // Update progress
        const total = job.models_total || 0;
        const done = job.models_done || 0;
        if (total > 0) {
          progressFill.style.width = Math.round((done / total) * 100) + "%";
          progressLabel.textContent = done + " / " + total;
        }

        // Update status text
        if (job.state === "running" && job.current_model) {
          syncStatusText.textContent = "Syncing " + job.current_model + "...";
        } else if (job.state === "running") {
          syncStatusText.textContent = "Running...";
        }

        // Render results table
        if (job.results && job.results.length > 0) {
          resultsTableWrap.hidden = false;
          renderResults(job.results);
        }

        // Check completion
        if (job.state === "completed" || job.state === "failed") {
          clearInterval(pollTimer);
          pollTimer = null;

          // M2: remove spinner on any terminal state (including failed)
          removeSpinner();

          if (job.state === "failed") {
            syncStatusText.textContent = "Sync failed: " + (job.error || "Unknown error");
          } else {
            syncStatusText.textContent = "Sync complete";
          }

          // Render final results
          if (job.results && job.results.length > 0) {
            resultsTableWrap.hidden = false;
            renderResults(job.results);
            renderSummary(job.results);
          }

          // Re-enable button
          setButtonLoading(btnRunSync, false);
          btnRunSync.disabled = false;
          updateSyncButton();
        }
      } catch (err) {
        // Network hiccup — keep polling
      }
    }, 1500);
  }

  function removeSpinner() {
    const statusMsg = document.querySelector(".sync-status-msg");
    if (statusMsg) {
      const spinner = statusMsg.querySelector(".spinner");
      if (spinner) spinner.remove();
    }
  }

  function ensureSpinner() {
    const statusMsg = document.querySelector(".sync-status-msg");
    if (!statusMsg) return;
    if (statusMsg.querySelector(".spinner")) return;
    const spinner = document.createElement("span");
    spinner.className = "spinner";
    spinner.setAttribute("aria-hidden", "true");
    statusMsg.insertBefore(spinner, statusMsg.firstChild);
  }

  // -----------------------------------------------------------------------
  // Render results
  // -----------------------------------------------------------------------

  function renderResults(results) {
    resultsBody.innerHTML = "";
    results.forEach(function (r) {
      const tr = document.createElement("tr");

      // Model
      const tdModel = document.createElement("td");
      tdModel.className = "td-mono";
      tdModel.textContent = r.model_name;
      tr.appendChild(tdModel);

      // Status badge
      const tdStatus = document.createElement("td");
      tdStatus.innerHTML = statusBadge(r.status);
      tr.appendChild(tdStatus);

      // Records
      const tdRecords = document.createElement("td");
      tdRecords.className = "td-num";
      tdRecords.textContent = r.records_processed.toLocaleString();
      tr.appendChild(tdRecords);

      // Error
      const tdError = document.createElement("td");
      tdError.className = "td-error";
      tdError.textContent = r.error || "";
      tr.appendChild(tdError);

      resultsBody.appendChild(tr);
    });
  }

  function statusBadge(status) {
    const map = {
      success: { cls: "badge-success", label: "Success" },
      error: { cls: "badge-error", label: "Error" },
      skipped: { cls: "badge-skipped", label: "Skipped" },
      running: { cls: "badge-running", label: "Running" },
    };
    const s = map[status] || { cls: "badge-running", label: status };
    return '<span class="badge ' + s.cls + '"><span class="badge-dot"></span>' + s.label + "</span>";
  }

  function renderSummary(results) {
    const total = results.length;
    const success = results.filter(function (r) { return r.status === "success"; }).length;
    const errors = results.filter(function (r) { return r.status === "error"; }).length;
    const skipped = results.filter(function (r) { return r.status === "skipped"; }).length;
    const records = results.reduce(function (sum, r) { return sum + (r.records_processed || 0); }, 0);

    syncSummary.hidden = false;
    syncSummary.innerHTML = [
      statHtml(total, "Models"),
      statHtml(success, "Succeeded"),
      statHtml(errors, "Failed"),
      statHtml(skipped, "Skipped"),
      statHtml(records.toLocaleString(), "Records"),
    ].join("");
  }

  function statHtml(value, label) {
    return '<div class="summary-stat"><span class="summary-value">' + value + '</span><span class="summary-label">' + label + "</span></div>";
  }

})();
