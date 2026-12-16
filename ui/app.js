(() => {
  const ICONS = {
    mouse: `<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="5" y="2.5" width="10" height="15" rx="5"/><path d="M10 6v3"/></svg>`,
    keyboard: `<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="4.5" width="16" height="11" rx="2.2"/><path d="M5.5 8h.01M8.5 8h.01M11.5 8h.01M14.5 8h.01M6.5 11.8h7"/></svg>`,
    network: `<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M3.2 8.2a9.8 9.8 0 0 1 13.6 0M5.8 11a6.1 6.1 0 0 1 8.4 0M8.5 13.8a2.3 2.3 0 0 1 3 0"/><circle cx="10" cy="16" r="0.8" fill="currentColor"/></svg>`,
    media: `<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M3.5 8v4h3.2l4.3 3.5v-11L6.7 8H3.5z"/><path d="M14 7.5a3.8 3.8 0 0 1 0 5M16 5.5a6.5 6.5 0 0 1 0 9"/></svg>`,
    controller: `<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="2.5" y="6" width="15" height="8.5" rx="4.2"/><path d="M6.5 10.2h3M8 8.7v3"/><circle cx="13.2" cy="9.4" r="0.7" fill="currentColor"/><circle cx="14.7" cy="11.1" r="0.7" fill="currentColor"/></svg>`,
    other: `<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="5" y="5" width="10" height="10" rx="2"/><path d="M8 2.5v2.5M12 2.5v2.5M8 15v2.5M12 15v2.5M2.5 8H5M2.5 12H5M15 8h2.5M15 12h2.5"/></svg>`,
    radar: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="5"/><path d="M12 12l5-5"/><circle cx="12" cy="12" r="1.4" fill="currentColor"/></svg>`,
  };

  const state = {
    isAdmin: false,
    isLoading: true,
    isListening: true,
    themeMode: "system",
    effectiveTheme: document.documentElement.dataset.theme || "dark",
    devices: [],
    inputs: [],
    lastWake: null,
    statusMessage: "Starting…",
    statusIsError: false,
    filter: "all",
    search: "",
    focusedHandle: null,
    focusAllInputs: false,
    lastFocusAllSig: "",
    selectedNames: new Set(),
    clearSelectionOnNextSync: false,
    pulseUntilByName: new Map(),
    rawWakeExpanded: false,
    radarHovered: false,
  };

  let radarPingTimer = null;

  const $ = (id) => document.getElementById(id);

  function send(cmd, payload = {}) {
    if (window.ipc && window.ipc.postMessage) {
      window.ipc.postMessage(JSON.stringify({ cmd, ...payload }));
    }
  }

  function escapeHtml(str) {
    return String(str ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function isDevicePulsing(name) {
    const until = state.pulseUntilByName.get(name.toLowerCase());
    return Boolean(until && until > Date.now());
  }

  function getFocusedInput() {
    if (!state.focusedHandle) return null;
    return state.inputs.find((i) => i.handle === state.focusedHandle) || null;
  }

  function getAllMatchedWakeNamesSet() {
    const set = new Set();
    for (const inp of state.inputs) {
      for (const name of inp.matchedWakeNames || []) {
        set.add(name.toLowerCase());
      }
    }
    return set;
  }

  function getFilteredDevices() {
    let focusedSet = null;
    if (state.focusAllInputs) {
      focusedSet = getAllMatchedWakeNamesSet();
    } else {
      const focused = getFocusedInput();
      if (focused) {
        focusedSet = new Set(focused.matchedWakeNames.map((n) => n.toLowerCase()));
      }
    }
    const q = state.search.trim().toLowerCase();

    return state.devices.filter((d) => {
      if (focusedSet && !focusedSet.has(d.name.toLowerCase())) return false;

      if (state.filter === "armed" && !d.isArmed) return false;
      if (state.filter === "active" && !isDevicePulsing(d.name)) return false;
      if (state.filter === "mouse" && d.category !== "mouse") return false;
      if (state.filter === "keyboard" && d.category !== "keyboard") return false;
      if (state.filter === "network" && d.category !== "network") return false;
      if (
        state.filter === "other" &&
        (d.category === "mouse" || d.category === "keyboard" || d.category === "network")
      ) {
        return false;
      }

      if (q) {
        const hay = `${d.name} ${d.matchedHardware || ""}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });
  }

  function renderTopBar() {
    document.documentElement.dataset.theme = state.effectiveTheme;

    document.querySelectorAll(".seg-btn").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.themeMode === state.themeMode);
    });

    const armedCount = state.devices.filter((d) => d.isArmed).length;
    $("summaryPill").textContent = `${armedCount} armed / ${state.devices.length} devices`;

    $("btnRefresh").disabled = state.isLoading;
    $("btnRefresh").classList.toggle("spinning", state.isLoading);

    $("adminBadge").classList.toggle("hidden", !state.isAdmin);
    $("btnElevate").classList.toggle("hidden", state.isAdmin);
  }

  function renderLastWake() {
    const card = $("lastWakeCard");
    const badge = $("lastWakeBadge");
    const summary = $("lastWakeSummary");
    const raw = $("lastWakeRaw");
    const btnCulprit = $("btnDisableCulprit");

    const armedCulprits = state.devices.filter((d) => d.isLastWakeCulprit && d.isArmed);
    card.classList.toggle("has-armed-culprit", armedCulprits.length > 0);

    badge.className =
      "tag " +
      (armedCulprits.length > 0
        ? "tag-amber"
        : state.lastWake?.sources?.length
        ? "tag-sky"
        : "tag-neutral");

    summary.textContent = state.lastWake
      ? state.lastWake.summary
      : "Checking powercfg /lastwake…";

    btnCulprit.classList.toggle("hidden", armedCulprits.length === 0);
    btnCulprit.disabled = state.isLoading;

    raw.textContent = state.lastWake?.rawOutput || "";
    raw.classList.toggle("hidden", !state.rawWakeExpanded || !state.lastWake);
    $("btnToggleRawWake").textContent = state.rawWakeExpanded ? "Hide Details" : "Details";
  }

  function renderPresetsAndFilters() {
    const armedMice = state.devices.filter((d) => d.isArmed && d.category === "mouse");
    const armedNonKbd = state.devices.filter((d) => d.isArmed && d.category !== "keyboard");
    const allArmed = state.devices.filter((d) => d.isArmed);
    const allDisabled = state.devices.filter((d) => !d.isArmed);

    $("btnDisableMice").textContent = `Disable Mice (${armedMice.length})`;
    $("btnDisableMice").disabled = armedMice.length === 0 || state.isLoading;

    $("btnKeyboardOnly").disabled = armedNonKbd.length === 0 || state.isLoading;

    $("btnEnableAll").textContent = `Enable All (${allDisabled.length})`;
    $("btnEnableAll").disabled = allDisabled.length === 0 || state.isLoading;

    $("btnDisableAll").textContent = `Disable All (${allArmed.length})`;
    $("btnDisableAll").disabled = allArmed.length === 0 || state.isLoading;

    const focused = getFocusedInput();
    const showFocusBanner = state.focusAllInputs || Boolean(focused);
    $("focusBanner").classList.toggle("hidden", !showFocusBanner);
    if (state.focusAllInputs) {
      const matchedInputs = state.inputs.filter((i) => i.matchedWakeNames.length > 0).length;
      const matchedWakeCount = getAllMatchedWakeNamesSet().size;
      $("focusBannerText").textContent = `Focused on wake entries matching all ${matchedInputs} detected radar input(s) (${matchedWakeCount} entries)`;
    } else if (focused) {
      $("focusBannerText").textContent = `Focused on wake entries matching: ${focused.headline}`;
    }

    const total = state.devices.length;
    const armed = allArmed.length;
    const active = state.devices.filter((d) => isDevicePulsing(d.name)).length;
    const mice = state.devices.filter((d) => d.category === "mouse").length;
    const kbds = state.devices.filter((d) => d.category === "keyboard").length;
    const net = state.devices.filter((d) => d.category === "network").length;
    const other = total - mice - kbds - net;

    const tabs = [
      ["all", "All", total],
      ["armed", "Armed", armed],
      ["active", "Active", active],
      ["mouse", "Mice", mice],
      ["keyboard", "Keyboards", kbds],
      ["network", "Network", net],
      ["other", "Other", other],
    ];

    const bar = $("filterBar");
    if (bar.children.length !== tabs.length) {
      bar.innerHTML = tabs
        .map(
          ([id, label, count]) =>
            `<button class="chip ${state.filter === id ? "active" : ""}" data-filter="${id}">
               <span>${label}</span><span class="chip-count">${count}</span>
             </button>`
        )
        .join("");
    } else {
      tabs.forEach(([id, , count], idx) => {
        const chip = bar.children[idx];
        chip.classList.toggle("active", state.filter === id);
        chip.querySelector(".chip-count").textContent = String(count);
      });
    }
  }

  function getFocusAllSig() {
    return Array.from(getAllMatchedWakeNamesSet()).sort().join("|");
  }

  function renderSelectionBar() {
    const visible = getFilteredDevices();
    const visibleKeys = visible.map((d) => d.name.toLowerCase());
    const visibleSelectedCount = visibleKeys.filter((k) => state.selectedNames.has(k)).length;

    const chk = $("chkSelectVisible");
    chk.disabled = visible.length === 0;
    chk.checked = visible.length > 0 && visibleSelectedCount === visible.length;
    chk.indeterminate = visibleSelectedCount > 0 && visibleSelectedCount < visible.length;

    const totalSelected = state.selectedNames.size;
    const selectedArmed = state.devices.filter(
      (d) => d.isArmed && state.selectedNames.has(d.name.toLowerCase())
    );
    const selectedDisabled = state.devices.filter(
      (d) => !d.isArmed && state.selectedNames.has(d.name.toLowerCase())
    );

    $("selectionBar").classList.toggle("has-selection", totalSelected > 0);
    $("btnClearSelection").classList.toggle("hidden", totalSelected === 0);
    $("selectionSummary").textContent = totalSelected === 0 ? "" : `${totalSelected} selected`;

    const btnEnable = $("btnEnableSelected");
    btnEnable.textContent = `Enable Selected (${selectedDisabled.length})`;
    btnEnable.disabled = selectedDisabled.length === 0 || state.isLoading;
    btnEnable.title =
      totalSelected > 0 && selectedDisabled.length === 0
        ? "Selected devices are already enabled"
        : "Grant wake permission on selected disabled devices";

    const btnDisable = $("btnDisableSelected");
    btnDisable.textContent = `Disable Selected (${selectedArmed.length})`;
    btnDisable.disabled = selectedArmed.length === 0 || state.isLoading;
    btnDisable.title =
      totalSelected > 0 && selectedArmed.length === 0
        ? "Selected devices are already disabled"
        : "Revoke wake permission on selected armed devices";
  }

  function renderDeviceList() {
    const list = $("deviceList");
    const visible = getFilteredDevices();
    renderSelectionBar();

    if (visible.length === 0) {
      const hasFilter =
        state.filter !== "all" ||
        state.search.trim() !== "" ||
        state.focusedHandle ||
        state.focusAllInputs;
      list.innerHTML = `
        <div class="empty-state">
          <div class="empty-icon">${ICONS.other}</div>
          <h3>No matching wake devices</h3>
          <p>${
            hasFilter
              ? "Try clearing your search or switching back to All devices."
              : "No wake-capable devices were reported by Windows powercfg."
          }</p>
          ${hasFilter ? `<button class="btn btn-subtle btn-sm" id="btnResetFilters">Reset Filters</button>` : ""}
        </div>`;
      const resetBtn = $("btnResetFilters");
      if (resetBtn) {
        resetBtn.addEventListener("click", () => {
          state.filter = "all";
          state.search = "";
          state.focusedHandle = null;
          state.focusAllInputs = false;
          $("searchInput").value = "";
          $("btnClearSearch").classList.add("hidden");
          renderAll();
        });
      }
      return;
    }

    list.innerHTML = visible
      .map((d) => {
        const key = d.name.toLowerCase();
        const pulsing = isDevicePulsing(d.name);
        const selected = state.selectedNames.has(key);
        const icon = ICONS[d.category] || ICONS.other;
        const classes = [
          "device-card",
          d.isArmed ? "armed" : "",
          d.isLastWakeCulprit ? "culprit" : "",
          pulsing ? "live-pulse" : "",
          selected ? "selected" : "",
        ]
          .filter(Boolean)
          .join(" ");

        const stateLabel = d.isBusy ? "Applying…" : d.isArmed ? "Can Wake" : "Disabled";
        const stateCls = d.isBusy ? "busy" : d.isArmed ? "armed" : "";

        return `
          <div class="${classes}" data-device-key="${escapeHtml(key)}" title="powercfg name: ${escapeHtml(d.name)}">
            <div class="device-left">
              <input
                type="checkbox"
                class="wg-checkbox"
                aria-label="Select ${escapeHtml(d.name)}"
                data-select-key="${escapeHtml(key)}"
                ${selected ? "checked" : ""}
              />
              <div class="cat-icon cat-${d.category}">${icon}</div>
              <div class="device-meta">
                <div class="device-title-line">
                  <span class="device-name">${escapeHtml(d.baseName)}</span>
                  ${d.instanceTag ? `<span class="instance-tag">#${escapeHtml(d.instanceTag)}</span>` : ""}
                  ${d.isLastWakeCulprit ? `<span class="tag tag-amber">Last Wake</span>` : ""}
                  <span class="tag tag-live ${pulsing ? "" : "hidden"}">● Live</span>
                </div>
                <div class="device-hw ${d.matchedHardware ? "" : "hidden"}">${escapeHtml(d.matchedHardware || "")}</div>
              </div>
            </div>
            <div class="device-right">
              <span class="wake-state-label ${stateCls}">${stateLabel}</span>
              <button
                class="toggle ${d.isArmed ? "on" : ""}"
                role="switch"
                aria-checked="${d.isArmed}"
                aria-label="Toggle wake for ${escapeHtml(d.name)}"
                data-toggle-name="${escapeHtml(d.name)}"
                data-toggle-next="${!d.isArmed}"
                ${d.isBusy || state.isLoading ? "disabled" : ""}
              ></button>
            </div>
          </div>`;
      })
      .join("");
  }

  /**
   * Patches live-pulse highlights & enriched USB hardware subtitles in place
   * so moving a 1000Hz mouse never destroys toggle buttons mid-click.
   */
  function patchDevicePulsesInPlace() {
    if (state.filter === "active") {
      renderDeviceList();
      return;
    }

    const cards = $("deviceList").querySelectorAll(".device-card[data-device-key]");
    for (const card of cards) {
      const key = card.dataset.deviceKey;
      const pulsing = isDevicePulsing(key);
      card.classList.toggle("live-pulse", pulsing);

      const liveTag = card.querySelector(".tag-live");
      if (liveTag) liveTag.classList.toggle("hidden", !pulsing);

      const dev = state.devices.find((d) => d.name.toLowerCase() === key);
      const hwEl = card.querySelector(".device-hw");
      if (dev && hwEl && dev.matchedHardware) {
        if (hwEl.textContent !== dev.matchedHardware) {
          hwEl.textContent = dev.matchedHardware;
        }
        hwEl.classList.remove("hidden");
      }
    }
  }

  function buildRadarCardElement(inp) {
    const isFresh = inp.ageMs < 2200;
    const isSingleFocused = !state.focusAllInputs && state.focusedHandle === inp.handle;
    const isFocused = isSingleFocused || (state.focusAllInputs && inp.matchedWakeNames.length > 0);
    const matchedCount = inp.matchedWakeNames.length;
    const armedCount = inp.matchedArmedNames.length;
    const typeKey = inp.deviceType.toLowerCase();
    const icon = ICONS[typeKey] || ICONS.other;

    const matchText =
      matchedCount === 0
        ? "No matching wake entry"
        : armedCount === 0
        ? `${matchedCount} wake entries (all disabled)`
        : `${matchedCount} wake entries (${armedCount} armed)`;

    const subParts = [];
    if (
      inp.busReportedName &&
      inp.busReportedName.toLowerCase() !== inp.friendlyName.toLowerCase()
    ) {
      subParts.push(`<span>${escapeHtml(inp.friendlyName)}</span>`);
    }
    if (inp.parentName) {
      subParts.push(`<span>${escapeHtml(inp.parentName)}</span>`);
    }
    if (inp.vidPid) {
      subParts.push(`<span class="vidpid">${escapeHtml(inp.vidPid)}</span>`);
    }

    const card = document.createElement("div");
    card.className = `radar-card ${isFresh ? "fresh" : ""} ${isFocused ? "focused" : ""}`;
    card.dataset.handle = inp.handle;
    card.dataset.sig = `${matchedCount}:${armedCount}:${isSingleFocused}:${state.focusAllInputs}:${state.isLoading}`;
    card.title = `Instance: ${inp.instanceId}\nRaw path: ${inp.rawDeviceName}`;

    card.innerHTML = `
      <div class="radar-card-top">
        <div class="radar-card-head">
          <div class="cat-icon cat-${typeKey === "mouse" || typeKey === "keyboard" ? typeKey : "other"}" style="width:28px;height:28px;border-radius:7px;">
            ${icon}
          </div>
          <span class="radar-headline">${escapeHtml(inp.headline)}</span>
        </div>
        <span class="tag tag-neutral">${escapeHtml(inp.deviceType)}</span>
      </div>

      <div class="radar-subline">${subParts.join('<span class="sep">•</span>')}</div>

      <div class="telemetry-bar">
        <span class="telemetry-event">${escapeHtml(inp.lastEvent)}</span>
        <span class="telemetry-stats">
          <span class="telemetry-count">${inp.eventCount}×</span>
          <span class="telemetry-clock">${escapeHtml(inp.lastSeenClock)}</span>
        </span>
      </div>

      <div class="radar-card-footer">
        <span class="match-summary ${armedCount > 0 ? "has-armed" : ""}">${matchText}</span>
        <div class="radar-card-actions">
          ${
            matchedCount > 0
              ? `<button class="btn ${isSingleFocused ? "btn-accent-soft" : "btn-subtle"} btn-xs" data-focus-handle="${escapeHtml(inp.handle)}">
                   ${isSingleFocused ? "Clear Focus" : "Focus"}
                 </button>`
              : ""
          }
          ${
            armedCount > 0
              ? `<button class="btn btn-danger-soft btn-xs" data-disable-handle="${escapeHtml(inp.handle)}" ${state.isLoading ? "disabled" : ""}>
                   Disable Wake
                 </button>`
              : ""
          }
        </div>
      </div>`;
    return card;
  }

  /**
   * DOM-preserving radar renderer so buttons remain stably clickable even
   * while a mouse is actively sending 1000Hz movement events.
   */
  function renderRadar(forceRebuild = false) {
    const visual = $("radarVisual");
    visual.classList.toggle("active", state.isListening);
    $("radarSub").textContent = state.isListening
      ? "Listening globally — move a mouse or tap a key to trace it"
      : "Radar paused — click Resume to watch live inputs";

    $("btnToggleRadar").textContent = state.isListening ? "Pause" : "Resume";
    $("btnClearRadar").disabled = state.inputs.length === 0;

    const totalMatchedCount = getAllMatchedWakeNamesSet().size;
    const btnFocusAll = $("btnFocusAll");
    btnFocusAll.disabled = totalMatchedCount === 0 && !state.focusAllInputs;
    btnFocusAll.textContent = state.focusAllInputs ? "Clear Focus" : "Focus All";
    btnFocusAll.classList.toggle("btn-accent-soft", state.focusAllInputs);
    btnFocusAll.classList.toggle("btn-subtle", !state.focusAllInputs);

    const list = $("radarList");
    if (state.inputs.length === 0) {
      list.innerHTML = `
        <div class="empty-state">
          <div class="empty-icon">${ICONS.radar}</div>
          <h3>Waiting for hardware input…</h3>
          <p>Wiggle a mouse, tap a keyboard, or move a controller. Matching wake entries on the left will pulse blue.</p>
        </div>`;
      return;
    }

    if (forceRebuild || list.querySelector(".empty-state")) {
      list.innerHTML = "";
    }

    const existingByHandle = new Map();
    list.querySelectorAll(".radar-card[data-handle]").forEach((el) => {
      existingByHandle.set(el.dataset.handle, el);
    });

    const activeHandles = new Set(state.inputs.map((i) => i.handle));
    for (const [h, el] of existingByHandle.entries()) {
      if (!activeHandles.has(h)) el.remove();
    }

    state.inputs.forEach((inp, index) => {
      const isFresh = inp.ageMs < 2200;
      const isSingleFocused = !state.focusAllInputs && state.focusedHandle === inp.handle;
      const isFocused = isSingleFocused || (state.focusAllInputs && inp.matchedWakeNames.length > 0);
      const sig = `${inp.matchedWakeNames.length}:${inp.matchedArmedNames.length}:${isSingleFocused}:${state.focusAllInputs}:${state.isLoading}`;
      let card = existingByHandle.get(inp.handle);

      if (!card || card.dataset.sig !== sig) {
        const freshEl = buildRadarCardElement(inp);
        if (card) {
          card.replaceWith(freshEl);
        } else {
          list.appendChild(freshEl);
        }
        card = freshEl;
      } else {
        card.classList.toggle("fresh", isFresh);
        card.classList.toggle("focused", isFocused);
        card.querySelector(".telemetry-event").textContent = inp.lastEvent;
        card.querySelector(".telemetry-count").textContent = `${inp.eventCount}×`;
        card.querySelector(".telemetry-clock").textContent = inp.lastSeenClock;
      }

      // Freeze reordering while user's pointer is hovering over the radar list
      if (!state.radarHovered) {
        const currentAtIdx = list.children[index];
        if (currentAtIdx !== card) {
          list.insertBefore(card, currentAtIdx || null);
        }
      }
    });
  }

  function renderStatusBar() {
    $("statusText").textContent = state.statusMessage;
    const dot = $("statusDot");
    dot.className =
      "status-dot " + (state.statusIsError ? "error" : state.isLoading ? "loading" : "");
  }

  function renderAll() {
    renderTopBar();
    renderLastWake();
    renderPresetsAndFilters();
    renderDeviceList();
    renderRadar(true);
    renderStatusBar();
  }

  function pingRadarVisual() {
    const el = $("radarVisual");
    el.classList.add("ping");
    clearTimeout(radarPingTimer);
    radarPingTimer = setTimeout(() => el.classList.remove("ping"), 420);
  }

  function showToast(message, kind = "info") {
    const stack = $("toastStack");
    const el = document.createElement("div");
    el.className = `toast ${kind}`;
    el.textContent = message;
    stack.appendChild(el);
    setTimeout(() => {
      el.style.opacity = "0";
      el.style.transform = "translateY(6px)";
      el.style.transition = "all 180ms ease";
      setTimeout(() => el.remove(), 200);
    }, 3400);
  }

  function openElevationModal(reason) {
    $("modalBody").textContent = `${reason} requires Windows Administrator privileges to modify powercfg wake permissions. Restart WakeGuard as Administrator now?`;
    $("elevationModal").classList.remove("hidden");
  }

  function closeElevationModal() {
    $("elevationModal").classList.add("hidden");
  }

  // Smoothly expire live pulses without polling Rust
  setInterval(() => {
    const now = Date.now();
    let changed = false;
    for (const [k, until] of state.pulseUntilByName.entries()) {
      if (until <= now) {
        state.pulseUntilByName.delete(k);
        changed = true;
      }
    }
    if (changed) {
      renderPresetsAndFilters();
      patchDevicePulsesInPlace();
    }
  }, 600);

  // Event wiring
  document.querySelectorAll(".seg-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      send("set_theme_mode", { mode: btn.dataset.themeMode });
    });
  });

  $("btnRefresh").addEventListener("click", () => send("refresh"));
  $("btnElevate").addEventListener("click", () => send("elevate"));

  $("btnToggleRawWake").addEventListener("click", () => {
    state.rawWakeExpanded = !state.rawWakeExpanded;
    renderLastWake();
  });

  $("btnDisableCulprit").addEventListener("click", () => {
    const names = state.devices
      .filter((d) => d.isLastWakeCulprit && d.isArmed)
      .map((d) => d.name);
    send("set_wake", { names, enable: false, reason: "Disabling the last wake culprit" });
  });

  $("btnDisableMice").addEventListener("click", () => {
    const names = state.devices
      .filter((d) => d.isArmed && d.category === "mouse")
      .map((d) => d.name);
    send("set_wake", { names, enable: false, reason: "Disabling wake for all mice" });
  });

  $("btnKeyboardOnly").addEventListener("click", () => {
    const names = state.devices
      .filter((d) => d.isArmed && d.category !== "keyboard")
      .map((d) => d.name);
    send("set_wake", { names, enable: false, reason: "Applying Keyboard-Only wake preset" });
  });

  $("btnEnableAll").addEventListener("click", () => {
    const names = state.devices.filter((d) => !d.isArmed).map((d) => d.name);
    send("set_wake", { names, enable: true, reason: "Enabling all disabled wake devices" });
  });

  $("btnDisableAll").addEventListener("click", () => {
    const names = state.devices.filter((d) => d.isArmed).map((d) => d.name);
    send("set_wake", { names, enable: false, reason: "Disabling all armed wake devices" });
  });

  $("searchInput").addEventListener("input", (e) => {
    state.search = e.target.value;
    $("btnClearSearch").classList.toggle("hidden", !state.search);
    renderDeviceList();
  });

  $("btnClearSearch").addEventListener("click", () => {
    state.search = "";
    $("searchInput").value = "";
    $("btnClearSearch").classList.add("hidden");
    renderDeviceList();
  });

  $("btnClearFocus").addEventListener("click", () => {
    state.focusedHandle = null;
    state.focusAllInputs = false;
    renderPresetsAndFilters();
    renderDeviceList();
    renderRadar(false);
  });

  $("btnFocusAll").addEventListener("click", () => {
    state.focusAllInputs = !state.focusAllInputs;
    if (state.focusAllInputs) {
      state.focusedHandle = null;
      state.lastFocusAllSig = getFocusAllSig();
    } else {
      state.lastFocusAllSig = "";
    }
    renderPresetsAndFilters();
    renderDeviceList();
    renderRadar(false);
  });

  $("filterBar").addEventListener("click", (e) => {
    const chip = e.target.closest("[data-filter]");
    if (!chip) return;
    state.filter = chip.dataset.filter;
    renderPresetsAndFilters();
    renderDeviceList();
  });

  $("chkSelectVisible").addEventListener("change", (e) => {
    const visible = getFilteredDevices();
    if (e.target.checked) {
      for (const d of visible) state.selectedNames.add(d.name.toLowerCase());
    } else {
      for (const d of visible) state.selectedNames.delete(d.name.toLowerCase());
    }
    renderDeviceList();
  });

  $("btnClearSelection").addEventListener("click", () => {
    state.selectedNames.clear();
    renderDeviceList();
  });

  $("btnEnableSelected").addEventListener("click", () => {
    const names = state.devices
      .filter((d) => !d.isArmed && state.selectedNames.has(d.name.toLowerCase()))
      .map((d) => d.name);
    if (names.length === 0) return;
    state.clearSelectionOnNextSync = true;
    send("set_wake", {
      names,
      enable: true,
      reason: `Enabling wake for ${names.length} selected device(s)`,
    });
  });

  $("btnDisableSelected").addEventListener("click", () => {
    const names = state.devices
      .filter((d) => d.isArmed && state.selectedNames.has(d.name.toLowerCase()))
      .map((d) => d.name);
    if (names.length === 0) return;
    state.clearSelectionOnNextSync = true;
    send("set_wake", {
      names,
      enable: false,
      reason: `Disabling wake for ${names.length} selected device(s)`,
    });
  });

  $("deviceList").addEventListener("click", (e) => {
    const toggleBtn = e.target.closest("[data-toggle-name]");
    if (toggleBtn) {
      if (toggleBtn.disabled) return;
      const name = toggleBtn.dataset.toggleName;
      const enable = toggleBtn.dataset.toggleNext === "true";
      send("set_wake", {
        names: [name],
        enable,
        reason: `${enable ? "Enabling" : "Disabling"} wake for ${name}`,
      });
      return;
    }

    const card = e.target.closest(".device-card[data-device-key]");
    if (!card) return;
    const key = card.dataset.deviceKey;
    const chk = card.querySelector("[data-select-key]");
    const clickedCheckbox = e.target === chk;
    const nextSelected = clickedCheckbox ? chk.checked : !state.selectedNames.has(key);

    if (nextSelected) {
      state.selectedNames.add(key);
    } else {
      state.selectedNames.delete(key);
    }
    if (chk && !clickedCheckbox) chk.checked = nextSelected;
    card.classList.toggle("selected", nextSelected);
    renderSelectionBar();
  });

  $("btnToggleRadar").addEventListener("click", () => {
    send("toggle_radar", { listening: !state.isListening });
  });

  $("btnClearRadar").addEventListener("click", () => {
    state.focusedHandle = null;
    state.focusAllInputs = false;
    state.pulseUntilByName.clear();
    send("clear_radar");
  });

  $("radarList").addEventListener("mouseenter", () => {
    state.radarHovered = true;
  });
  $("radarList").addEventListener("mouseleave", () => {
    state.radarHovered = false;
  });

  $("radarList").addEventListener("click", (e) => {
    const focusBtn = e.target.closest("[data-focus-handle]");
    if (focusBtn) {
      const h = focusBtn.dataset.focusHandle;
      state.focusAllInputs = false;
      state.focusedHandle = state.focusedHandle === h ? null : h;
      renderPresetsAndFilters();
      renderDeviceList();
      renderRadar(false);
      return;
    }

    const disableBtn = e.target.closest("[data-disable-handle]");
    if (disableBtn && !disableBtn.disabled) {
      const h = disableBtn.dataset.disableHandle;
      const inp = state.inputs.find((i) => i.handle === h);
      if (inp && inp.matchedArmedNames.length > 0) {
        send("set_wake", {
          names: inp.matchedArmedNames,
          enable: false,
          reason: `Disabling wake devices matched to ${inp.headline}`,
        });
      }
    }
  });

  $("btnModalCancel").addEventListener("click", closeElevationModal);
  $("btnModalElevate").addEventListener("click", () => {
    closeElevationModal();
    send("elevate");
  });
  $("elevationModal").addEventListener("click", (e) => {
    if (e.target === $("elevationModal")) closeElevationModal();
  });

  // Disable browser context menu on non-inputs so it feels native
  document.addEventListener("contextmenu", (e) => {
    if (!e.target.closest("input, textarea, pre")) {
      e.preventDefault();
    }
  });

  // Rust -> JS bridge
  window.__wg = {
    onState(payload) {
      state.isAdmin = payload.isAdmin;
      state.isLoading = payload.isLoading;
      state.isListening = payload.isListening;
      state.themeMode = payload.themeMode;
      state.effectiveTheme = payload.effectiveTheme;
      state.devices = payload.devices || [];
      state.inputs = payload.inputs || [];
      state.lastWake = payload.lastWake;
      state.statusMessage = payload.statusMessage || "";
      state.statusIsError = Boolean(payload.statusIsError);

      // Prune selection against current device list, or clear after a completed batch action
      if (state.clearSelectionOnNextSync && !state.isLoading) {
        state.selectedNames.clear();
        state.clearSelectionOnNextSync = false;
      } else {
        const existingKeys = new Set(state.devices.map((d) => d.name.toLowerCase()));
        for (const key of Array.from(state.selectedNames)) {
          if (!existingKeys.has(key)) state.selectedNames.delete(key);
        }
      }

      const now = Date.now();
      for (const d of state.devices) {
        if (d.activeMsAgo != null && d.activeMsAgo < 6000) {
          state.pulseUntilByName.set(d.name.toLowerCase(), now + (6000 - d.activeMsAgo));
        }
      }
      renderAll();
    },

    onRadarUpdate(payload) {
      state.isListening = payload.isListening;
      state.inputs = payload.inputs || [];
      const now = Date.now();

      if (payload.pulsedDevices && payload.pulsedDevices.length > 0) {
        pingRadarVisual();
        for (const p of payload.pulsedDevices) {
          state.pulseUntilByName.set(p.name.toLowerCase(), now + 6000);
          const target = state.devices.find(
            (d) => d.name.toLowerCase() === p.name.toLowerCase()
          );
          if (target && p.matchedHardware && !target.matchedHardware) {
            target.matchedHardware = p.matchedHardware;
          }
        }
        renderPresetsAndFilters();
        if (state.focusAllInputs) {
          const sig = getFocusAllSig();
          if (sig !== state.lastFocusAllSig) {
            state.lastFocusAllSig = sig;
            renderDeviceList();
          } else {
            patchDevicePulsesInPlace();
          }
        } else {
          patchDevicePulsesInPlace();
        }
      } else if (state.inputs.length > 0) {
        pingRadarVisual();
      }

      renderRadar(false);
    },

    onToast(payload) {
      showToast(payload.message, payload.kind);
    },

    onRequireElevation(payload) {
      state.clearSelectionOnNextSync = false;
      openElevationModal(payload.reason || "This action");
    },
  };

  send("ready");
})();
