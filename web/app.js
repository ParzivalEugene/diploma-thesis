(() => {
  "use strict";

  const EMPTY_FC = { type: "FeatureCollection", features: [] };

  const state = {
    info: null,
    from: null,
    to: null,
    pickTarget: "a",
    departureMin: 510,
    shiftMode: false,
    shiftNightMin: 180,
    shiftPeakMin: 510,
    activePresetId: null,
    layers: {
      dijkstra: true,
      alt: true,
      ch: true,
    },
    lastCompare: null,
    lastShift: null,
    requestSeq: 0,
  };

  const dom = {
    statusPill: document.getElementById("status-pill"),
    graphMeta: document.getElementById("graph-meta"),
    presetList: document.getElementById("preset-list"),
    pickA: document.getElementById("pick-a"),
    pickB: document.getElementById("pick-b"),
    coordA: document.getElementById("coord-a"),
    coordB: document.getElementById("coord-b"),
    btnSwap: document.getElementById("btn-swap"),
    btnClear: document.getElementById("btn-clear"),
    timeSlider: document.getElementById("time-slider"),
    timeReadout: document.getElementById("time-readout"),
    timeChips: Array.from(document.querySelectorAll(".time-presets .btn-chip")),
    btnShift: document.getElementById("btn-shift"),
    shiftPeakSelect: document.getElementById("shift-peak-select"),
    shiftSummary: document.getElementById("shift-summary"),
    btnSpaceAll: document.getElementById("btn-space-all"),
    btnSpaceDijkCh: document.getElementById("btn-space-dijk-ch"),
    btnSpaceNone: document.getElementById("btn-space-none"),
    chkDijkstra: document.getElementById("chk-dijkstra"),
    chkAlt: document.getElementById("chk-alt"),
    chkCh: document.getElementById("chk-ch"),
    certBadge: document.getElementById("cert-badge"),
    routeSummary: document.getElementById("route-summary"),
    metricsTbody: document.getElementById("metrics-tbody"),
    samplingNote: document.getElementById("sampling-note"),
    errorBanner: document.getElementById("error-banner"),
    legendItems: document.getElementById("legend-items"),
  };

  let map = null;
  let markerA = null;
  let markerB = null;
  let sliderDebounce = null;

  function formatNumber(n) {
    return Math.round(n).toLocaleString("ru-RU");
  }

  function formatMinutes(totalMin) {
    const h = Math.floor(totalMin / 60);
    const m = totalMin % 60;
    return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}`;
  }

  function formatDuration(seconds) {
    const total = Math.max(0, Math.round(seconds));
    const h = Math.floor(total / 3600);
    const m = Math.floor((total % 3600) / 60);
    const s = total % 60;
    if (h > 0) {
      return `${h} ч ${String(m).padStart(2, "0")} мин`;
    }
    return `${m} мин ${String(s).padStart(2, "0")} с`;
  }

  function formatCoordPair(pair) {
    return `${pair[0].toFixed(4)}, ${pair[1].toFixed(4)}`;
  }

  function setStatus(kind, text) {
    dom.statusPill.className = `pill pill-${kind}`;
    dom.statusPill.textContent = text;
  }

  function showError(msg) {
    if (!msg) {
      dom.errorBanner.classList.add("hidden");
      dom.errorBanner.textContent = "";
      return;
    }
    dom.errorBanner.textContent = msg;
    dom.errorBanner.classList.remove("hidden");
  }

  function setPickTarget(target) {
    state.pickTarget = target;
    dom.pickA.classList.toggle("active-pick", target === "a");
    dom.pickB.classList.toggle("active-pick", target === "b");
  }

  function createPinElement(letter, cls) {
    const el = document.createElement("div");
    el.className = `pin-marker ${cls}`;
    el.textContent = letter;
    return el;
  }

  function updateMarkers() {
    if (!map) return;
    if (state.from) {
      const lngLat = [state.from[1], state.from[0]];
      if (!markerA) {
        markerA = new maplibregl.Marker({ element: createPinElement("A", "pin-a") })
          .setLngLat(lngLat)
          .addTo(map);
      } else {
        markerA.setLngLat(lngLat);
      }
      dom.coordA.textContent = formatCoordPair(state.from);
    } else {
      if (markerA) {
        markerA.remove();
        markerA = null;
      }
      dom.coordA.textContent = "Выберите точку на карте";
    }

    if (state.to) {
      const lngLat = [state.to[1], state.to[0]];
      if (!markerB) {
        markerB = new maplibregl.Marker({ element: createPinElement("B", "pin-b") })
          .setLngLat(lngLat)
          .addTo(map);
      } else {
        markerB.setLngLat(lngLat);
      }
      dom.coordB.textContent = formatCoordPair(state.to);
    } else {
      if (markerB) {
        markerB.remove();
        markerB = null;
      }
      dom.coordB.textContent = "Выберите точку на карте";
    }
  }

  function coordsToMultiPointFC(coords) {
    if (!coords || coords.length === 0) return EMPTY_FC;
    return {
      type: "FeatureCollection",
      features: [
        {
          type: "Feature",
          geometry: { type: "MultiPoint", coordinates: coords },
          properties: {},
        },
      ],
    };
  }

  function lineStringToFC(geom) {
    if (!geom) return EMPTY_FC;
    return {
      type: "FeatureCollection",
      features: [{ type: "Feature", geometry: geom, properties: {} }],
    };
  }

  function setSourceData(id, data) {
    if (!map) return;
    const src = map.getSource(id);
    if (src) src.setData(data);
  }

  function setLayerVisible(id, visible) {
    if (!map || !map.getLayer(id)) return;
    map.setLayoutProperty(id, "visibility", visible ? "visible" : "none");
  }

  function syncLayerVisibility() {
    const showClouds = !state.shiftMode;
    setLayerVisible("space-dijkstra", showClouds && state.layers.dijkstra);
    setLayerVisible("space-alt", showClouds && state.layers.alt);
    setLayerVisible("space-ch", showClouds && state.layers.ch);

    setLayerVisible("route-main-casing", !state.shiftMode);
    setLayerVisible("route-main", !state.shiftMode);

    setLayerVisible("route-night-casing", state.shiftMode);
    setLayerVisible("route-night", state.shiftMode);
    setLayerVisible("route-peak-casing", state.shiftMode);
    setLayerVisible("route-peak", state.shiftMode);

    updateLegend();
  }

  function updateLegend() {
    const rows = [];
    if (state.shiftMode) {
      const nightLabel = formatMinutes(state.shiftNightMin);
      const peakLabel = formatMinutes(state.shiftPeakMin);
      rows.push(`<div class="legend-item"><span class="line-swatch line-night"></span>Маршрут ночью (${nightLabel})</div>`);
      rows.push(`<div class="legend-item"><span class="line-swatch line-peak"></span>Маршрут в час пик (${peakLabel})</div>`);
    } else {
      if (state.layers.dijkstra) {
        const count = state.lastCompare ? ` (${formatNumber(state.lastCompare.algorithms.td_dijkstra.settled_nodes)})` : "";
        rows.push(`<div class="legend-item"><span class="swatch swatch-dijk"></span>TD-Dijkstra${count}</div>`);
      }
      if (state.layers.alt) {
        const count = state.lastCompare ? ` (${formatNumber(state.lastCompare.algorithms.td_alt.settled_nodes)})` : "";
        rows.push(`<div class="legend-item"><span class="swatch swatch-alt"></span>TD-ALT K=16${count}</div>`);
      }
      if (state.layers.ch) {
        const count = state.lastCompare ? ` (${formatNumber(state.lastCompare.algorithms.td_ch_potentials.settled_nodes)})` : "";
        rows.push(`<div class="legend-item"><span class="swatch swatch-ch"></span>TD-CH-Potentials${count}</div>`);
      }
      rows.push(`<div class="legend-item"><span class="line-swatch line-route"></span>Оптимальный маршрут</div>`);
    }
    dom.legendItems.innerHTML = rows.join("");
  }

  function syncSpaceButtons() {
    dom.chkDijkstra.checked = state.layers.dijkstra;
    dom.chkAlt.checked = state.layers.alt;
    dom.chkCh.checked = state.layers.ch;

    const allOn = state.layers.dijkstra && state.layers.alt && state.layers.ch;
    const dijkChOnly = state.layers.dijkstra && !state.layers.alt && state.layers.ch;
    const allOff = !state.layers.dijkstra && !state.layers.alt && !state.layers.ch;

    dom.btnSpaceAll.classList.toggle("active", allOn);
    dom.btnSpaceDijkCh.classList.toggle("active", dijkChOnly);
    dom.btnSpaceNone.classList.toggle("active", allOff);
  }

  function fitToGeometry(geoms, extraCoords) {
    if (!map) return;
    let minLon = Infinity;
    let minLat = Infinity;
    let maxLon = -Infinity;
    let maxLat = -Infinity;

    const extend = (pt) => {
      if (pt[0] < minLon) minLon = pt[0];
      if (pt[0] > maxLon) maxLon = pt[0];
      if (pt[1] < minLat) minLat = pt[1];
      if (pt[1] > maxLat) maxLat = pt[1];
    };

    for (const g of geoms) {
      if (g && g.coordinates) {
        for (const pt of g.coordinates) extend(pt);
      }
    }
    if (extraCoords) {
      for (const pt of extraCoords) extend(pt);
    }

    if (Number.isFinite(minLon) && Number.isFinite(minLat)) {
      map.fitBounds(
        [
          [minLon, minLat],
          [maxLon, maxLat],
        ],
        { padding: { top: 55, bottom: 70, left: 55, right: 55 }, duration: 450, maxZoom: 13.5 }
      );
    }
  }

  function renderCompare(data, shouldFit) {
    state.lastCompare = data;
    setSourceData("space-dijkstra", coordsToMultiPointFC(data.algorithms.td_dijkstra.search_space));
    setSourceData("space-alt", coordsToMultiPointFC(data.algorithms.td_alt.search_space));
    setSourceData("space-ch", coordsToMultiPointFC(data.algorithms.td_ch_potentials.search_space));
    setSourceData("route-main", lineStringToFC(data.route.geometry));

    dom.coordA.textContent = `${formatCoordPair(data.from.snapped)} (${Math.round(data.from.snap_distance_m)} м)`;
    dom.coordB.textContent = `${formatCoordPair(data.to.snapped)} (${Math.round(data.to.snap_distance_m)} м)`;

    dom.routeSummary.innerHTML = [
      `<span>В пути: <strong>${formatDuration(data.route.travel_time_s)}</strong></span>`,
      `<span>Длина: <strong>${data.route.distance_km.toFixed(1)} км</strong></span>`,
      `<span>Дуг: <strong>${formatNumber(data.route.arc_count)}</strong></span>`,
      `<span>Выезд: <strong>${formatMinutes(data.departure_min)}</strong></span>`,
    ].join("");
    dom.routeSummary.classList.remove("hidden");

    const ok = data.all_verified && data.travel_times_match;
    dom.certBadge.textContent = ok ? "3/3 ✓ · 0% ошибки" : "Расхождение проверки";
    dom.certBadge.classList.remove("hidden");

    const algos = [
      { key: "td_dijkstra", label: "TD-Dijkstra", swatch: "swatch-dijk" },
      { key: "td_alt", label: "TD-ALT", swatch: "swatch-alt" },
      { key: "td_ch_potentials", label: "TD-CH-Pot", swatch: "swatch-ch" },
    ];

    dom.metricsTbody.innerHTML = algos
      .map((item) => {
        const m = data.algorithms[item.key];
        const speedup =
          item.key === "td_dijkstra"
            ? "1.0×"
            : `${m.speedup_time.toFixed(1)}× / ${m.speedup_settled.toFixed(1)}×`;
        const cert = m.verified
          ? `<span class="cert-ok" title="Сертификат маршрута подтверждён">✓</span>`
          : `<span class="cert-fail">✗</span>`;
        return `
          <tr>
            <td><span class="algo-name"><span class="swatch ${item.swatch}"></span>${item.label}</span></td>
            <td class="num">${m.query_time_ms.toFixed(2)}</td>
            <td class="num">${formatNumber(m.settled_nodes)}</td>
            <td class="num">${formatNumber(m.relaxed_arcs)}</td>
            <td class="num">${formatNumber(m.ttf_evals)}</td>
            <td class="num speedup-cell" title="Ускорение по времени / по раскрытиям">${speedup}</td>
            <td class="center">${cert}</td>
          </tr>
        `;
      })
      .join("");

    const dijk = data.algorithms.td_dijkstra;
    if (dijk.settled_nodes > dijk.search_space_sampled) {
      dom.samplingNote.textContent = `Ускорение указано как «по времени / по раскрытиям». Облако TD-Dijkstra прорежено для браузера: ${formatNumber(dijk.search_space_sampled)} из ${formatNumber(dijk.settled_nodes)} раскрытых вершин.`;
    } else {
      dom.samplingNote.textContent = `Ускорение указано как «по времени / по раскрытиям». Отображены все раскрытые вершины без прореживания.`;
    }
    dom.samplingNote.classList.remove("hidden");

    syncLayerVisibility();

    if (shouldFit) {
      const samplePts = [];
      const sp = data.algorithms.td_dijkstra.search_space;
      const step = Math.max(1, Math.floor(sp.length / 400));
      for (let i = 0; i < sp.length; i += step) samplePts.push(sp[i]);
      fitToGeometry([data.route.geometry], samplePts);
    }
  }

  function renderShift(data, shouldFit) {
    state.lastShift = data;
    setSourceData("route-night", lineStringToFC(data.night.geometry));
    setSourceData("route-peak", lineStringToFC(data.peak.geometry));

    const pct = Math.round((data.time_ratio - 1) * 100);
    const signPct = pct >= 0 ? `+${pct}%` : `${pct}%`;
    const deltaKmSign = data.distance_delta_km >= 0 ? "+" : "";
    const overlapPct = Math.round(data.arc_overlap_ratio * 100);
    const shiftStatus = data.route_changed
      ? `Маршрут перестроился (совпадение дуг ${overlapPct}%, Δ пути ${deltaKmSign}${data.distance_delta_km.toFixed(1)} км)`
      : `Траектория сохранилась (совпадение дуг 100%)`;

    dom.shiftSummary.innerHTML = `
      <div class="shift-grid">
        <div class="shift-col shift-col-night">
          <strong>Ночь (${formatMinutes(data.night.departure_min)})</strong><br>
          ${formatDuration(data.night.travel_time_s)} · ${data.night.distance_km.toFixed(1)} км
        </div>
        <div class="shift-col shift-col-peak">
          <strong>Пик (${formatMinutes(data.peak.departure_min)})</strong><br>
          ${formatDuration(data.peak.travel_time_s)} · ${data.peak.distance_km.toFixed(1)} км
        </div>
      </div>
      <div class="shift-verdict">
        Замедление: +${formatDuration(data.time_delta_s)} (${signPct}) · ${shiftStatus}
      </div>
    `;
    dom.shiftSummary.classList.remove("hidden");

    syncLayerVisibility();

    if (shouldFit) {
      fitToGeometry([data.night.geometry, data.peak.geometry], null);
    }
  }

  async function runQuery(shouldFit) {
    if (!state.from || !state.to) return;
    const seq = ++state.requestSeq;
    showError("");
    setStatus("busy", "Расчёт…");

    try {
      const compareResp = await fetch("/api/compare", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          from: state.from,
          to: state.to,
          departure_min: state.departureMin,
          max_search_points: 15000,
        }),
      });
      const compareJson = await compareResp.json();
      if (seq !== state.requestSeq) return;
      if (!compareResp.ok) {
        throw new Error(compareJson.error || `Ошибка HTTP ${compareResp.status}`);
      }
      renderCompare(compareJson, shouldFit && !state.shiftMode);

      if (state.shiftMode) {
        const shiftResp = await fetch("/api/shift", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            from: state.from,
            to: state.to,
            night_min: state.shiftNightMin,
            peak_min: state.shiftPeakMin,
          }),
        });
        const shiftJson = await shiftResp.json();
        if (seq !== state.requestSeq) return;
        if (!shiftResp.ok) {
          throw new Error(shiftJson.error || `Ошибка HTTP ${shiftResp.status}`);
        }
        renderShift(shiftJson, shouldFit);
      } else {
        dom.shiftSummary.classList.add("hidden");
      }

      setStatus("idle", "Готово");
    } catch (err) {
      if (seq !== state.requestSeq) return;
      setStatus("err", "Ошибка");
      showError(err instanceof Error ? err.message : String(err));
    }
  }

  function setDepartureMin(minutes, triggerQuery) {
    state.departureMin = minutes;
    dom.timeSlider.value = String(minutes);
    dom.timeReadout.textContent = formatMinutes(minutes);
    for (const chip of dom.timeChips) {
      chip.classList.toggle("active", Number(chip.dataset.min) === minutes);
    }
    if (triggerQuery && state.from && state.to) {
      runQuery(false);
    }
  }

  function setShiftMode(enabled) {
    state.shiftMode = enabled;
    dom.btnShift.classList.toggle("active", enabled);
    if (!enabled) {
      dom.shiftSummary.classList.add("hidden");
    }
    syncLayerVisibility();
    if (state.from && state.to) {
      runQuery(enabled);
    }
  }

  function renderPresets(presets) {
    dom.presetList.innerHTML = "";
    for (const preset of presets) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "preset-btn";
      btn.dataset.presetId = preset.id;
      btn.title = preset.description;

      const shiftBadge = preset.shifts_route
        ? `<span class="shift-tag">смена пути</span>`
        : "";
      btn.innerHTML = `
        <span class="preset-title">${preset.title}</span>
        <span class="preset-sub">${formatMinutes(preset.recommended_departure_min)} ${shiftBadge}</span>
      `;
      btn.addEventListener("click", () => applyPreset(preset));
      dom.presetList.appendChild(btn);
    }
  }

  function highlightActivePreset(id) {
    state.activePresetId = id;
    for (const el of dom.presetList.querySelectorAll(".preset-btn")) {
      el.classList.toggle("active", el.dataset.presetId === id);
    }
  }

  function applyPreset(preset) {
    highlightActivePreset(preset.id);
    state.from = [preset.from[0], preset.from[1]];
    state.to = [preset.to[0], preset.to[1]];
    state.shiftNightMin = preset.shift_night_min;
    state.shiftPeakMin = preset.shift_peak_min;
    dom.shiftPeakSelect.value = String(preset.shift_peak_min);
    updateMarkers();
    setDepartureMin(preset.recommended_departure_min, false);
    runQuery(true);
  }

  function clearRoute() {
    highlightActivePreset(null);
    state.from = null;
    state.to = null;
    state.lastCompare = null;
    state.lastShift = null;
    setPickTarget("a");
    updateMarkers();
    setSourceData("space-dijkstra", EMPTY_FC);
    setSourceData("space-alt", EMPTY_FC);
    setSourceData("space-ch", EMPTY_FC);
    setSourceData("route-main", EMPTY_FC);
    setSourceData("route-night", EMPTY_FC);
    setSourceData("route-peak", EMPTY_FC);
    dom.routeSummary.classList.add("hidden");
    dom.shiftSummary.classList.add("hidden");
    dom.certBadge.classList.add("hidden");
    dom.samplingNote.classList.add("hidden");
    dom.metricsTbody.innerHTML = `<tr><td colspan="7" class="empty-cell">Выберите пресет или кликните две точки на карте</td></tr>`;
    showError("");
    updateLegend();
  }

  function initMap(center) {
    map = new maplibregl.Map({
      container: "map",
      preserveDrawingBuffer: true,
      style: "https://tiles.openfreemap.org/styles/positron",
      center: [center[1], center[0]],
      zoom: 10.6,
    });

    map.addControl(new maplibregl.NavigationControl({ showCompass: false }), "top-right");
    map.addControl(new maplibregl.ScaleControl({ maxWidth: 120, unit: "metric" }), "bottom-left");

    map.on("load", () => {
      map.addSource("space-dijkstra", { type: "geojson", data: EMPTY_FC });
      map.addSource("space-alt", { type: "geojson", data: EMPTY_FC });
      map.addSource("space-ch", { type: "geojson", data: EMPTY_FC });
      map.addSource("route-main", { type: "geojson", data: EMPTY_FC });
      map.addSource("route-night", { type: "geojson", data: EMPTY_FC });
      map.addSource("route-peak", { type: "geojson", data: EMPTY_FC });

      map.addLayer({
        id: "space-dijkstra",
        type: "circle",
        source: "space-dijkstra",
        paint: {
          "circle-color": "#f97316",
          "circle-radius": ["interpolate", ["linear"], ["zoom"], 9, 2.2, 12, 3.2, 15, 4.6],
          "circle-opacity": 0.40,
        },
      });

      map.addLayer({
        id: "space-alt",
        type: "circle",
        source: "space-alt",
        paint: {
          "circle-color": "#2563eb",
          "circle-radius": ["interpolate", ["linear"], ["zoom"], 9, 2.4, 12, 3.4, 15, 5.0],
          "circle-opacity": 0.48,
        },
      });

      map.addLayer({
        id: "space-ch",
        type: "circle",
        source: "space-ch",
        paint: {
          "circle-color": "#059669",
          "circle-radius": ["interpolate", ["linear"], ["zoom"], 9, 3.0, 12, 4.2, 15, 5.8],
          "circle-opacity": 0.85,
        },
      });

      map.addLayer({
        id: "route-main-casing",
        type: "line",
        source: "route-main",
        layout: { "line-join": "round", "line-cap": "round" },
        paint: { "line-color": "#ffffff", "line-width": 7.5, "line-opacity": 0.96 },
      });

      map.addLayer({
        id: "route-main",
        type: "line",
        source: "route-main",
        layout: { "line-join": "round", "line-cap": "round" },
        paint: { "line-color": "#1e1b4b", "line-width": 4.2 },
      });

      map.addLayer({
        id: "route-night-casing",
        type: "line",
        source: "route-night",
        layout: { "line-join": "round", "line-cap": "round", visibility: "none" },
        paint: { "line-color": "#ffffff", "line-width": 8.5, "line-opacity": 0.95 },
      });

      map.addLayer({
        id: "route-night",
        type: "line",
        source: "route-night",
        layout: { "line-join": "round", "line-cap": "round", visibility: "none" },
        paint: { "line-color": "#0284c7", "line-width": 5.0 },
      });

      map.addLayer({
        id: "route-peak-casing",
        type: "line",
        source: "route-peak",
        layout: { "line-join": "round", "line-cap": "round", visibility: "none" },
        paint: { "line-color": "#ffffff", "line-width": 7.0, "line-opacity": 0.92 },
      });

      map.addLayer({
        id: "route-peak",
        type: "line",
        source: "route-peak",
        layout: { "line-join": "round", "line-cap": "round", visibility: "none" },
        paint: { "line-color": "#dc2626", "line-width": 4.0, "line-dasharray": [2.2, 1.1] },
      });

      syncLayerVisibility();

      if (state.info && state.info.presets.length > 0) {
        applyPreset(state.info.presets[0]);
      }
    });

    map.on("click", (ev) => {
      const clicked = [ev.lngLat.lat, ev.lngLat.lng];
      highlightActivePreset(null);
      if (state.pickTarget === "a") {
        state.from = clicked;
        setPickTarget("b");
      } else {
        state.to = clicked;
        setPickTarget("a");
      }
      updateMarkers();
      if (state.from && state.to) {
        runQuery(false);
      }
    });
  }

  function wireControls() {
    dom.pickA.addEventListener("click", () => setPickTarget("a"));
    dom.pickB.addEventListener("click", () => setPickTarget("b"));

    dom.btnSwap.addEventListener("click", () => {
      if (!state.from && !state.to) return;
      const tmp = state.from;
      state.from = state.to;
      state.to = tmp;
      highlightActivePreset(null);
      updateMarkers();
      if (state.from && state.to) runQuery(false);
    });

    dom.btnClear.addEventListener("click", clearRoute);

    dom.timeSlider.addEventListener("input", () => {
      const minutes = Number(dom.timeSlider.value);
      dom.timeReadout.textContent = formatMinutes(minutes);
      for (const chip of dom.timeChips) {
        chip.classList.toggle("active", Number(chip.dataset.min) === minutes);
      }
      state.departureMin = minutes;
      if (sliderDebounce) clearTimeout(sliderDebounce);
      sliderDebounce = setTimeout(() => {
        if (state.from && state.to && !state.shiftMode) runQuery(false);
      }, 120);
    });

    for (const chip of dom.timeChips) {
      chip.addEventListener("click", () => {
        if (state.shiftMode) setShiftMode(false);
        setDepartureMin(Number(chip.dataset.min), true);
      });
    }

    dom.btnShift.addEventListener("click", () => setShiftMode(!state.shiftMode));

    dom.shiftPeakSelect.addEventListener("change", () => {
      state.shiftPeakMin = Number(dom.shiftPeakSelect.value);
      if (state.shiftMode && state.from && state.to) {
        runQuery(true);
      }
    });

    dom.btnSpaceAll.addEventListener("click", () => {
      if (state.shiftMode) setShiftMode(false);
      state.layers = { dijkstra: true, alt: true, ch: true };
      syncSpaceButtons();
      syncLayerVisibility();
    });

    dom.btnSpaceDijkCh.addEventListener("click", () => {
      if (state.shiftMode) setShiftMode(false);
      state.layers = { dijkstra: true, alt: false, ch: true };
      syncSpaceButtons();
      syncLayerVisibility();
    });

    dom.btnSpaceNone.addEventListener("click", () => {
      state.layers = { dijkstra: false, alt: false, ch: false };
      syncSpaceButtons();
      syncLayerVisibility();
    });

    const onLayerToggle = () => {
      if (state.shiftMode) setShiftMode(false);
      state.layers = {
        dijkstra: dom.chkDijkstra.checked,
        alt: dom.chkAlt.checked,
        ch: dom.chkCh.checked,
      };
      syncSpaceButtons();
      syncLayerVisibility();
    };
    dom.chkDijkstra.addEventListener("change", onLayerToggle);
    dom.chkAlt.addEventListener("change", onLayerToggle);
    dom.chkCh.addEventListener("change", onLayerToggle);
  }

  async function bootstrap() {
    wireControls();
    setStatus("busy", "Загрузка…");
    try {
      const resp = await fetch("/api/info");
      if (!resp.ok) throw new Error(`Ошибка /api/info: HTTP ${resp.status}`);
      const info = await resp.json();
      state.info = info;
      const altMb = (info.alt_index.memory_bytes / (1024 * 1024)).toFixed(1);
      const chMb = (info.ch_index.memory_bytes / (1024 * 1024)).toFixed(1);
      dom.graphMeta.textContent = `${formatNumber(info.node_count)} вершин · ${formatNumber(info.arc_count)} дуг (${formatNumber(info.dynamic_arc_count)} дин.) · ALT ${altMb} МиБ · CH ${chMb} МиБ`;
      renderPresets(info.presets);
      initMap(info.center);
      setStatus("idle", "Готово");
    } catch (err) {
      setStatus("err", "Нет связи");
      showError(err instanceof Error ? err.message : String(err));
    }
  }

  bootstrap();
})();
